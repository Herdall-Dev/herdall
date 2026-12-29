import ActivityKit
import Foundation
import HerdallShared

/// Starts, updates and ends the one Live Activity, and hands its push tokens to the computer. What it
/// shows comes from the shared `LiveSurfaceProjector`, so it says the same as the list.
@MainActor
final class LiveActivityManager {
    private typealias State = HerdallActivityAttributes.ContentState

    var onPushTokenEvent: ((_ liveActivityToken: String?, _ startedAtMs: Int64?, _ pushToStartToken: String?, _ clearLiveToken: Bool) -> Void)?

    private var lastState: State?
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

    func reconcileOnForeground(
        mission: MissionControlUiState, hostName: String, hostId: String?, canAnswer: Bool
    ) {
        for activity in activeActivities() {
            observePushTokens(for: activity)
        }
        if mission.isInitialLoaded {
            sync(mission: mission, hostName: hostName, hostId: hostId, canAnswer: canAnswer)
        }
    }

    func sync(mission: MissionControlUiState, hostName: String, hostId: String?, canAnswer: Bool) {
        guard ActivityAuthorizationInfo().areActivitiesEnabled else { return }

        guard let snapshot = LiveSurfaceProjector.shared.project(
            mission: mission,
            hostName: hostName,
            nowMs: currentTimeMs(),
            lastActiveSessionKey: lastActiveSessionKey,
            hostId: hostId,
            canAnswer: canAnswer
        ) else {
            endIfRunning()
            return
        }

        let state = State(snapshot)
        if snapshot.phase == .completed {
            lastActiveSessionKey = nil
            lastState = nil
            pendingTask?.cancel()
            pendingTask = Task { @MainActor [weak self] in
                await self?.finish(with: state)
            }
            return
        }
        lastActiveSessionKey = state.sessionKey

        let live = activeActivities()
        let hostMatches = live.first?.attributes.hostName == snapshot.hostName
        if let lastState, lastState.showsSame(as: state), live.count == 1, hostMatches { return }

        // Whatever calls for you goes out at once; the steps of a working agent are collected.
        let isUrgent = state.isAttention || lastState?.phase != state.phase || live.isEmpty || !hostMatches
        lastState = state
        pendingTask?.cancel()
        pendingTask = Task { @MainActor [weak self] in
            if !isUrgent {
                try? await Task.sleep(for: .milliseconds(1200))
                if Task.isCancelled { return }
            }
            await self?.apply(state, hostName: snapshot.hostName)
        }
    }

    func endIfRunning() {
        lastActiveSessionKey = nil
        if lastState != nil || !activeActivities().isEmpty { endAll() }
    }

    func endAll() {
        pendingTask?.cancel()
        pendingTask = nil
        lastState = nil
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

    private func apply(_ state: State, hostName: String) async {
        let content = ActivityContent(state: state, staleDate: Date().addingTimeInterval(30 * 60))

        let live = activeActivities()
        if let primary = live.first, primary.attributes.hostName == hostName {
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
            let attributes = HerdallActivityAttributes(hostName: hostName)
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
                lastState = nil
            }
        }
    }

    /// The result stays for a quarter of an hour, then the activity goes.
    private func finish(with state: State) async {
        let live = activeActivities()
        guard let primary = live.first else { return }

        if live.count > 1 {
            for extra in live.dropFirst() {
                await extra.end(nil, dismissalPolicy: .immediate)
            }
        }

        let finalContent = ActivityContent(state: state, staleDate: nil)
        let dismissAt = Date().addingTimeInterval(15 * 60)
        await primary.end(finalContent, dismissalPolicy: .after(dismissAt))
        tokenTasksByActivityId.removeValue(forKey: primary.id)?.cancel()
        onPushTokenEvent?(nil, nil, nil, true)
    }
}

// MARK: - From the shared snapshot

extension GlanceState {
    init(_ section: InboxSection) {
        self = switch section {
        case .needsYou: .needsYou
        case .failed: .failed
        case .working: .working
        case .done, .earlier: .done
        }
    }
}

extension GlanceItem {
    init(_ item: LiveSurfaceItem) {
        self.init(
            sessionKey: item.sessionKey,
            state: GlanceState(item.section),
            title: item.title,
            line: item.line,
            deepLinkUri: item.deepLinkUri,
            gateId: item.gateId,
            payloadDigest: item.payloadDigest,
            expiresAtMs: item.expiresAtMs?.int64Value
        )
    }
}

extension GlanceCounts {
    init(_ snapshot: LiveSurfaceSnapshot) {
        self.init(
            needsYou: Int(snapshot.needsYou), failed: Int(snapshot.failed), working: Int(snapshot.working)
        )
    }
}

private extension HerdallActivityAttributes.ContentState {
    init(_ snapshot: LiveSurfaceSnapshot) {
        let first = snapshot.first
        self.init(
            phase: snapshot.phase.wireName,
            sessionKey: first.sessionKey,
            deepLinkUri: first.deepLinkUri,
            runningCount: Int(snapshot.working),
            waitingCount: Int(snapshot.needsYou),
            errorCount: Int(snapshot.failed),
            headlineProject: first.title,
            headlineDetail: first.line,
            startedAtMs: first.sinceMs,
            isAttention: snapshot.phase == .waiting || snapshot.phase == .error,
            updatedAtMs: currentTimeMs(),
            gateId: first.gateId,
            payloadDigest: first.payloadDigest,
            hostId: snapshot.hostId,
            hostName: snapshot.hostName,
            items: snapshot.items.map(GlanceItem.init)
        )
    }

    /// Equal apart from the time it was written.
    func showsSame(as other: Self) -> Bool {
        var copy = other
        copy.updatedAtMs = updatedAtMs
        return self == copy
    }
}
