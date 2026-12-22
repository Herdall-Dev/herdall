import Foundation
import HerdallShared
import Observation
import SwiftUI
import UIKit

/// Normalized `[0...1, 0...1]` red-pen stroke captured on the iOS screenshot annotator canvas.
struct NormalizedRedStroke: Sendable, Equatable {
    let points: [CGPoint]
}

@MainActor
@Observable
final class HerdallAppModel {
    @ObservationIgnored private let controller: HerdallController
    @ObservationIgnored private let liveActivity = LiveActivityManager()
    @ObservationIgnored private let notifier = IosNotifier()
    @ObservationIgnored nonisolated(unsafe) private var lanDiscovery: IosLanDiscovery?
    @ObservationIgnored nonisolated(unsafe) private var observationTasks: [Task<Void, Never>] = []
    @ObservationIgnored nonisolated(unsafe) private var notificationObservers: [NSObjectProtocol] = []

    private var currentApnsEnv: String {
        #if DEBUG
        return "sandbox"
        #else
        return "production"
        #endif
    }

    private static let showRunwayKey = "herdall.ios.showRunway.v1"
    private static let showIdleFlightLogKey = "herdall.ios.showIdleFlightLog.v1"
    private static let showApprovalCardsKey = "herdall.ios.showApprovalCards.v1"
    private static let showHandoffPromptsKey = "herdall.ios.showHandoffPrompts.v1"
    private static let seenOutcomesKey = "herdall.ios.seenOutcomes.v1"

    var missionState: MissionControlUiState
    var detailState: SessionDetailUiState?
    var connectionState: ConnectionState
    var pairedHost: PairedHostConfig?
    var pairedHosts: [PairedHostConfig] = []
    var activeHostId: String? = nil
    var actionError: String?
    var canRetryActionError: Bool = false
    var gateBusyIds: Set<String> = []
    var gateExtendBusyIds: Set<String> = []
    var hostCapabilities: HostCapabilities
    var steeringBusy: Bool = false
    var catchUpDigest: CatchUpDigest? = nil
    var inboxBusy: Bool = false
    var inboxNotice: String? = nil
    var handoffState: HandoffResponse?
    var handoffBusy: Bool = false
    var handoffError: String?
    var discoveredLanHost: String?
    var isDemoMode: Bool = false

    var showRunway: Bool {
        didSet { UserDefaults.standard.set(showRunway, forKey: Self.showRunwayKey) }
    }
    var showIdleFlightLog: Bool {
        didSet { UserDefaults.standard.set(showIdleFlightLog, forKey: Self.showIdleFlightLogKey) }
    }
    /// Host `can_approve` capability is the single source of truth for remote approvals.
    let showApprovalCards: Bool = true
    var showHandoffPrompts: Bool {
        didSet { UserDefaults.standard.set(showHandoffPrompts, forKey: Self.showHandoffPromptsKey) }
    }

    var seenOutcomes: [String: Int64] = [:]

    var seenOutcomesKotlinMap: [String: KotlinLong] {
        seenOutcomes.mapValues { KotlinLong(value: $0) }
    }

    func markOutcomeSeen(_ session: SessionSnapshot) {
        guard HerdallModelsKt.hasUnseenOutcome(session: session, seenOutcomes: seenOutcomesKotlinMap) else {
            return
        }
        var updated = seenOutcomes
        updated[session.sessionKey] = session.lastEventAtMs
        if updated.count > Int(HerdallModelsKt.MAX_SEEN_OUTCOMES) {
            let trimmed = updated.sorted { $0.value > $1.value }.prefix(Int(HerdallModelsKt.MAX_SEEN_OUTCOMES))
            updated = Dictionary(uniqueKeysWithValues: trimmed.map { ($0.key, $0.value) })
        }
        seenOutcomes = updated
        if let encoded = try? JSONEncoder().encode(updated) {
            UserDefaults.standard.set(encoded, forKey: Self.seenOutcomesKey)
        }
    }

    var pairingBusy: Bool = false
    var pairingError: String? = nil
    var showPairSheet: Bool = false
    var showFlightLog: Bool = false
    var showHandoffSheet: Bool = false
    var pendingDeepLinkUri: String? = nil
    var pendingSessionDeepLinkKey: String? = nil
    var pendingSessionDeepLinkGateId: String? = nil
    var ruleRevokeBusyKeys: Set<String> = []

