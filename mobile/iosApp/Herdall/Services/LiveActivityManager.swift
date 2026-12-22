import ActivityKit
import Foundation
import HerdallShared

/// Manages the Mission Control Dynamic Island, Lock Screen & Watch/StandBy Live Activity via ActivityKit.
/// Uses shared KMP LiveSurfaceProjector for spotlight selection, segmented progress, live timer anchor,
/// completion celebration dismissal, deep-link routing, and APNs pushToken / pushToStartToken sync.
@MainActor
final class LiveActivityManager {
    private struct DedupeKey: Equatable {
        let hostId: String?
        let hostName: String
        let phase: String
        let sessionKey: String
        let deepLinkUri: String
        let runningCount: Int
        let waitingCount: Int
        let errorCount: Int
        let headlineAgent: String
        let harnessName: String
        let headlineProject: String
        let headlineDetail: String
        let heroMetric: String?
        let compactChipText: String
        let progressBucket: Int?
        let steps: [HerdallActivityAttributes.StepItem]
        let startedAtMs: Int64
        let isAttention: Bool
        let gateId: String?
        let payloadDigest: String?
        let queueItems: [HerdallActivityAttributes.QueueItem]
    }

    var onPushTokenEvent: ((_ liveActivityToken: String?, _ startedAtMs: Int64?, _ pushToStartToken: String?, _ clearLiveToken: Bool) -> Void)?

    private var lastKey: DedupeKey?
    private var lastActiveSessionKey: String?
    private var pendingTask: Task<Void, Never>?
    private var pushToStartTask: Task<Void, Never>?
    private var activityUpdatesTask: Task<Void, Never>?
    private var tokenTasksByActivityId: [String: Task<Void, Never>] = [:]
    private var observingTokens = false

