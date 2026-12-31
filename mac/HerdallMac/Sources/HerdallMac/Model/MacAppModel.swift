import AppKit
import Foundation
import HerdallMacCore
import Observation
import OSLog

enum UpdateCheckState: Equatable {
    case idle
    case checking
    case upToDate(String)
    case available(version: String, url: URL)
    case failed(String)
}

@MainActor
@Observable
final class MacAppModel {
    private static let log = Logger(subsystem: "dev.herdall.mac", category: "daemon")
    private static let onboardingCompletedKey = "herdall.mac.onboardingCompleted.v1"
    private static let showRunwayKey = "herdall.mac.showRunway.v1"
    private static let showIdleFlightLogKey = "herdall.mac.showIdleFlightLog.v1"
    private static let handoffNudgeEnabledKey = "herdall.mac.handoffNudgeEnabled.v1"
    private static let handoffThresholdPctKey = "herdall.mac.handoffThresholdPct.v1"
    private static let awakeGuardEnabledKey = "herdall.mac.awakeGuard.enabled.v1"
    private static let awakeGuardOnlyACKey = "herdall.mac.awakeGuard.onlyOnAC.v1"
    private static let awakeGuardMinBatteryKey = "herdall.mac.awakeGuard.minBattery.v1"
    private static let awakeGuardMaxMinKey = "herdall.mac.awakeGuard.maxMinutes.v1"
    private static let globalHotkeyEnabledKey = "herdall.mac.globalHotkey.enabled.v1"
    private static let allowTerminalTabScriptingKey = "herdall.mac.teleport.allowAppleEvents.v1"

    private static let seenOutcomesKey = "herdall.mac.seenOutcomes.v1"
    private static let answeredOffersKey = "herdall.mac.answerOffer.answered.v1"
    private static let alertNeedsMeKey = "herdall.mac.alerts.needsMe.v1"
    private static let alertFailsKey = "herdall.mac.alerts.fails.v1"
    private static let alertIsDoneKey = "herdall.mac.alerts.isDone.v1"
    private static let alertLowLimitKey = "herdall.mac.alerts.lowLimit.v1"
    private static let limitPeriodsKey = "herdall.mac.alerts.limitPeriods.v1"
    private static let legacyNotificationsKey = "herdall.notifications.enabled"

    let client: LocalHerdallClient
    let daemon: DaemonManager
    let notifier: MacNotifier
    let defaults: UserDefaults
    @ObservationIgnored private let awakeGuard = SmartAwakeGuard()
    @ObservationIgnored private let globalHotkey = GlobalHotkeyManager()
    @ObservationIgnored private let hudPanelController = FloatingHudPanelController()
    @ObservationIgnored let store = A2uiStore()
    @ObservationIgnored private var alertTracker = AlertTracker()

    var isFloatingHudVisible: Bool = false
    var missionState: MissionControlState = MissionControlState()
    var detailState: SessionDetailState?
    var connectionState: LocalConnectionState = .starting

    // MARK: What the daemon is set up to do
    var setupStatus: SetupStatusResponse?
    var relayStatus: RelayStatusResponse?
    var access = AccessState()
    var openReplyStatus: OpenReplyStatus?
    /// The daemon is adding its part to the agents, which can take half a minute.
    var isSettingUpOpenReplies = false
    /// Phones or switches a change would also wake; the settings ask before going on.
    var accessQuestion: AccessQuestion?
    var filePreviewConfig: FilePreviewConfig = FilePreviewConfig(mode: "off", allowRemote: false)
    var longTurnSeconds = AlertTracker.defaultLongTurnSeconds
    var pairedDevices: [PairedDeviceInfo] = []
    var catchUpDigest: CatchUpDigest?
    /// Nil until the command has answered.
    var cloud: CloudStatus?
    /// The last result, shown next to the switch: what went wrong, or what is left to do.
    var cloudMessage: String?

    // MARK: What the screens show
    /// The one open row in the panel.
    var openRowKey: String?
    var panelPage: PanelPage = .inbox
    var history = HistoryState()
    @ObservationIgnored var isPanelVisible = false
    /// The big window while it is open, to know whether the user can see what is selected there.
    @ObservationIgnored weak var mainWindow: NSWindow?
    /// The session shown in the window.
    var windowSelection: String?
    var windowSheet: WindowSheet?
    var isSearching = false
    var settingsTab: SettingsTab = .phones
    /// Finished results opened just now. They stay in "Done" until the user moves on, so a row never
    /// jumps away under the pointer.
    var openedKeys: Set<String> = []
    var progress: [String: SessionProgress] = [:]
    @ObservationIgnored private var drafts: [String: SessionDraft] = [:]
    /// Opens windows from places without a SwiftUI environment. Set by the menu bar label.
    @ObservationIgnored var openWindowById: ((AppWindow) -> Void)?

