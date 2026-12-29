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
    var historyState: HistoryState
    var handoffBusy: Bool = false
    var handoffError: String?
    var discoveredLanHost: String?
    var isDemoMode: Bool = false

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
    var showHandoffSheet: Bool = false
    /// The session the handoff sheet is about.
    private(set) var handoffSessionKey: String = ""
    var pendingDeepLinkUri: String? = nil
    var pendingSessionDeepLinkKey: String? = nil
    var pendingSessionDeepLinkGateId: String? = nil
    /// Set when a limit alert was tapped; the shell opens the Limits screen.
    var pendingLimits: Bool = false
    /// Notes and replies being written, by session. They outlive the page: an alert can open another one.
    var messageDrafts: [String: String] = [:]

    /// True while the note sheet is open. An alert or a link waits for it, so no text is lost.
    var isWritingNote = false

    /// An alert was tapped or a link opened, and its screen is not there yet.
    var hasPendingLink: Bool {
        pendingLimits || pendingDeepLinkUri != nil || pendingSessionDeepLinkKey != nil
    }
    /// A short "it worked" line above the bottom bar. Problems go to `actionError` instead.
    private(set) var confirmation: String?
    private(set) var confirmationSymbol = "checkmark"
    @ObservationIgnored private var confirmationTask: Task<Void, Never>?
    /// When the live connection was last up in this run of the app.
    private(set) var lastLiveAt: Date?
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
        self.historyState = ctrl.historyState.value
        self.handoffBusy = ctrl.handoffBusy.value.boolValue
        self.handoffError = ctrl.handoffError.value as String?
        self.discoveredLanHost = ctrl.discoveredLanHost.value as String?
        self.isDemoMode = ctrl.isDemoMode.value.boolValue
        let defaults = UserDefaults.standard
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

        #if DEBUG
        if let fixture = DebugLaunch.fixture {
            // A frozen state for screenshots: nothing connects and nothing overwrites it.
            apply(fixture)
            showDebugGlance()
            return
        }
        #endif
        startObserving()
        lanDiscovery?.start()
        controller.start()
        #if DEBUG
        if DebugLaunch.isDemo { enterDemoMode() }
        DebugLaunch.scheduleSampleAlert()
        showDebugGlance()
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
            // Only the request the alert was about, never the one the session has now.
            if let gateId, let payloadDigest, !gateId.isEmpty, !payloadDigest.isEmpty {
                return (try? await controller.deferGateBackground(gateId: gateId, payloadDigest: payloadDigest, hostId: hostId))?.boolValue ?? false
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
            let limitAlert = note.userInfo?["limit_alert"] as? String
            Task { @MainActor [weak self] in
                guard let self else { return }
                let computer = roomId ?? limitAlert.flatMap { self.controller.hostIdForLimitAlert(alertId: $0) }
                if let computer, !computer.isEmpty {
                    if self.controller.selectHostByIdOrRoom(hostIdOrRoomId: computer) {
                        self.notifier.reset()
                    }
                }
                if limitAlert != nil { self.pendingLimits = true }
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
        let historyFlow = controller.historyState
        let handoffBusyFlow = controller.handoffBusy
        let handoffErrorFlow = controller.handoffError
        let discoveredFlow = controller.discoveredLanHost
        let demoFlow = controller.isDemoMode

        observationTasks.append(Task { [weak self] in
            for await state in missionFlow {
                guard let self, !Task.isCancelled else { break }
                self.missionState = state
                if state.isInitialLoaded && !self.isDemoMode {
                    // With the cloud link on this phone the cloud machines alert it themselves
                    // (`alerts_elsewhere` in src/cloud/mod.rs), and iOS would show both.
                    let hasCloudLink = self.controller.pairedHosts.value.contains { $0.isCloud }
                    self.notifier.syncAttentionAlerts(
                        state.attention.filter { !hasCloudLink || state.sessions[$0.sessionKey]?.cloud == nil },
                        sessions: state.sessions,
                        hostId: self.pairedHost?.hostId,
                        hostName: self.pairedHost?.hostName ?? state.host.name,
                        showHostName: self.pairedHosts.count > 1,
                        canAnswer: self.hostCapabilities.canApprove
                    )
                    self.syncGlance()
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
                if self.isLive { self.lastLiveAt = .now }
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
                if host?.isCloud == true, !self.isDemoMode { self.liveActivity.endIfRunning() }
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
                // "Answer on computer" depends on what this phone may do.
                if self.missionState.isInitialLoaded && !self.isDemoMode { self.syncGlance() }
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
            for await history in historyFlow {
                guard let self, !Task.isCancelled else { break }
                self.historyState = history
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
            // Not the observed copy: a computer that was locked away at the start was only read just now.
            if controller.pairedHost.value != nil {
                notifier.requestAuthorizationIfNeeded()
                UIApplication.shared.registerForRemoteNotifications()
            }
            if !isDemoMode, !showsCloud {
                liveActivity.reconcileOnForeground(
                    mission: missionState, hostName: glanceHostName, hostId: pairedHost?.hostId,
                    canAnswer: hostCapabilities.canApprove
                )
            }
        case .background:
            lanDiscovery?.stop()
            controller.onAppBackground()
        default:
            break
        }
    }

    /// The code of a computer or of the user's cloud sessions.
    nonisolated static func isPairingLink(_ text: String) -> Bool {
        text.hasPrefix("herdall://pair?") || isCloudLink(text)
    }

    nonisolated static func isCloudLink(_ text: String) -> Bool { text.hasPrefix("herdall://cloud?") }

    func handleDeepLink(_ url: URL) {
        let raw = url.absoluteString
        if Self.isPairingLink(raw) {
            // Not while the computer from the last link is being paired.
            if !pairingBusy { pendingDeepLinkUri = raw }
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
        // A problem of the removed entry must not stay behind on the next screen.
        controller.clearError()
        controller.unpairHost(hostId: hostId)
    }

    func consumeSessionDeepLink() {
        pendingSessionDeepLinkKey = nil
        pendingSessionDeepLinkGateId = nil
    }

    func revokeSessionRule(sessionKey: String, pattern: String? = nil) {
        controller.revokeSessionRule(sessionKey: sessionKey, pattern: pattern)
    }

    // MARK: - Texts and states for the screens

    /// The connected computer's name, or "your computer" while it is unknown.
    var hostName: String {
        HerdallModelsKt.hostDisplayName(
            pairedHostName: pairedHost?.hostName, missionHostName: missionState.host.name
        )
    }

    /// The list shows the user's cloud sessions instead of a computer.
    var isCloud: Bool { !isDemoMode && pairedHost?.isCloud == true }

    /// False until a computer is paired, and after it removed this phone.
    var isUsable: Bool {
        if isDemoMode { return true }
        switch onEnum(of: connectionState) {
        case .unpaired, .revoked: return false
        default: return true
        }
    }

    var isLive: Bool {
        if case .connected = onEnum(of: connectionState) { return true }
        return false
    }

    var isOffline: Bool {
        if !isDemoMode, case .hostOffline = onEnum(of: connectionState) { return true }
        return false
    }

    /// "studio-mac is offline. Last seen 14:20."
    var offlineText: String {
        let offline = L10n.agentsOffline(hostName)
        guard let seen = lastSeenLabel else { return offline }
        return "\(offline) \(L10n.agentsLastSeen(seen))"
    }

    var isConnecting: Bool {
        switch onEnum(of: connectionState) {
        case .connecting, .reconnecting: return true
        default: return false
        }
    }

    /// "14:20", or with the date when that was not today; nil when it was never connected.
    var lastSeenLabel: String? {
        let paired = pairedHost?.lastConnectedAtMs ?? 0
        let known = paired > 0 ? Date(timeIntervalSince1970: Double(paired) / 1000) : nil
        guard let date = [lastLiveAt, known].compactMap({ $0 }).max() else { return nil }
        return date.formatted(
            date: Calendar.current.isDateInToday(date) ? .omitted : .abbreviated, time: .shortened
        )
    }

    /// How a paired computer is connected, in words. Only the selected one has a live connection.
    func connectionText(for hostId: String) -> String {
        guard hostId == activeHostId else {
            let isCloud = pairedHosts.contains { $0.hostId == hostId && $0.isCloud }
            return isCloud ? L10n.cloudAdded : L10n.computerPaired
        }
        switch onEnum(of: connectionState) {
        case .connected(let live):
            switch live.transport {
            case .relay: return L10n.computerRelay
            case .tailscale: return L10n.computerTailscale
            default: return L10n.computerLan
            }
        case .connecting, .reconnecting: return L10n.computerConnecting
        case .hostOffline: return L10n.computerOffline
        case .revoked: return L10n.computerRemoved
        case .unpaired: return L10n.computerPaired
        }
    }

    /// The freshest snapshot of a session: the open detail first, then the list, then the history.
    func session(_ key: String) -> SessionSnapshot? {
        if let detail = detailState?.session, detail.sessionKey == key {
            return isListed(key) ? detail : historyState.withRoute(detail: detail)
        }
        return missionState.sessions[key] ?? historyState.session(sessionKey: key)
    }

    /// False for a session that is only in the history: nothing about its place in the list applies.
    func isListed(_ key: String) -> Bool { missionState.sessions[key] != nil }

    func loadHistory() { controller.loadHistory() }

    func loadOlderHistory() { controller.loadOlderHistory() }

    func retryHistory() { controller.retryHistory() }

    func confirm(_ text: String, symbol: String = "checkmark") {
        confirmationTask?.cancel()
        confirmationSymbol = symbol
        confirmation = text
        let seconds = max(3, Double(text.count) * 0.07)
        confirmationTask = Task { [weak self] in
            try? await Task.sleep(for: .seconds(seconds))
            guard !Task.isCancelled else { return }
            self?.confirmation = nil
        }
    }

    func clearConfirmation() {
        confirmationTask?.cancel()
        confirmation = nil
    }

    #if DEBUG
    /// The surfaces outside the app from sample data, which never reaches them otherwise.
    private func showDebugGlance() {
        guard DebugLaunch.showsGlance else { return }
        notifier.requestAuthorizationIfNeeded()
        _ = UIApplication.shared.beginBackgroundTask()
        Task { [weak self] in
            try? await Task.sleep(for: .seconds(2))
            guard let self else { return }
            self.syncGlance()
            // Time to leave the app: alerts stay silent while it is open.
            try? await Task.sleep(for: .seconds(12))
            // The first call only takes stock.
            self.notifier.syncAttentionAlerts([])
            self.notifier.syncAttentionAlerts(self.missionState.attention, sessions: self.missionState.sessions)
        }
    }

    private func apply(_ fixture: DebugFixture) {
        missionState = fixture.mission
        connectionState = fixture.connection
        pairedHosts = fixture.hosts
        pairedHost = fixture.hosts.first
        activeHostId = fixture.hosts.first?.hostId
        hostCapabilities = fixture.capabilities
        catchUpDigest = fixture.digest
        handoffState = fixture.handoff
        actionError = fixture.error
        canRetryActionError = fixture.error != nil
        discoveredLanHost = fixture.foundHost
        seenOutcomes = [:]
    }
    #endif

    func retryNow() {
        controller.retryNow()
    }

    func clearActionError() {
        controller.clearError()
    }

    func reportProblem(_ message: String) {
        controller.reportActionError(message: message)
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
    ) async -> FilePreviewResult {
        do {
            return try await controller.fetchFilePreviewWithImage(
                sessionKey: sessionKey,
                path: path,
                mode: mode
            )
        } catch {
            let displayName = (path as NSString).lastPathComponent
            let fileClass = HerdallModelsKt.classifyTouchedPath(raw: path).fileClass.wireName
            let response = FilePreviewResponse(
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
                errorMessage: nil,
                image: nil
            )
            return FilePreviewResult(response: response, image: nil)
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

    // The next three read the controller itself: the observed copies come on separate streams, so an
    // error can still be missing when the busy flag is already gone.

    /// Waits for the computer and tells whether it accepted the answer.
    func answerArrived(_ gate: PendingGateInfo) async -> Bool {
        while controller.gateBusyIds.value.contains(gate.gateId) {
            try? await Task.sleep(for: .milliseconds(100))
        }
        return controller.deliveredGateIds.value.contains(gate.gateId)
    }

    /// The same for the last note or reply.
    func messageArrived() async -> Bool {
        while controller.steeringBusy.value.boolValue {
            try? await Task.sleep(for: .milliseconds(100))
        }
        return controller.messageDelivered.value.boolValue
    }

    /// The problem for a sheet that shows it itself; it does not stay behind on the page.
    func takeActionError() -> String? {
        defer { controller.clearError() }
        return controller.actionError.value as String?
    }

    /// "More time" on a lease-capable gate. In-app only; never offered from the lock screen.
    func extendGate(_ gate: PendingGateInfo) {
        controller.extendGate(gateId: gate.gateId, payloadDigest: gate.payloadDigest)
    }

    func watchTurn(_ sessionKey: String, watched: Bool) {
        controller.watchTurn(sessionKey: sessionKey, watched: watched)
    }

    /// False when nothing was sent, because another message is still on its way.
    func enqueueSteering(sessionKey: String, mode: SteeringMode, text: String) -> Bool {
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

    /// False when nothing was sent, as for a note.
    func replyIdleSession(sessionKey: String, text: String) -> Bool {
        controller.replyIdleSession(sessionKey: sessionKey, text: text)
    }

    /// Reads the controller: the observed host can still be the one before.
    private var showsCloud: Bool { controller.pairedHost.value?.isCloud == true }

    private var glanceHostName: String { pairedHost?.hostName ?? missionState.host.name }

    /// The Live Activity and the widget, from the same state.
    private func syncGlance() {
        let hostId = pairedHost?.hostId
        let canAnswer = hostCapabilities.canApprove
        if showsCloud {
            // Each cloud machine knows only its own sessions, so nobody could update it in the background.
            liveActivity.endIfRunning()
        } else {
            liveActivity.sync(mission: missionState, hostName: glanceHostName, hostId: hostId, canAnswer: canAnswer)
        }
        let nowMs = currentTimeMs()
        let snapshot = LiveSurfaceProjector.shared.project(
            mission: missionState, hostName: glanceHostName, nowMs: nowMs, lastActiveSessionKey: nil,
            hostId: hostId, canAnswer: canAnswer
        )
        HerdallWidgetStore.save(HerdallWidgetSnapshot(
            updatedAtMs: nowMs,
            counts: snapshot.map { GlanceCounts($0) } ?? GlanceCounts(),
            items: snapshot?.items.map { GlanceItem($0) } ?? []
        ))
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
                    self?.controller.reportActionError(message: L10n.screenshotBroken)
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

    func openHandoff(sessionKey: String, targetAgent: AgentKind? = nil) {
        handoffSessionKey = sessionKey
        showHandoffSheet = true
        controller.requestHandoff(sessionKey: sessionKey, targetAgent: targetAgent)
    }

    func fetchHandoffInline(sessionKey: String? = nil, targetAgent: AgentKind? = nil) {
        controller.requestHandoff(sessionKey: sessionKey, targetAgent: targetAgent)
    }

    /// Keeps the brief: the page of a stopped session shows it as well.
    func closeHandoffSheet() {
        showHandoffSheet = false
    }

    func clearHandoff() {
        showHandoffSheet = false
        controller.clearHandoff()
    }

    // Both copy the new state at once: on a busy phone the observers would leave the old screen up for a while.
    func enterDemoMode() {
        controller.enterDemoMode()
        isDemoMode = controller.isDemoMode.value.boolValue
        hostCapabilities = controller.hostCapabilities.value
        missionState = controller.missionState.value
    }

    func exitDemoMode() {
        controller.exitDemoMode()
        // The sample sessions go first, so none of them is ever taken for a real one.
        missionState = controller.missionState.value
        hostCapabilities = controller.hostCapabilities.value
        connectionState = controller.connectionState.value
        isDemoMode = controller.isDemoMode.value.boolValue
    }

    func unpair() {
        pairingError = nil
        liveActivity.endAll()
        notifier.reset()
        controller.clearError()
        controller.unpair()
    }

    func pairWithUri(_ rawUri: String, onSuccess: @escaping () -> Void = {}) {
        guard !pairingBusy else { return }
        let trimmed = rawUri.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            pairingError = L10n.pairNeedsLink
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