    func startTokenObservation() {
        guard !observingTokens else { return }
        observingTokens = true

        // Watch any existing active activities (e.g. created by Push-to-Start before app launch).
        for activity in activeActivities() {
            observePushTokens(for: activity)
        }

        // Watch future activities created locally or remotely via Push-to-Start.
        activityUpdatesTask = Task { @MainActor [weak self] in
            for await activity in Activity<HerdallActivityAttributes>.activityUpdates {
                guard let self, !Task.isCancelled else { break }
                self.observePushTokens(for: activity)
            }
        }

        // Watch iOS 17.2+ Push-to-Start token so the Mac daemon can start/rollover Live Activities in background.
        if #available(iOS 17.2, *) {
            pushToStartTask = Task { @MainActor [weak self] in
                for await tokenData in Activity<HerdallActivityAttributes>.pushToStartTokenUpdates {
                    guard let self, !Task.isCancelled else { break }
                    let hex = tokenData.map { String(format: "%02x", $0) }.joined()
                    if !hex.isEmpty {
                        self.onPushTokenEvent?(nil, nil, hex, false)
                    }
                }
            }
        }
    }

    func reconcileOnForeground(mission: MissionControlUiState, hostName: String, hostId: String? = nil) {
        for activity in activeActivities() {
            observePushTokens(for: activity)
        }
        if mission.isInitialLoaded {
            sync(mission: mission, hostName: hostName, hostId: hostId)
        }
    }

    func sync(mission: MissionControlUiState, hostName: String, hostId: String? = nil) {
        guard ActivityAuthorizationInfo().areActivitiesEnabled else { return }

        guard let snapshot = mission.projectLiveSurface(
            hostName: hostName,
            lastActiveSessionKey: lastActiveSessionKey,
            hostId: hostId
        ) else {
            lastActiveSessionKey = nil
            if lastKey != nil || !activeActivities().isEmpty {
                endAll()
            }
            return
        }

        let phaseWire = snapshot.phase.wireName
        let isCompleted = (snapshot.phase == .completed)
        let isAttention = (snapshot.phase == .waiting || snapshot.phase == .error)
        let progressValue = snapshot.progressFraction?.doubleValue
        let progressBucket = progressValue.map { Int(($0 * 100.0).rounded()) }
        let stepItems = snapshot.steps.map {
            HerdallActivityAttributes.StepItem(label: $0.label, state: $0.state)
        }
        let queueItems = snapshot.queueItems.map {
            HerdallActivityAttributes.QueueItem(
                sessionKey: $0.sessionKey,
                badgeKind: $0.badgeKind,
                badgeLabel: $0.badgeLabel,
                agentName: $0.agentName,
                summary: $0.summary,
                expiresAtMs: $0.expiresAtMs?.int64Value,
                deepLinkUri: $0.deepLinkUri
            )
        }

        let key = DedupeKey(
            hostId: snapshot.hostId ?? hostId,
            hostName: snapshot.hostName,
            phase: phaseWire,
            sessionKey: snapshot.sessionKey,
            deepLinkUri: snapshot.deepLinkUri,
            runningCount: Int(snapshot.runningCount),
            waitingCount: Int(snapshot.waitingCount),
            errorCount: Int(snapshot.errorCount),
            headlineAgent: snapshot.agentBadge,
            harnessName: snapshot.harnessName,
            headlineProject: snapshot.title,
            headlineDetail: snapshot.detail,
            heroMetric: snapshot.heroMetric,
            compactChipText: snapshot.compactChipText,
            progressBucket: progressBucket,
            steps: stepItems,
            startedAtMs: snapshot.startedAtMs,
            isAttention: isAttention,
            gateId: snapshot.pendingGateId,
            payloadDigest: snapshot.pendingGateDigest,
            queueItems: queueItems
        )

        if isCompleted {
            lastActiveSessionKey = nil
            lastKey = nil
            pendingTask?.cancel()
            pendingTask = Task { @MainActor [weak self] in
                guard let self else { return }
                await self.finishWithCompletionSummary(key: key, progressFraction: progressValue)
            }
            return
        }

        lastActiveSessionKey = snapshot.sessionKey

        let liveActivities = activeActivities()
        let hostMatches = liveActivities.first?.attributes.hostName == key.hostName
        if key == lastKey, liveActivities.count == 1, hostMatches {
            return
        }

        let phaseChanged = (lastKey?.phase != key.phase)
        let attentionFlipped = (lastKey?.isAttention != key.isAttention)
        let shouldUpdateImmediately = isAttention || attentionFlipped || phaseChanged || liveActivities.isEmpty || !hostMatches
        lastKey = key

        pendingTask?.cancel()
        pendingTask = Task { @MainActor [weak self] in
            if !shouldUpdateImmediately {
                try? await Task.sleep(nanoseconds: 1_200_000_000)
                if Task.isCancelled { return }
            }
            guard let self else { return }
            await self.applyActiveUpdate(key: key, progressFraction: progressValue)
        }
    }

    func endAll() {
        pendingTask?.cancel()
        pendingTask = nil
        lastKey = nil
        lastActiveSessionKey = nil
        tokenTasksByActivityId.values.forEach { $0.cancel() }
        tokenTasksByActivityId.removeAll()
        onPushTokenEvent?(nil, nil, nil, true)

        let activities = Activity<HerdallActivityAttributes>.activities
        guard !activities.isEmpty else { return }
        Task {
            for activity in activities {
                await activity.end(nil, dismissalPolicy: .immediate)
            }
        }
    }

    private func activeActivities() -> [Activity<HerdallActivityAttributes>] {
        Activity<HerdallActivityAttributes>.activities.filter { $0.activityState == .active }
    }

    private func observePushTokens(for activity: Activity<HerdallActivityAttributes>) {
        let id = activity.id
        if tokenTasksByActivityId[id] != nil { return }
        if let initialData = activity.pushToken {
            let hex = initialData.map { String(format: "%02x", $0) }.joined()
            if !hex.isEmpty {
                let nowMs = Int64(Date().timeIntervalSince1970 * 1000)
                onPushTokenEvent?(hex, nowMs, nil, false)
            }
        }
        tokenTasksByActivityId[id] = Task { @MainActor [weak self] in
            for await tokenData in activity.pushTokenUpdates {
                guard let self, !Task.isCancelled else { break }
                let hex = tokenData.map { String(format: "%02x", $0) }.joined()
                if !hex.isEmpty {
                    let nowMs = Int64(Date().timeIntervalSince1970 * 1000)
                    self.onPushTokenEvent?(hex, nowMs, nil, false)
                }
            }
            self?.tokenTasksByActivityId.removeValue(forKey: id)
        }
    }

    private func buildContentState(key: DedupeKey, progressFraction: Double?) -> HerdallActivityAttributes.ContentState {
        let nowMs = Int64(Date().timeIntervalSince1970 * 1000)
        return HerdallActivityAttributes.ContentState(
            phase: key.phase,
            sessionKey: key.sessionKey,
            deepLinkUri: key.deepLinkUri,
            runningCount: key.runningCount,
            waitingCount: key.waitingCount,
            errorCount: key.errorCount,
            headlineAgent: key.headlineAgent,
            harnessName: key.harnessName,
            headlineProject: key.headlineProject,
            headlineDetail: key.headlineDetail,
            heroMetric: key.heroMetric,
            compactChipText: key.compactChipText,
            progressFraction: progressFraction,
            steps: key.steps,
            startedAtMs: key.startedAtMs,
            isAttention: key.isAttention,
            updatedAtMs: nowMs,
            hostId: key.hostId,
            hostName: key.hostName,
            gateId: key.gateId,
            payloadDigest: key.payloadDigest,
            queueItems: key.queueItems.isEmpty ? nil : key.queueItems
        )
    }

    private func applyActiveUpdate(key: DedupeKey, progressFraction: Double?) async {
        let state = buildContentState(key: key, progressFraction: progressFraction)
        let content = ActivityContent(
            state: state,
            staleDate: Date().addingTimeInterval(30 * 60)
        )

        let live = activeActivities()
        if let primary = live.first, primary.attributes.hostName == key.hostName {
            if live.count > 1 {
                for extra in live.dropFirst() {
                    await extra.end(nil, dismissalPolicy: .immediate)
                }
            }
            observePushTokens(for: primary)
            await primary.update(content)
        } else {
            for existing in Activity<HerdallActivityAttributes>.activities {
                await existing.end(nil, dismissalPolicy: .immediate)
            }
            let attributes = HerdallActivityAttributes(hostName: key.hostName)
            let created: Activity<HerdallActivityAttributes>? = {
                if let withToken = try? Activity.request(
                    attributes: attributes,
                    content: content,
                    pushType: .token
                ) {
                    return withToken
                }
                // Graceful fallback for iOS Simulator or devices without push entitlement.
                return try? Activity.request(
                    attributes: attributes,
                    content: content,
                    pushType: nil
                )
            }()
            if let created {
                observePushTokens(for: created)
            } else {
                // Retry cleanly on next foreground/update if Activity.request was rejected mid-transition.
                lastKey = nil
            }
        }
    }

    private func finishWithCompletionSummary(key: DedupeKey, progressFraction: Double?) async {
        let live = activeActivities()
        guard let primary = live.first else { return }

        if live.count > 1 {
            for extra in live.dropFirst() {
                await extra.end(nil, dismissalPolicy: .immediate)
            }
        }

        let state = buildContentState(key: key, progressFraction: progressFraction ?? 1.0)
        let finalContent = ActivityContent(state: state, staleDate: nil)
        let dismissAt = Date().addingTimeInterval(15 * 60)
        await primary.end(finalContent, dismissalPolicy: .after(dismissAt))
        tokenTasksByActivityId.removeValue(forKey: primary.id)?.cancel()
        onPushTokenEvent?(nil, nil, nil, true)
    }
}