    @ObservationIgnored private var lastPanelSeenMs = Int64(Date().timeIntervalSince1970 * 1000)

    var watchedDetailKey: String?

    // MARK: Handoff
    var handoff: HandoffState?
    /// Briefs already fetched, so a failed row can name the best agent.
    var handoffResponses: [String: HandoffResponse] = [:]
    /// `sessionKey -> lastEventAtMs` each brief was fetched at.
    @ObservationIgnored var handoffFetchedAt: [String: Int64] = [:]
    /// Agents the handoff page can start in a terminal. Looked up when the page opens.
    var agentsToStart: Set<AgentKind> = []

    // MARK: Pairing
    var activePairing: PairStartResponse?
    /// The pairing sheet in the settings is open.
    var isPairing = false
    var pairingBusy: Bool = false
    var pairingError: String?
    var newlyPairedDevice: PairedDeviceInfo?

    var setupBusy: Bool = false
    var setupMessage: String?

    /// Checked only when the user asks.
    var updateCheckState: UpdateCheckState = .idle

    var appVersion: String {
        let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""
        return version.isBlank ? "1.5.0" : version
    }

    var hasCompletedOnboarding: Bool {
        didSet {
            defaults.set(hasCompletedOnboarding, forKey: Self.onboardingCompletedKey)
        }
    }

    var alertPreferences: AlertPreferences {
        didSet {
            defaults.set(alertPreferences.needsMe, forKey: Self.alertNeedsMeKey)
            defaults.set(alertPreferences.fails, forKey: Self.alertFailsKey)
            defaults.set(alertPreferences.isDone, forKey: Self.alertIsDoneKey)
            defaults.set(alertPreferences.lowLimit, forKey: Self.alertLowLimitKey)
        }
    }

    /// `sessionKey -> lastEventAtMs` of finished or failed sessions the user opened.
    private(set) var seenOutcomes: [String: Int64] {
        didSet { defaults.set(seenOutcomes.mapValues(NSNumber.init(value:)), forKey: Self.seenOutcomesKey) }
    }

    /// Agents whose "answer from here" offer was accepted, declined or passed over.
    var answeredOffers: Set<String> {
        didSet { defaults.set(answeredOffers.sorted(), forKey: Self.answeredOffersKey) }
    }

    var instrumentSoundsEnabled: Bool {
        didSet {
            notifier.soundsEnabled = instrumentSoundsEnabled
        }
    }

    var showRunway: Bool {
        didSet {
            defaults.set(showRunway, forKey: Self.showRunwayKey)
        }
    }

    var showIdleFlightLog: Bool {
        didSet {
            defaults.set(showIdleFlightLog, forKey: Self.showIdleFlightLogKey)
        }
    }

    var handoffNudgeEnabled: Bool {
        didSet {
            defaults.set(handoffNudgeEnabled, forKey: Self.handoffNudgeEnabledKey)
        }
    }

    var handoffThresholdPct: Int {
        didSet {
            defaults.set(handoffThresholdPct, forKey: Self.handoffThresholdPctKey)
        }
    }

    var awakeGuardEnabled: Bool {
        didSet {
            defaults.set(awakeGuardEnabled, forKey: Self.awakeGuardEnabledKey)
            reconcileAwakeGuard(forceReport: true)
        }
    }

    var awakeGuardOnlyOnAC: Bool {
        didSet {
            defaults.set(awakeGuardOnlyOnAC, forKey: Self.awakeGuardOnlyACKey)
            reconcileAwakeGuard(forceReport: true)
        }
    }

    var awakeGuardMinBatteryPct: Int {
        didSet {
            defaults.set(awakeGuardMinBatteryPct, forKey: Self.awakeGuardMinBatteryKey)
            reconcileAwakeGuard(forceReport: true)
        }
    }