    init() {
        let ctrl = IosHerdallFactory.shared.createController(crypto: IosPlatformCrypto())
        self.controller = ctrl
        self.missionState = ctrl.missionState.value
        self.detailState = ctrl.detailState.value
        self.connectionState = ctrl.connectionState.value
        self.pairedHost = ctrl.pairedHost.value
        self.pairedHosts = ctrl.pairedHosts.value
        self.activeHostId = ctrl.activeHostId.value as String?
        self.actionError = ctrl.actionError.value as String?
        self.canRetryActionError = ctrl.canRetryActionError.value.boolValue
        self.gateBusyIds = ctrl.gateBusyIds.value
        self.gateExtendBusyIds = ctrl.gateExtendBusyIds.value
        self.hostCapabilities = ctrl.hostCapabilities.value
        self.steeringBusy = ctrl.steeringBusy.value.boolValue
        self.catchUpDigest = ctrl.catchUpDigest.value
        self.inboxBusy = ctrl.inboxBusy.value.boolValue
        self.inboxNotice = ctrl.inboxNotice.value as String?
        self.handoffState = ctrl.handoffState.value
        self.handoffBusy = ctrl.handoffBusy.value.boolValue
        self.handoffError = ctrl.handoffError.value as String?
        self.discoveredLanHost = ctrl.discoveredLanHost.value as String?
        self.isDemoMode = ctrl.isDemoMode.value.boolValue
        let defaults = UserDefaults.standard
        self.showRunway = defaults.object(forKey: Self.showRunwayKey) as? Bool ?? true
        self.showIdleFlightLog = defaults.object(forKey: Self.showIdleFlightLogKey) as? Bool ?? true
        self.showHandoffPrompts = defaults.object(forKey: Self.showHandoffPromptsKey) as? Bool ?? true
        if let rawSeen = defaults.data(forKey: Self.seenOutcomesKey),
           let decoded = try? JSONDecoder().decode([String: Int64].self, from: rawSeen)
        {
            self.seenOutcomes = decoded
        }

        self.lanDiscovery = IosLanDiscovery(
            onServiceFoundHint: { [weak self] serviceName in
                self?.controller.onLanHostHint(serviceName: serviceName)
            },
            onHostResolved: { [weak self] ip, port, fpPrefix in
                self?.controller.onLanEndpointDiscovered(lanIp: ip, port: port, fpPrefix: fpPrefix)
            }
        )

        liveActivity.onPushTokenEvent = { [weak self] liveToken, startedAtMs, ptsToken, clearLive in
            guard let self else { return }
            self.controller.registerPushTokens(
                apnsEnv: self.currentApnsEnv,
                alertToken: nil,
                liveActivityToken: liveToken,
                liveActivityStartedAtMs: startedAtMs.map { KotlinLong(value: $0) },
                pushToStartToken: ptsToken,
                clearLiveActivityToken: clearLive
            )
        }
        liveActivity.startTokenObservation()
        subscribeRemotePushNotifications()
        HerdallAppDelegate.backgroundActionHandler = { [weak self] action, sessionKey, gateId, digest, hostId in
            guard let self else { return false }
            return await self.handleBackgroundNotificationAction(
                action: action,
                sessionKey: sessionKey,
                gateId: gateId,
                payloadDigest: digest,
                hostId: hostId
            )
        }

        startObserving()
        lanDiscovery?.start()
        controller.start()
        #if DEBUG
        let launchArgs = ProcessInfo.processInfo.arguments
        if launchArgs.contains("--demo") {
            controller.enterDemoMode()
        }
        if let idx = launchArgs.firstIndex(of: "--select"), idx + 1 < launchArgs.count {
            self.pendingSessionDeepLinkKey = launchArgs[idx + 1]
        }
        #endif
        if self.pairedHost != nil {
            notifier.requestAuthorizationIfNeeded()
            UIApplication.shared.registerForRemoteNotifications()
        }
    }

    deinit {
        observationTasks.forEach { $0.cancel() }
        notificationObservers.forEach { NotificationCenter.default.removeObserver($0) }
        lanDiscovery?.stop()
        controller.destroy()
    }