    var awakeGuardMaxMinutes: Int {
        didSet {
            defaults.set(awakeGuardMaxMinutes, forKey: Self.awakeGuardMaxMinKey)
            reconcileAwakeGuard(forceReport: true)
        }
    }

    var awakeGuardActive: Bool = false
    var hostPowerState: HostPowerState? = nil

    var globalHotkeyEnabled: Bool {
        didSet {
            defaults.set(globalHotkeyEnabled, forKey: Self.globalHotkeyEnabledKey)
            syncGlobalHotkey()
        }
    }

    /// Focus the exact iTerm2 or Terminal tab with AppleEvents. Off by default: it needs a permission.
    var allowTerminalTabScripting: Bool {
        didSet {
            defaults.set(allowTerminalTabScripting, forKey: Self.allowTerminalTabScriptingKey)
        }
    }

    var loginItemEnabled: Bool {
        daemon.isLoginItemEnabled
    }

    @ObservationIgnored private var streamTask: Task<Void, Never>?
    @ObservationIgnored var pairingPollTask: Task<Void, Never>?
    @ObservationIgnored private var powerMonitorTask: Task<Void, Never>?
    @ObservationIgnored private var lastReportedPower: HostPowerState?
    @ObservationIgnored var isStarted = false
    @ObservationIgnored private var gateConfigSyncInFlight = false

    init(client localClient: LocalHerdallClient = LocalHerdallClient(), defaults: UserDefaults = .standard) {
        self.client = localClient
        self.defaults = defaults
        self.daemon = DaemonManager(client: localClient)
        let localNotifier = MacNotifier(defaults: defaults)
        self.notifier = localNotifier
        self.hasCompletedOnboarding = defaults.bool(forKey: Self.onboardingCompletedKey)
        // One switch covered everything before; each new one starts where that one stood.
        let legacy = defaults.object(forKey: Self.legacyNotificationsKey) as? Bool ?? true
        func alertSwitch(_ key: String) -> Bool { defaults.object(forKey: key) as? Bool ?? legacy }
        self.alertPreferences = AlertPreferences(
            needsMe: alertSwitch(Self.alertNeedsMeKey),
            fails: alertSwitch(Self.alertFailsKey),
            isDone: alertSwitch(Self.alertIsDoneKey),
            lowLimit: alertSwitch(Self.alertLowLimitKey)
        )
        self.seenOutcomes = (defaults.dictionary(forKey: Self.seenOutcomesKey) as? [String: NSNumber] ?? [:])
            .mapValues(\.int64Value)
        self.answeredOffers = Set(defaults.stringArray(forKey: Self.answeredOffersKey) ?? [])
        self.instrumentSoundsEnabled = localNotifier.soundsEnabled
        self.showRunway = defaults.object(forKey: Self.showRunwayKey) as? Bool ?? true
        self.showIdleFlightLog = defaults.object(forKey: Self.showIdleFlightLogKey) as? Bool ?? true
        self.handoffNudgeEnabled = defaults.object(forKey: Self.handoffNudgeEnabledKey) as? Bool ?? true
        let storedThreshold = defaults.integer(forKey: Self.handoffThresholdPctKey)
        self.handoffThresholdPct = [15, 25, 35].contains(storedThreshold) ? storedThreshold : 25
        self.awakeGuardEnabled = defaults.bool(forKey: Self.awakeGuardEnabledKey)
        self.awakeGuardOnlyOnAC = defaults.object(forKey: Self.awakeGuardOnlyACKey) as? Bool ?? true
        let storedMinBat = defaults.integer(forKey: Self.awakeGuardMinBatteryKey)
        self.awakeGuardMinBatteryPct = storedMinBat > 0 ? storedMinBat : 20
        let storedMaxMin = defaults.integer(forKey: Self.awakeGuardMaxMinKey)
        self.awakeGuardMaxMinutes = storedMaxMin > 0 ? storedMaxMin : 120
        self.globalHotkeyEnabled = defaults.object(forKey: Self.globalHotkeyEnabledKey) as? Bool ?? true
        self.allowTerminalTabScripting = defaults.bool(forKey: Self.allowTerminalTabScriptingKey)
        self.notifier.onMute = { [weak self] sessionKey in
            self?.muteSession(sessionKey, muted: true)
        }
        self.notifier.onAnswerInTerminal = { [weak self] sessionKey, gateId in
            guard let self else { return }
            // An old notification must not hand back a newer request.
            guard let session = self.missionState.sessions[sessionKey], let gate = session.waiting?.gate,
                  gate.gateId == gateId
            else { return self.showInWindow(sessionKey) }
            self.decide(gate, in: session, decision: .deferToTerminal)
        }
        self.notifier.onOpenSession = { [weak self] sessionKey in self?.showInWindow(sessionKey) }
        self.notifier.onOpenLimits = { [weak self] in self?.openSheet(.limits) }
    }

    func startIfNeeded() {
        guard !isStarted else { return }
        isStarted = true
        notifier.requestAuthorizationIfNeeded()
        syncGlobalHotkey()
        startPowerMonitorLoop()

        Task {
            connectionState = .starting
            let ready = await daemon.ensureDaemonRunning()
            if ready {
                await refreshSetupAndDevices()
                if !hasCompletedOnboarding, let agents = setupStatus?.agents {
                    // Hooks may be there already, from the command line or an earlier version.
                    if agents.contains(where: \.hooksInstalled) {
                        hasCompletedOnboarding = true
                    } else {
                        openWindowById?(.setup)
                    }
                }
                startStreamLoop()
            } else {
                connectionState = .didNotStart
                startStreamLoop()
            }
        }
    }

    func openFloatingHud() {
        hudPanelController.onVisibilityChanged = { [weak self] visible in
            self?.isFloatingHudVisible = visible
        }
        hudPanelController.show(model: self)
    }

    func toggleFloatingHud() {
        hudPanelController.onVisibilityChanged = { [weak self] visible in
            self?.isFloatingHudVisible = visible
        }
        hudPanelController.toggle(model: self)
    }

    func closeFloatingHud() {
        hudPanelController.close()
        isFloatingHudVisible = false
    }

    func shutdown() {
        closeFloatingHud()
        streamTask?.cancel()
        pairingPollTask?.cancel()
        powerMonitorTask?.cancel()
        awakeGuard.releaseIfHeld()
        awakeGuardActive = false
        globalHotkey.unregister()
        daemon.stopIfOwned()
    }

    private func syncGlobalHotkey() {
        globalHotkey.setEnabled(globalHotkeyEnabled) { [weak self] in
            self?.jumpToNextPrioritySession()
        }
    }

    /// The global shortcut: straight to the terminal of the session that needs the user most.
    func jumpToNextPrioritySession() {
        guard let target = missionState.mostUrgentSession(seenOutcomes: seenOutcomes, nowMs: Self.nowMs) else {
            NSApp.activate(ignoringOtherApps: true)
            return
        }
        windowSelection = target.sessionKey
        goToTerminal(target)
    }

    private func startPowerMonitorLoop() {
        powerMonitorTask?.cancel()
        powerMonitorTask = Task { [weak self] in
            while !Task.isCancelled {
                await MainActor.run { [weak self] in
                    self?.reconcileAwakeGuard(forceReport: false)
                }
                try? await Task.sleep(nanoseconds: 30_000_000_000)
            }
        }
    }

    func reconcileAwakeGuard(forceReport: Bool) {
        // Cloud sessions go on without this Mac.
        let cloudCount = missionState.sessions.values.filter {
            $0.cloud != nil && ($0.status == .running || $0.status == .waitingInput)
        }.count
        let activeCount = max(0, missionState.summary.running + missionState.summary.waiting - cloudCount)
        let policy = SmartAwakeGuard.Policy(
            enabled: awakeGuardEnabled,
            onlyOnACPower: awakeGuardOnlyOnAC,
            minBatteryPercent: awakeGuardMinBatteryPct,
            maxDurationMinutes: awakeGuardMaxMinutes
        )
        let state = awakeGuard.reconcile(activeRunCount: activeCount, policy: policy)
        awakeGuardActive = state.awakeGuardActive
        hostPowerState = state

        let changed = lastReportedPower.map { prev in
            prev.onAc != state.onAc
                || prev.batteryPct != state.batteryPct
                || prev.awakeGuardActive != state.awakeGuardActive
        } ?? true
        if forceReport || changed {
            lastReportedPower = state
            Task { [weak self] in
                guard let self else { return }
                try? await self.client.reportHostPower(state)
            }
        }
    }

    // MARK: - Live state

    func retryConnection() {
        streamTask?.cancel()
        connectionState = .starting
        Task {
            if await daemon.ensureDaemonRunning() {
                await refreshSetupAndDevices()
            } else {
                connectionState = .didNotStart
            }
            startStreamLoop()
        }
    }