    private func handleBackgroundNotificationAction(
        action: String,
        sessionKey: String?,
        gateId: String?,
        payloadDigest: String?,
        hostId: String?
    ) async -> Bool {
        if action == IosNotifier.actionMute, let sessionKey, !sessionKey.isEmpty {
            return (try? await controller.muteSessionBackground(sessionKey: sessionKey, muted: true, hostId: hostId))?.boolValue ?? false
        }
        if action == IosNotifier.actionDefer {
            if let gateId, let payloadDigest, !gateId.isEmpty, !payloadDigest.isEmpty {
                return (try? await controller.deferGateBackground(gateId: gateId, payloadDigest: payloadDigest, hostId: hostId))?.boolValue ?? false
            }
            if let sessionKey, let gate = missionState.sessions[sessionKey]?.waiting?.gate {
                return (try? await controller.deferGateBackground(gateId: gate.gateId, payloadDigest: gate.payloadDigest, hostId: hostId))?.boolValue ?? false
            }
        }
        return false
    }

    private func subscribeRemotePushNotifications() {
        let tokenObs = NotificationCenter.default.addObserver(
            forName: .herdallDidRegisterApnsToken,
            object: nil,
            queue: .main
        ) { [weak self] note in
            guard let token = note.userInfo?["token"] as? String, !token.isEmpty else { return }
            Task { @MainActor [weak self] in
                guard let self else { return }
                self.controller.registerPushTokens(
                    apnsEnv: self.currentApnsEnv,
                    alertToken: token,
                    liveActivityToken: nil,
                    liveActivityStartedAtMs: nil,
                    pushToStartToken: nil,
                    clearLiveActivityToken: false
                )
            }
        }
        let tapObs = NotificationCenter.default.addObserver(
            forName: .herdallDidTapNotificationSession,
            object: nil,
            queue: .main
        ) { [weak self] note in
            let sessionKey = note.userInfo?["session_key"] as? String
            let roomId = note.userInfo?["room_id"] as? String
            let gateId = note.userInfo?["gate_id"] as? String
            Task { @MainActor [weak self] in
                guard let self else { return }
                if let roomId, !roomId.isEmpty {
                    if self.controller.selectHostByIdOrRoom(hostIdOrRoomId: roomId) {
                        self.notifier.reset()
                    }
                }
                if let sessionKey, !sessionKey.isEmpty {
                    self.pendingSessionDeepLinkGateId = (gateId?.isEmpty == false) ? gateId : nil
                    self.pendingSessionDeepLinkKey = sessionKey
                }
            }
        }
        notificationObservers.append(contentsOf: [tokenObs, tapObs])
    }