    func startStreamLoop() {
        streamTask?.cancel()
        streamTask = Task { [weak self] in
            guard let self else { return }
            var failures = 0
            while !Task.isCancelled {
                let watched = self.watchedDetailKey
                do {
                    try await self.client.streamA2ui(
                        detailSession: watched,
                        onConnected: { [weak self] in
                            Task { @MainActor [weak self] in
                                failures = 0
                                guard let self else { return }
                                self.connectionState = .connected
                                if self.setupStatus == nil { await self.refreshSetupAndDevices() }
                            }
                        },
                        onDataFrame: { [weak self] json in
                            Task { @MainActor [weak self] in
                                guard let self else { return }
                                if self.store.applyRawJson(json) {
                                    self.missionState = self.store.missionState
                                    self.detailState = self.store.detailState
                                    self.reconcileAwakeGuard(forceReport: false)
                                    self.missionStateChanged()
                                }
                            }
                        }
                    )
                } catch {
                    if Task.isCancelled { break }
                    failures += 1
                    self.connectionState = self.connectionState.afterFailure(failures)
                    let delaySec = min(8.0, pow(1.5, Double(min(failures, 5))))
                    try? await Task.sleep(nanoseconds: UInt64(delaySec * 1_000_000_000))
                    _ = await self.daemon.ensureDaemonRunning()
                }
            }
        }
    }

    static var nowMs: Int64 { Int64(Date().timeIntervalSince1970 * 1000) }

    private func missionStateChanged() {
        guard missionState.isInitialLoaded else { return }
        let sessions = missionState.sessions
        if defaults.object(forKey: Self.seenOutcomesKey) == nil {
            // First start: what finished before Herdall kept track of it is not news.
            seenOutcomes = pruneSeenOutcomes(sessions.mapValues(\.lastEventAtMs))
        }
        for alert in alertTracker.alerts(
            for: sessions,
            preferences: alertPreferences,
            longTurnSeconds: longTurnSeconds > 0 ? longTurnSeconds : AlertTracker.defaultLongTurnSeconds
        ) {
            notifier.post(alert, session: sessions[alert.sessionKey])
        }
        notifier.playCues(for: sessions)
        postLimitAlerts()

        history = history.following(sessions)
        dropWhatIsOver(sessions)
        markResultsOnScreen()

        // A gate while answering looks switched off means the settings changed elsewhere.
        if !access.gate.enabled, !gateConfigSyncInFlight, sessions.values.contains(where: { $0.waiting?.gate != nil }) {
            gateConfigSyncInFlight = true
            Task {
                defer { gateConfigSyncInFlight = false }
                await refreshSetupAndDevices()
            }
        }
    }

    /// Forgets what belongs to sessions that are gone, and to requests and results that were replaced.
    private func dropWhatIsOver(_ sessions: [String: SessionSnapshot]) {
        if let key = windowSelection, session(key) == nil { windowSelection = nil }
        if let key = windowSheet?.sessionKey, session(key) == nil { windowSheet = nil }
        if let key = openRowKey, session(key) == nil { openRowKey = nil }
        drafts = drafts.filter { session($0.key) != nil }
        for (key, draft) in drafts { draft.bind(to: sessions[key]?.waiting?.gate?.gateId) }
        progress = progress.filter { key, value in session(key).map(value.isCurrent) ?? false }
        handoffResponses = handoffResponses.filter { session($0.key) != nil }
        handoffFetchedAt = handoffFetchedAt.filter { session($0.key) != nil }
        openedKeys = openedKeys.filter { sessions[$0]?.inboxSection(seenOutcomes: seenOutcomes) == .done }
    }

    private func postLimitAlerts() {
        guard alertPreferences.lowLimit else { return }
        let stored = (defaults.dictionary(forKey: Self.limitPeriodsKey) as? [String: NSNumber] ?? [:]).mapValues(\.int64Value)
        var tracker = LimitAlertTracker(periodEnds: stored)
        let alerts = tracker.alerts(for: missionState.quotas, nowMs: Self.nowMs)
        guard !alerts.isEmpty else { return }
        defaults.set(tracker.periodEnds.mapValues(NSNumber.init(value:)), forKey: Self.limitPeriodsKey)
        alerts.forEach(notifier.post)
    }

    // MARK: - Drafts and opened results