    private func startObserving() {
        let missionFlow = controller.missionState
        let detailFlow = controller.detailState
        let connectionFlow = controller.connectionState
        let hostFlow = controller.pairedHost
        let hostsFlow = controller.pairedHosts
        let activeHostIdFlow = controller.activeHostId
        let errorFlow = controller.actionError
        let canRetryErrorFlow = controller.canRetryActionError
        let gateBusyFlow = controller.gateBusyIds
        let gateExtendBusyFlow = controller.gateExtendBusyIds
        let capsFlow = controller.hostCapabilities
        let steeringBusyFlow = controller.steeringBusy
        let digestFlow = controller.catchUpDigest
        let inboxBusyFlow = controller.inboxBusy
        let ruleRevokeBusyFlow = controller.ruleRevokeBusyKeys
        let inboxNoticeFlow = controller.inboxNotice
        let handoffStateFlow = controller.handoffState
        let handoffBusyFlow = controller.handoffBusy
        let handoffErrorFlow = controller.handoffError
        let discoveredFlow = controller.discoveredLanHost
        let demoFlow = controller.isDemoMode

        observationTasks.append(Task { [weak self] in
            for await state in missionFlow {
                guard let self, !Task.isCancelled else { break }
                self.missionState = state
                if state.isInitialLoaded && !self.isDemoMode {
                    let hostName = self.pairedHost?.hostName ?? state.host.name
                    let hostId = self.pairedHost?.hostId
                    self.notifier.syncAttentionAlerts(
                        state.attention,
                        sessions: state.sessions,
                        hostId: hostId,
                        hostName: hostName,
                        showHostBadge: self.pairedHosts.count > 1
                    )
                    self.liveActivity.sync(mission: state, hostName: hostName, hostId: hostId)
                    self.syncHomeWidget(mission: state, hostName: hostName, hostId: hostId)
                }
            }
        })

        observationTasks.append(Task { [weak self] in
            for await detail in detailFlow {
                guard let self, !Task.isCancelled else { break }
                self.detailState = detail
            }
        })

        observationTasks.append(Task { [weak self] in
            for await conn in connectionFlow {
                guard let self, !Task.isCancelled else { break }
                self.connectionState = conn
                switch onEnum(of: conn) {
                case .unpaired, .revoked:
                    self.liveActivity.endAll()
                    HerdallWidgetStore.clear()
                    self.notifier.reset()
                default:
                    break
                }
            }
        })

        observationTasks.append(Task { [weak self] in
            for await host in hostFlow {
                guard let self, !Task.isCancelled else { break }
                self.pairedHost = host
            }
        })

        observationTasks.append(Task { [weak self] in
            for await hosts in hostsFlow {
                guard let self, !Task.isCancelled else { break }
                self.pairedHosts = hosts
            }
        })

        observationTasks.append(Task { [weak self] in
            for await activeId in activeHostIdFlow {
                guard let self, !Task.isCancelled else { break }
                self.activeHostId = activeId as String?
            }
        })

        observationTasks.append(Task { [weak self] in
            for await err in errorFlow {
                guard let self, !Task.isCancelled else { break }
                self.actionError = err as String?
            }
        })

        observationTasks.append(Task { [weak self] in
            for await canRetry in canRetryErrorFlow {
                guard let self, !Task.isCancelled else { break }
                self.canRetryActionError = canRetry.boolValue
            }
        })

        observationTasks.append(Task { [weak self] in
            for await ids in gateBusyFlow {
                guard let self, !Task.isCancelled else { break }
                self.gateBusyIds = ids
            }
        })

        observationTasks.append(Task { [weak self] in
            for await ids in gateExtendBusyFlow {
                guard let self, !Task.isCancelled else { break }
                self.gateExtendBusyIds = ids
            }
        })

        observationTasks.append(Task { [weak self] in
            for await caps in capsFlow {
                guard let self, !Task.isCancelled else { break }
                self.hostCapabilities = caps
            }
        })

        observationTasks.append(Task { [weak self] in
            for await busy in steeringBusyFlow {
                guard let self, !Task.isCancelled else { break }
                self.steeringBusy = busy.boolValue
            }
        })

        observationTasks.append(Task { [weak self] in
            for await digest in digestFlow {
                guard let self, !Task.isCancelled else { break }
                self.catchUpDigest = digest
            }
        })

        observationTasks.append(Task { [weak self] in
            for await keys in ruleRevokeBusyFlow {
                guard let self, !Task.isCancelled else { break }
                self.ruleRevokeBusyKeys = keys
            }
        })

        observationTasks.append(Task { [weak self] in
            for await busy in inboxBusyFlow {
                guard let self, !Task.isCancelled else { break }
                self.inboxBusy = busy.boolValue
            }
        })

        observationTasks.append(Task { [weak self] in
            for await msg in inboxNoticeFlow {
                guard let self, !Task.isCancelled else { break }
                self.inboxNotice = msg as String?
            }
        })

        observationTasks.append(Task { [weak self] in
            for await resp in handoffStateFlow {
                guard let self, !Task.isCancelled else { break }
                self.handoffState = resp
            }
        })

        observationTasks.append(Task { [weak self] in
            for await busy in handoffBusyFlow {
                guard let self, !Task.isCancelled else { break }
                self.handoffBusy = busy.boolValue
            }
        })

        observationTasks.append(Task { [weak self] in
            for await err in handoffErrorFlow {
                guard let self, !Task.isCancelled else { break }
                self.handoffError = err as String?
            }
        })

        observationTasks.append(Task { [weak self] in
            for await discovered in discoveredFlow {
                guard let self, !Task.isCancelled else { break }
                self.discoveredLanHost = discovered as String?
            }
        })

        observationTasks.append(Task { [weak self] in
            for await demo in demoFlow {
                guard let self, !Task.isCancelled else { break }
                self.isDemoMode = demo.boolValue
            }
        })
    }

    func onScenePhaseChanged(_ phase: ScenePhase) {
        switch phase {
        case .active:
            lanDiscovery?.start()
            controller.onAppForeground()
            if pairedHost != nil {
                UIApplication.shared.registerForRemoteNotifications()
            }
            if !isDemoMode {
                let hostName = pairedHost?.hostName ?? missionState.host.name
                liveActivity.reconcileOnForeground(mission: missionState, hostName: hostName, hostId: pairedHost?.hostId)
            }
        case .background:
            lanDiscovery?.stop()
            controller.onAppBackground()
        default:
            break
        }
    }

    func handleDeepLink(_ url: URL) {
        let raw = url.absoluteString
        if raw.hasPrefix("herdall://pair?") {
            pendingDeepLinkUri = raw
            showPairSheet = true
            return
        }
        if let target = LiveSurfaceProjector.shared.parseSessionDeepLink(rawUri: raw) {
            if let hostId = target.hostId, !hostId.isEmpty {
                if controller.selectHostByIdOrRoom(hostIdOrRoomId: hostId) {
                    notifier.reset()
                }
            }
            pendingSessionDeepLinkGateId = target.gateId
            pendingSessionDeepLinkKey = target.sessionKey
        }
    }

    func switchHost(_ hostId: String) {
        notifier.reset()
        controller.switchHost(hostId: hostId)
    }

    func unpairHost(_ hostId: String) {
        pairingError = nil
        let isRemovingActive = (activeHostId == hostId)
        if isRemovingActive {
            notifier.reset()
            if pairedHosts.count <= 1 {
                liveActivity.endAll()
            }
        }
        controller.unpairHost(hostId: hostId)
    }

    func consumeSessionDeepLink() {
        pendingSessionDeepLinkKey = nil
        pendingSessionDeepLinkGateId = nil
    }

    func revokeSessionRule(sessionKey: String, pattern: String? = nil) {
        controller.revokeSessionRule(sessionKey: sessionKey, pattern: pattern)
    }

    func retryNow() {
        controller.retryNow()
    }

    func clearActionError() {
        controller.clearError()
    }

    func retryActionError() {
        controller.retryLastAction()
    }

    var filePreviewMode: String? {
        hostCapabilities.filePreviewMode
    }

    func fetchFilePreview(
        sessionKey: String,
        path: String,
        mode: String = "auto"
    ) async -> FilePreviewResponse {
        do {
            return try await controller.fetchFilePreview(
                sessionKey: sessionKey,
                path: path,
                mode: mode
            )
        } catch {
            let displayName = (path as NSString).lastPathComponent
            let fileClass = HerdallModelsKt.classifyTouchedPath(raw: path).fileClass.wireName
            return FilePreviewResponse(
                ok: false,
                path: path,
                displayName: displayName,
                fileClass: fileClass,
                activeMode: mode == "diff" ? "diff" : "content",
                availableModes: [],
                language: nil,
                content: nil,
                truncated: false,
                originalBytes: nil,
                errorCode: "offline",
                errorMessage: error.localizedDescription.isEmpty
                    ? "Mac host is offline. Reconnect to preview files."
                    : error.localizedDescription
            )
        }
    }

    func openSessionDetail(_ sessionKey: String) {
        controller.openSessionDetail(sessionKey: sessionKey)
    }

    func closeSessionDetail() {
        controller.closeSessionDetail()
    }

    func pinSession(_ sessionKey: String, pinned: Bool) {
        controller.pinSession(sessionKey: sessionKey, pinned: pinned)
    }

    func muteSession(_ sessionKey: String, muted: Bool) {
        controller.muteSession(sessionKey: sessionKey, muted: muted)
    }

    func dismissEnded(_ sessionKey: String) {
        controller.dismissEnded(sessionKey: sessionKey)
    }

    func dismissAllErrors() {
        controller.dismissAllErrors()
    }

    func decideGate(
        _ gate: PendingGateInfo,
        decision: GateDecision,
        reason: String? = nil,
        answers: [String: String]? = nil,
        rememberForSession: Bool = false
    ) {
        controller.decideGate(
            gateId: gate.gateId,
            payloadDigest: gate.payloadDigest,
            decision: decision,
            reason: reason,
            answers: answers,
            rememberForSession: rememberForSession
        )
    }

    /// "More time" on a lease-capable gate. In-app only; never offered from the lock screen.
    func extendGate(_ gate: PendingGateInfo) {
        controller.extendGate(gateId: gate.gateId, payloadDigest: gate.payloadDigest)
    }

    func watchTurn(_ sessionKey: String, watched: Bool) {
        controller.watchTurn(sessionKey: sessionKey, watched: watched)
    }

    func enqueueSteering(sessionKey: String, mode: SteeringMode, text: String) {
        controller.enqueueSteering(sessionKey: sessionKey, mode: mode, text: text)
    }