    /// Half typed answers and notes, shared by the panel and the window.
    func draft(for session: SessionSnapshot) -> SessionDraft {
        let draft = drafts[session.sessionKey] ?? SessionDraft()
        drafts[session.sessionKey] = draft
        // The live request, not the one in a copy the caller may have kept.
        draft.bind(to: (missionState.sessions[session.sessionKey] ?? session).waiting?.gate?.gateId)
        return draft
    }

    /// Empties the field a text was sent from. Never creates or rebinds a draft.
    func clearDraft(of sessionKey: String, _ kind: MessageBoxKind, sent text: String) {
        drafts[sessionKey]?.clear(kind, sent: text)
    }

    // MARK: - Problems

    /// The sentence for the screen. The daemon's own words go to the log.
    func explain(_ error: Error) -> String {
        Self.log.error("\(String(describing: error), privacy: .private)")
        return plainSentence(for: error)
    }

    /// Shows what went wrong at its session, unless the request it is about has been replaced.
    func showProblem(_ text: String, for sessionKey: String, about gateId: String? = nil) {
        progress[sessionKey] = .problem(text, about: gateId, in: session(sessionKey))
    }

    /// Call when a row or session is opened. The result counts as read once the user moves on.
    func markOpened(_ session: SessionSnapshot) {
        switch session.inboxSection(seenOutcomes: seenOutcomes) {
        case .done: openedKeys.insert(session.sessionKey)
        case .failed: remember(session)
        default: break
        }
    }

    /// A result that arrives, or comes back into view, while its session is the open one counts as opened.
    func markResultsOnScreen() {
        var keys: Set<String> = []
        if let mainWindow, mainWindow.isVisible, mainWindow.occlusionState.contains(.visible), let windowSelection {
            keys.insert(windowSelection)
        }
        if isPanelVisible, let openRowKey { keys.insert(openRowKey) }
        for key in keys {
            guard let session = missionState.sessions[key], !openedKeys.contains(key),
                  seenOutcomes[key] != session.lastEventAtMs
            else { continue }
            markOpened(session)
        }
    }

    /// Settles opened results, except the one still on screen.
    func settleOpened(except keys: Set<String> = []) {
        for key in openedKeys.subtracting(keys) {
            if let session = missionState.sessions[key] { remember(session) }
        }
        openedKeys.formIntersection(keys)
    }

    private func remember(_ session: SessionSnapshot) {
        var next = seenOutcomes
        next[session.sessionKey] = session.lastEventAtMs
        seenOutcomes = pruneSeenOutcomes(next)
    }

    func showInWindow(_ sessionKey: String) {
        windowSelection = sessionKey
        openWindowById?(.main)
    }

    func windowClosed() {
        windowSheet = nil
        settleOpened(except: openRowKey.map { [$0] } ?? [])
    }

    func openSheet(_ sheet: WindowSheet) {
        windowSheet = sheet
        if let key = sheet.sessionKey { showInWindow(key) } else { openWindowById?(.main) }
    }

    // MARK: - Panel

    /// The first request that waits is open when the panel appears.
    func panelOpened() {
        guard !isPanelVisible else { return }
        isPanelVisible = true
        panelPage = .inbox
        openRowKey = missionState.inboxSections(seenOutcomes: seenOutcomes, nowMs: Self.nowMs)
            .first { $0.section == .needsYou }?.rows.first { !$0.isMuted }?.sessionKey
        loadCatchUpDigest()
    }

    func panelClosed() {
        isPanelVisible = false
        catchUpDigest = nil
        settleOpened(except: windowSelection.map { [$0] } ?? [])
        lastPanelSeenMs = Self.nowMs
    }

    func toggleRow(_ row: InboxRow) {
        let isOpening = openRowKey != row.sessionKey
        openRowKey = isOpening ? row.sessionKey : nil
        if isOpening { markOpened(row.session) }
        settleOpened(except: Set([openRowKey, windowSelection].compactMap { $0 }))
    }

    private func loadCatchUpDigest() {
        let since = lastPanelSeenMs
        lastPanelSeenMs = Self.nowMs
        guard lastPanelSeenMs - since >= 15 * 60_000 else { return }
        Task {
            if let digest = try? await client.fetchCatchUpDigest(sinceMs: since), digest.quietLine != nil {
                catchUpDigest = digest
            }
        }
    }
}