    func cancelSteering(sessionKey: String) {
        controller.cancelSteering(sessionKey: sessionKey)
    }

    func requestSafeBrake(sessionKey: String, reason: String? = nil) {
        controller.requestSafeBrake(sessionKey: sessionKey, reason: reason)
    }

    func dismissCatchUpDigest() {
        controller.dismissCatchUpDigest()
    }

    func clearInboxNotice() {
        controller.clearInboxNotice()
    }

    func launchRemotePlanHandoff(sessionKey: String, targetAgent: AgentKind) {
        controller.launchRemotePlanHandoff(sessionKey: sessionKey, targetAgent: targetAgent)
    }

    func replyIdleSession(sessionKey: String, text: String) {
        controller.replyIdleSession(sessionKey: sessionKey, text: text)
    }

    private func syncHomeWidget(mission: MissionControlUiState, hostName: String, hostId: String?) {
        let nowMs = Int64(Date().timeIntervalSince1970 * 1000)
        if let projected = mission.projectLiveSurface(
            hostName: hostName,
            lastActiveSessionKey: nil,
            hostId: hostId
        ) {
            let items = projected.queueItems.map {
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
            HerdallWidgetStore.save(
                HerdallWidgetSnapshot(
                    hostName: hostName,
                    updatedAtMs: nowMs,
                    waitingCount: Int(projected.waitingCount),
                    runningCount: Int(projected.runningCount),
                    errorCount: Int(projected.errorCount),
                    primaryDeepLinkUri: projected.deepLinkUri,
                    items: items
                )
            )
        } else {
            HerdallWidgetStore.save(
                HerdallWidgetSnapshot(
                    hostName: hostName,
                    updatedAtMs: nowMs,
                    waitingCount: 0,
                    runningCount: 0,
                    errorCount: 0,
                    primaryDeepLinkUri: "herdall://",
                    items: []
                )
            )
        }
    }

    func uploadInboxImageData(
        _ rawData: Data,
        sessionKey: String,
        caption: String?,
        strokes: [NormalizedRedStroke] = []
    ) {
        Task.detached(priority: .userInitiated) { [weak self] in
            let prepared = Self.renderAndCompressImageDataForInbox(rawData, strokes: strokes)
            guard let prepared, !prepared.isEmpty else {
                await MainActor.run { [weak self] in
                    self?.controller.reportActionError(message: "Could not read or compress selected image")
                }
                return
            }
            let b64 = prepared.base64EncodedString()
            await MainActor.run { [weak self] in
                self?.controller.uploadInboxImageBase64(
                    sessionKey: sessionKey,
                    dataB64: b64,
                    caption: caption
                )
            }
        }
    }

    nonisolated private static func renderAndCompressImageDataForInbox(
        _ rawData: Data,
        strokes: [NormalizedRedStroke]
    ) -> Data? {
        guard let image = UIImage(data: rawData) else { return nil }
        let maxDim: CGFloat = 1600
        let longest = max(image.size.width, image.size.height)
        guard longest > 0 else { return nil }

        let targetSize: CGSize
        if longest > maxDim {
            let scale = maxDim / longest
            targetSize = CGSize(
                width: max(1, (image.size.width * scale).rounded()),
                height: max(1, (image.size.height * scale).rounded())
            )
        } else {
            targetSize = CGSize(
                width: max(1, image.size.width.rounded()),
                height: max(1, image.size.height.rounded())
            )
        }

        let hasStrokes = strokes.contains { !$0.points.isEmpty }
        let targetImage: UIImage
        if longest > maxDim || hasStrokes || image.imageOrientation != .up {
            let format = UIGraphicsImageRendererFormat()
            format.scale = 1.0
            let renderer = UIGraphicsImageRenderer(size: targetSize, format: format)
            targetImage = renderer.image { ctx in
                image.draw(in: CGRect(origin: .zero, size: targetSize))
                if hasStrokes {
                    let cg = ctx.cgContext
                    let w = targetSize.width
                    let h = targetSize.height
                    let strokeWidth = min(max(max(w, h) * 0.0065, 5.0), 16.0)
                    let haloColor = UIColor.black.withAlphaComponent(0.47).cgColor
                    let redColor = UIColor(red: 1.0, green: 0.231, blue: 0.188, alpha: 1.0).cgColor

                    cg.setLineCap(.round)
                    cg.setLineJoin(.round)

                    for stroke in strokes where !stroke.points.isEmpty {
                        if stroke.points.count == 1 {
                            let pt = stroke.points[0]
                            let cx = min(max(pt.x, 0), 1) * w
                            let cy = min(max(pt.y, 0), 1) * h
                            let haloR = strokeWidth * 0.85
                            let redR = strokeWidth * 0.60
                            cg.setFillColor(haloColor)
                            cg.fillEllipse(in: CGRect(x: cx - haloR, y: cy - haloR, width: haloR * 2, height: haloR * 2))
                            cg.setFillColor(redColor)
                            cg.fillEllipse(in: CGRect(x: cx - redR, y: cy - redR, width: redR * 2, height: redR * 2))
                        } else {
                            let path = CGMutablePath()
                            for (idx, pt) in stroke.points.enumerated() {
                                let px = min(max(pt.x, 0), 1) * w
                                let py = min(max(pt.y, 0), 1) * h
                                if idx == 0 {
                                    path.move(to: CGPoint(x: px, y: py))
                                } else {
                                    path.addLine(to: CGPoint(x: px, y: py))
                                }
                            }
                            cg.addPath(path)
                            cg.setStrokeColor(haloColor)
                            cg.setLineWidth(strokeWidth * 1.45)
                            cg.strokePath()

                            cg.addPath(path)
                            cg.setStrokeColor(redColor)
                            cg.setLineWidth(strokeWidth)
                            cg.strokePath()
                        }
                    }
                }
            }
        } else {
            targetImage = image
        }

        var quality: CGFloat = 0.80
        var best: Data? = targetImage.jpegData(compressionQuality: quality)
        while let current = best, current.count > 350 * 1024, quality > 0.45 {
            quality -= 0.12
            best = targetImage.jpegData(compressionQuality: quality)
        }
        if let current = best, current.count > 1_900_000 {
            let maxFallback: CGFloat = 1024
            let curLongest = max(targetSize.width, targetSize.height)
            if curLongest > maxFallback {
                let s = maxFallback / curLongest
                let smallSize = CGSize(
                    width: max(1, (targetSize.width * s).rounded()),
                    height: max(1, (targetSize.height * s).rounded())
                )
                let fmt = UIGraphicsImageRendererFormat()
                fmt.scale = 1.0
                let smallImg = UIGraphicsImageRenderer(size: smallSize, format: fmt).image { _ in
                    targetImage.draw(in: CGRect(origin: .zero, size: smallSize))
                }
                if let smaller = smallImg.jpegData(compressionQuality: 0.55) {
                    best = smaller
                }
            }
        }
        return best
    }

    func openHandoff(sessionKey: String? = nil, targetAgent: AgentKind? = nil) {
        showHandoffSheet = true
        controller.requestHandoff(sessionKey: sessionKey, targetAgent: targetAgent)
    }

    func fetchHandoffInline(sessionKey: String? = nil, targetAgent: AgentKind? = nil) {
        controller.requestHandoff(sessionKey: sessionKey, targetAgent: targetAgent)
    }

    func clearHandoff() {
        showHandoffSheet = false
        controller.clearHandoff()
    }

    func enterDemoMode() {
        controller.enterDemoMode()
    }

    func exitDemoMode() {
        controller.exitDemoMode()
    }

    func unpair() {
        pairingError = nil
        liveActivity.endAll()
        notifier.reset()
        controller.unpair()
    }

    func pairWithUri(_ rawUri: String, onSuccess: @escaping () -> Void = {}) {
        guard !pairingBusy else { return }
        let trimmed = rawUri.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            pairingError = "Enter or scan a herdall://pair URI."
            return
        }
        pairingBusy = true
        pairingError = nil
        let deviceName = UIDevice.current.name.isEmpty ? "iPhone" : UIDevice.current.name

        Task { [weak self] in
            guard let self else { return }
            do {
                _ = try await self.controller.pairWithUriOrThrow(
                    rawUri: trimmed,
                    deviceName: deviceName,
                    platform: "ios"
                )
                self.pairingBusy = false
                self.pendingDeepLinkUri = nil
                self.notifier.reset()
                self.notifier.requestAuthorizationIfNeeded()
                UIApplication.shared.registerForRemoteNotifications()
                onSuccess()
            } catch {
                self.pairingBusy = false
                self.pairingError = error.localizedDescription
            }
        }
    }
}
