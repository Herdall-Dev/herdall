import AppKit
import Foundation
import HerdallMacCore
import Observation

enum LocalConnectionState: Equatable {
    case starting
    case connected
    case reconnecting(Int)
    case offline(String)
}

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

    let client: LocalHerdallClient
    let daemon: DaemonManager
    let notifier: MacNotifier
    private let awakeGuard = SmartAwakeGuard()
    private let globalHotkey = GlobalHotkeyManager()
    private let hudPanelController = FloatingHudPanelController()
    private let store = A2uiStore()

    var isFloatingHudVisible: Bool = false
    var missionState: MissionControlState = MissionControlState()
    var detailState: SessionDetailState?
    var connectionState: LocalConnectionState = .starting
    var setupStatus: SetupStatusResponse?
    var relayStatus: RelayStatusResponse?
    var gateConfig: GateConfig = GateConfig()
    var gateBusyIds: Set<String> = []
    /// Gates with a "More time" request in flight. Separate from `gateBusyIds` so an extend never
    /// swallows an Allow/Deny click (`decideGate` drops clicks for ids in `gateBusyIds`).
    var gateExtendBusyIds: Set<String> = []
    var steeringConfig: SteeringConfig = SteeringConfig()
    var steeringBusy: Bool = false
    var handoffConfig: HandoffConfig = HandoffConfig()
    var filePreviewConfig: FilePreviewConfig = FilePreviewConfig(mode: "off", allowRemote: false)
    var filePreviewUpdating: Bool = false
    var catchUpDigest: CatchUpDigest? = nil
    var pairedDevices: [PairedDeviceInfo] = []
    var actionError: String?

    @ObservationIgnored private var lastPopoverSeenMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)

    var selectedSessionKey: String?
    var activeDetailSessionKey: String?

    // Phase 2: Baton Pass Handoff state (loopback read-only)
    var activeHandoffSessionKey: String?
    var handoffResponse: HandoffResponse?
    var handoffSelectedTarget: AgentKind?
    var handoffBusy: Bool = false
    var handoffError: String?
    var handoffCopiedNotice: String?

    // Pairing state (live CoreImage QR + auto-confirmation poller)
    var activePairing: PairStartResponse?
    var pairingBusy: Bool = false
    var pairingError: String?
    var newlyPairedDevice: PairedDeviceInfo?

    // Setup wizard action state
    var setupBusy: Bool = false
    var setupMessage: String?

    // Strictly user-initiated update check (zero background phone-home)
    var updateCheckState: UpdateCheckState = .idle

    var appVersion: String {
        (Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String)?
            .trimmingCharacters(in: .whitespacesAndNewlines)
            .nilIfEmpty ?? "0.8.2"
    }

    var hasCompletedOnboarding: Bool {
        didSet {
            UserDefaults.standard.set(hasCompletedOnboarding, forKey: Self.onboardingCompletedKey)
        }
    }

    var notificationsEnabled: Bool {
        didSet {
            notifier.enabled = notificationsEnabled
        }
    }

    var instrumentSoundsEnabled: Bool {
        didSet {
            notifier.instrumentSoundsEnabled = instrumentSoundsEnabled
        }
    }

    var showRunway: Bool {
        didSet {
            UserDefaults.standard.set(showRunway, forKey: Self.showRunwayKey)
        }
    }

    var showIdleFlightLog: Bool {
        didSet {
            UserDefaults.standard.set(showIdleFlightLog, forKey: Self.showIdleFlightLogKey)
        }
    }

    var handoffNudgeEnabled: Bool {
        didSet {
            UserDefaults.standard.set(handoffNudgeEnabled, forKey: Self.handoffNudgeEnabledKey)
        }
    }

    var handoffThresholdPct: Int {
        didSet {
            UserDefaults.standard.set(handoffThresholdPct, forKey: Self.handoffThresholdPctKey)
        }
    }

    // Phase 4A: Smart Awake Guard (Opt-in, default OFF) + Global Hotkey (⌘⇧H)
    var awakeGuardEnabled: Bool {
        didSet {
            UserDefaults.standard.set(awakeGuardEnabled, forKey: Self.awakeGuardEnabledKey)
            reconcileAwakeGuard(forceReport: true)
        }
    }

    var awakeGuardOnlyOnAC: Bool {
        didSet {
            UserDefaults.standard.set(awakeGuardOnlyOnAC, forKey: Self.awakeGuardOnlyACKey)
            reconcileAwakeGuard(forceReport: true)
        }
    }

    var awakeGuardMinBatteryPct: Int {
        didSet {
            UserDefaults.standard.set(awakeGuardMinBatteryPct, forKey: Self.awakeGuardMinBatteryKey)
            reconcileAwakeGuard(forceReport: true)
        }
    }

    var awakeGuardMaxMinutes: Int {
        didSet {
            UserDefaults.standard.set(awakeGuardMaxMinutes, forKey: Self.awakeGuardMaxMinKey)
            reconcileAwakeGuard(forceReport: true)
        }
    }

    var awakeGuardActive: Bool = false
    var hostPowerState: HostPowerState? = nil

    var globalHotkeyEnabled: Bool {
        didSet {
            UserDefaults.standard.set(globalHotkeyEnabled, forKey: Self.globalHotkeyEnabledKey)
            syncGlobalHotkey()
        }
    }

    /// Opt-in Tier 1 AppleEvents tab scripting for iTerm2 & Terminal.app (default OFF = pure Tier 0 Zero-TCC).
    var allowTerminalTabScripting: Bool {
        didSet {
            UserDefaults.standard.set(allowTerminalTabScripting, forKey: Self.allowTerminalTabScriptingKey)
        }
    }

    var loginItemEnabled: Bool {
        daemon.isLoginItemEnabled
    }

    @ObservationIgnored private var streamTask: Task<Void, Never>?
    @ObservationIgnored private var pairingPollTask: Task<Void, Never>?
    @ObservationIgnored private var powerMonitorTask: Task<Void, Never>?
    @ObservationIgnored private var lastReportedPower: HostPowerState?
    @ObservationIgnored private var started = false
    @ObservationIgnored private var gateConfigSyncInFlight = false

    init() {
        let localClient = LocalHerdallClient()
        self.client = localClient
        self.daemon = DaemonManager(client: localClient)
        let localNotifier = MacNotifier()
        self.notifier = localNotifier
        self.hasCompletedOnboarding = UserDefaults.standard.bool(forKey: Self.onboardingCompletedKey)
        self.notificationsEnabled = localNotifier.enabled
        self.instrumentSoundsEnabled = localNotifier.instrumentSoundsEnabled
        let defaults = UserDefaults.standard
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
        self.notifier.onMuteFromNotification = { [weak self] sessionKey in
            self?.muteSession(sessionKey, muted: true)
        }
        self.notifier.onDeferGateFromNotification = { [weak self] sessionKey in
            guard let self,
                  let gate = self.missionState.sessions[sessionKey]?.waiting?.gate
            else { return }
            self.decideGate(gate, decision: .deferToTerminal)
        }
    }

    func startIfNeeded() {
        guard !started else { return }
        started = true
        notifier.requestAuthorizationIfNeeded()
        syncGlobalHotkey()
        startPowerMonitorLoop()

        Task {
            connectionState = .starting
            let ready = await daemon.ensureDaemonRunning()
            if ready {
                await refreshSetupAndDevices()
                if let st = setupStatus, st.agents.contains(where: \.hooksInstalled) {
                    // Already configured via CLI or previous run
                    if !hasCompletedOnboarding {
                        hasCompletedOnboarding = true
                    }
                }
                startStreamLoop()
            } else {
                connectionState = .offline("Could not start local Herdall daemon.")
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

    /// Triggered by global hotkey `⌘⇧H`: teleports straight to the highest-priority session
    /// needing attention (WaitingInput -> Error -> Critical Advisory -> Running).
    func jumpToNextPrioritySession() {
        let sessions = missionState.stageSessions
        let target = sessions.first(where: { $0.status == .waitingInput })
            ?? sessions.first(where: { $0.status == .error })
            ?? sessions.first(where: { $0.advisories.contains(where: { $0.severity == .critical }) })
            ?? sessions.first(where: { $0.status.isActive })
            ?? sessions.first
        guard let target else {
            NSApp.activate(ignoringOtherApps: true)
            return
        }
        selectedSessionKey = target.sessionKey
        focusAgentApp(for: target)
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
        let activeCount = missionState.summary.running + missionState.summary.waiting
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

    // MARK: - Live A2UI SSE Loop

    private func startStreamLoop() {
        streamTask?.cancel()
        streamTask = Task { [weak self] in
            guard let self else { return }
            var attempt = 0
            while !Task.isCancelled {
                let watched = self.activeDetailSessionKey
                do {
                    try await self.client.streamA2ui(
                        detailSession: watched,
                        onConnected: { [weak self] in
                            Task { @MainActor [weak self] in
                                attempt = 0
                                self?.connectionState = .connected
                            }
                        },
                        onDataFrame: { [weak self] json in
                            Task { @MainActor [weak self] in
                                guard let self else { return }
                                if self.store.applyRawJson(json) {
                                    self.missionState = self.store.missionState
                                    self.detailState = self.store.detailState
                                    self.syncSelectedKey()
                                    self.reconcileAwakeGuard(forceReport: false)
                                    if self.missionState.isInitialLoaded {
                                        self.notifier.syncAttentionAlerts(self.missionState.attention, sessions: self.missionState.sessions)
                                        self.notifier.syncSessionTransitions(self.missionState.sessions)
                                        if !self.gateConfig.enabled,
                                           !self.gateConfigSyncInFlight,
                                           self.missionState.sessions.values.contains(where: { $0.waiting?.gate != nil })
                                        {
                                            self.gateConfigSyncInFlight = true
                                            Task { [weak self] in
                                                guard let self else { return }
                                                defer { self.gateConfigSyncInFlight = false }
                                                await self.refreshSetupAndDevices()
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    )
                } catch {
                    if Task.isCancelled { break }
                    attempt += 1
                    self.connectionState = .reconnecting(attempt)
                    let delaySec = min(8.0, pow(1.5, Double(min(attempt, 5))))
                    try? await Task.sleep(nanoseconds: UInt64(delaySec * 1_000_000_000))
                    _ = await self.daemon.ensureDaemonRunning()
                }
            }
        }
    }

    private func syncSelectedKey() {
        let keys = missionState.stageSessions.map(\.sessionKey)
        if keys.isEmpty {
            selectedSessionKey = nil
        } else if let cur = selectedSessionKey, keys.contains(cur) {
            return
        } else {
            selectedSessionKey = keys.first
        }
    }

    // MARK: - Session Actions

    func openSessionDetail(_ sessionKey: String) {
        activeDetailSessionKey = sessionKey
        store.setWatchedDetailSession(sessionKey)
        detailState = store.detailState
        startStreamLoop()
        Task {
            if let raw = try? await client.fetchSurfaceRaw(surfaceId: "\(sessionDetailSurfacePrefix)\(sessionKey)") {
                if store.applyRawJson(raw) {
                    detailState = store.detailState
                }
            }
        }
    }

    func closeSessionDetail() {
        guard activeDetailSessionKey != nil else { return }
        activeDetailSessionKey = nil
        store.setWatchedDetailSession(nil)
        detailState = nil
        startStreamLoop()
    }

    func pinSession(_ sessionKey: String, pinned: Bool) {
        dispatchAction(pinned ? "pin_session" : "unpin_session", sessionKey: sessionKey)
    }

    func muteSession(_ sessionKey: String, muted: Bool) {
        dispatchAction(muted ? "mute_session" : "unmute_session", sessionKey: sessionKey)
    }

    func dismissSession(_ sessionKey: String) {
        dispatchAction("dismiss_ended", sessionKey: sessionKey)
    }

    func dismissAllErrors() {
        let keys = missionState.dismissibleErrorSessions.map(\.sessionKey)
        guard !keys.isEmpty else { return }
        Task {
            for key in keys {
                do {
                    try await client.sendAction(function: "dismiss_ended", sessionKey: key)
                } catch {
                    actionError = error.localizedDescription
                }
            }
        }
    }

    func focusAgentApp(for session: SessionSnapshot) {
        let matched = setupStatus?.agents.first(where: { $0.agent == session.agent })
        let extra = matched?.bundleIds ?? []
        Task { [weak self] in
            guard let self else { return }
            let hints = try? await self.client.fetchTeleportHints(sessionKey: session.sessionKey)
            self.daemon.teleportToSession(
                agent: session.agent,
                surface: session.surface,
                hints: hints,
                extraBundleIds: extra,
                allowAppleEvents: self.allowTerminalTabScripting
            )
        }
    }

    func focusAgentApp(_ agent: AgentKind, extraBundleIds: [String] = []) {
        let matched = setupStatus?.agents.first(where: { $0.agent == agent })
        daemon.focusAgentApp(agent: agent, extraBundleIds: extraBundleIds + (matched?.bundleIds ?? []))
    }

    // MARK: - Phase 2: Baton Pass Handoff (Loopback Read-Only)

    func openHandoff(for sessionKey: String, target: AgentKind? = nil) {
        activeHandoffSessionKey = sessionKey
        handoffSelectedTarget = target
        handoffError = nil
        handoffCopiedNotice = nil
        handoffBusy = true
        Task {
            do {
                let resp = try await client.fetchHandoff(sessionKey: sessionKey, targetAgent: target)
                guard activeHandoffSessionKey == sessionKey else { return }
                handoffResponse = resp
                handoffSelectedTarget = target ?? resp.recommendedTarget ?? resp.candidates.first?.agent
                handoffBusy = false
            } catch {
                guard activeHandoffSessionKey == sessionKey else { return }
                handoffError = error.localizedDescription
                handoffBusy = false
            }
        }
    }

    func selectHandoffTarget(_ target: AgentKind) {
        guard let key = activeHandoffSessionKey else { return }
        handoffSelectedTarget = target
        handoffCopiedNotice = nil
        handoffBusy = true
        Task {
            do {
                let resp = try await client.fetchHandoff(sessionKey: key, targetAgent: target)
                guard activeHandoffSessionKey == key else { return }
                handoffResponse = resp
                handoffBusy = false
            } catch {
                guard activeHandoffSessionKey == key else { return }
                handoffError = error.localizedDescription
                handoffBusy = false
            }
        }
    }

    func copyHandoffBrief(andFocusTarget: Bool) {
        guard let resp = handoffResponse else { return }
        let pb = NSPasteboard.general
        pb.clearContents()
        pb.setString(resp.briefMarkdown, forType: .string)

        let target = handoffSelectedTarget ?? resp.recommendedTarget
        let targetName = target?.displayName ?? "your backup agent"
        handoffCopiedNotice = "Copied — press ⌘V in \(targetName)"

        if andFocusTarget, let target {
            let bundleIds = resp.candidates.first(where: { $0.agent == target })?.bundleIds ?? []
            let root = activeHandoffSessionKey
                .flatMap { missionState.sessions[$0] }
                .flatMap { $0.projectRoot ?? $0.cwd }
            daemon.openInTargetAgent(
                agent: target,
                projectRoot: root,
                briefMarkdown: resp.briefMarkdown,
                extraBundleIds: bundleIds,
                allowAppleEvents: allowTerminalTabScripting
            )
        }
    }

    func launchPlanModeHandoff() {
        guard let sessionKey = activeHandoffSessionKey,
              let resp = handoffResponse,
              let target = handoffSelectedTarget ?? resp.recommendedTarget
        else { return }
        handoffBusy = true
        handoffError = nil
        Task {
            defer { handoffBusy = false }
            do {
                let res = try await client.launchPlanModeHandoff(sessionKey: sessionKey, targetAgent: target)
                handoffCopiedNotice = "Launched \(res.targetAgent.displayName) in Plan Mode (\(res.launched))"
            } catch {
                handoffError = error.localizedDescription
            }
        }
    }

    func updateHandoffConfig(
        allowRemotePlanHandoff: Bool? = nil,
        allowRemoteIdleReply: Bool? = nil,
        addRepoRoot: String? = nil,
        removeRepoRoot: String? = nil,
        addDeviceId: String? = nil,
        removeDeviceId: String? = nil
    ) async {
        setupBusy = true
        setupMessage = nil
        defer { setupBusy = false }
        do {
            handoffConfig = try await client.updateHandoffConfig(
                allowRemotePlanHandoff: allowRemotePlanHandoff,
                allowRemoteIdleReply: allowRemoteIdleReply,
                addRepoRoot: addRepoRoot,
                removeRepoRoot: removeRepoRoot,
                addDeviceId: addDeviceId,
                removeDeviceId: removeDeviceId
            )
        } catch {
            setupMessage = error.localizedDescription
        }
    }

    func updateFilePreviewConfig(_ next: FilePreviewConfig) async {
        filePreviewUpdating = true
        setupMessage = nil
        defer { filePreviewUpdating = false }
        do {
            filePreviewConfig = try await client.updateFilePreviewConfig(next)
        } catch {
            setupMessage = error.localizedDescription
        }
    }

    func closeHandoff() {
        activeHandoffSessionKey = nil
        handoffResponse = nil
        handoffSelectedTarget = nil
        handoffError = nil
        handoffCopiedNotice = nil
        handoffBusy = false
    }

    // MARK: - Phase 3: Opt-In Permission Approval Gate

    func decideGate(
        _ gate: PendingGateInfo,
        decision: GateDecision,
        reason: String? = nil,
        answers: [String: String]? = nil,
        rememberForSession: Bool = false
    ) {
        guard !gateBusyIds.contains(gate.gateId) else { return }
        gateBusyIds.insert(gate.gateId)
        actionError = nil
        Task {
            defer { gateBusyIds.remove(gate.gateId) }
            do {
                _ = try await client.decideGate(
                    gateId: gate.gateId,
                    payloadDigest: gate.payloadDigest,
                    decision: decision,
                    reason: reason,
                    answers: answers,
                    rememberForSession: rememberForSession
                )
            } catch {
                actionError = error.localizedDescription
            }
        }
    }

    /// "More time" on a lease-capable gate: asks the daemon to move the deadline by one step
    /// (capped at `maxExpiresAtMs`) and applies the returned deadline locally.
    func extendGate(_ gate: PendingGateInfo) {
        guard gate.isExtendable, !gateExtendBusyIds.contains(gate.gateId) else { return }
        gateExtendBusyIds.insert(gate.gateId)
        actionError = nil
        Task {
            defer { gateExtendBusyIds.remove(gate.gateId) }
            do {
                let resp = try await client.extendGate(gateId: gate.gateId, payloadDigest: gate.payloadDigest)
                if resp.expiresAtMs > 0,
                   store.applyGateExpiry(
                       gateId: gate.gateId,
                       expiresAtMs: resp.expiresAtMs,
                       maxExpiresAtMs: resp.maxExpiresAtMs
                   )
                {
                    missionState = store.missionState
                    detailState = store.detailState
                }
            } catch {
                actionError = error.localizedDescription
            }
        }
    }

    func updateGateConfig(
        enabled: Bool? = nil,
        allowLocalMac: Bool? = nil,
        allowRemoteLan: Bool? = nil,
        allowRemoteRelay: Bool? = nil,
        timeoutSec: Int? = nil,
        addDeviceId: String? = nil,
        removeDeviceId: String? = nil,
        addAgent: AgentKind? = nil,
        removeAgent: AgentKind? = nil
    ) async {
        setupBusy = true
        setupMessage = nil
        defer { setupBusy = false }
        let turningOnFromOff = (enabled == true && !gateConfig.enabled)
        let effLocal = allowLocalMac ?? (turningOnFromOff ? true : nil)
        let effLan = allowRemoteLan ?? (turningOnFromOff ? true : nil)
        let effRelay = allowRemoteRelay ?? (turningOnFromOff ? true : nil)
        do {
            gateConfig = try await client.updateGateConfig(
                enabled: enabled,
                allowLocalMac: effLocal,
                allowRemoteLan: effLan,
                allowRemoteRelay: effRelay,
                timeoutSec: timeoutSec,
                addDeviceId: addDeviceId,
                removeDeviceId: removeDeviceId,
                addAgent: addAgent,
                removeAgent: removeAgent
            )
            await refreshSetupAndDevices()
        } catch {
            setupMessage = error.localizedDescription
        }
    }

    func setDeviceApprovalAllowed(deviceId: String, allowed: Bool) async {
        await updateGateConfig(
            addDeviceId: allowed ? deviceId : nil,
            removeDeviceId: allowed ? nil : deviceId
        )
    }

    func setGateAgentEnabled(_ agent: AgentKind, enabled: Bool) async {
        await updateGateConfig(
            addAgent: enabled ? agent : nil,
            removeAgent: enabled ? nil : agent
        )
    }

    // MARK: - Phase 5: Agent Post-It Steering, Safe Brake, Watch This Turn & Catch-Up Digest

    func watchTurn(_ sessionKey: String, watched: Bool) {
        dispatchAction(watched ? "watch_turn" : "unwatch_turn", sessionKey: sessionKey)
    }

    func enqueueSteering(sessionKey: String, mode: SteeringMode, text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, !steeringBusy else { return }
        steeringBusy = true
        actionError = nil
        Task {
            defer { steeringBusy = false }
            do {
                _ = try await client.enqueueSteering(sessionKey: sessionKey, mode: mode, text: trimmed)
            } catch {
                actionError = error.localizedDescription
            }
        }
    }

    func cancelSteering(sessionKey: String) {
        guard !steeringBusy else { return }
        steeringBusy = true
        actionError = nil
        Task {
            defer { steeringBusy = false }
            do {
                _ = try await client.cancelSteering(sessionKey: sessionKey)
            } catch {
                actionError = error.localizedDescription
            }
        }
    }

    func requestSafeBrake(sessionKey: String, reason: String? = nil) {
        guard !steeringBusy else { return }
        steeringBusy = true
        actionError = nil
        Task {
            defer { steeringBusy = false }
            do {
                _ = try await client.requestSafeBrake(sessionKey: sessionKey, reason: reason)
            } catch {
                actionError = error.localizedDescription
            }
        }
    }

    func updateSteeringConfig(
        enabled: Bool? = nil,
        allowLocalMac: Bool? = nil,
        allowRemoteLan: Bool? = nil,
        allowRemoteRelay: Bool? = nil,
        addDeviceId: String? = nil,
        removeDeviceId: String? = nil
    ) async {
        setupBusy = true
        setupMessage = nil
        defer { setupBusy = false }
        let turningOnFromOff = (enabled == true && !steeringConfig.enabled)
        let effLocal = allowLocalMac ?? (turningOnFromOff ? true : nil)
        let effLan = allowRemoteLan ?? (turningOnFromOff ? true : nil)
        let effRelay = allowRemoteRelay ?? (turningOnFromOff ? true : nil)
        do {
            steeringConfig = try await client.updateSteeringConfig(
                enabled: enabled,
                allowLocalMac: effLocal,
                allowRemoteLan: effLan,
                allowRemoteRelay: effRelay,
                addDeviceId: addDeviceId,
                removeDeviceId: removeDeviceId
            )
            await refreshSetupAndDevices()
        } catch {
            setupMessage = error.localizedDescription
        }
    }

    func setDeviceSteeringAllowed(deviceId: String, allowed: Bool) async {
        await updateSteeringConfig(
            addDeviceId: allowed ? deviceId : nil,
            removeDeviceId: allowed ? nil : deviceId
        )
    }

    func onPopoverOpened() {
        let nowMs = Int64(Date().timeIntervalSince1970 * 1000)
        let awayMs = nowMs - lastPopoverSeenMs
        lastPopoverSeenMs = nowMs
        guard awayMs >= 15 * 60 * 1000 else { return }
        let sinceMs = nowMs - awayMs
        Task {
            if let digest = try? await client.fetchCatchUpDigest(sinceMs: sinceMs),
               digest.hasNoteworthyActivity
            {
                catchUpDigest = digest
            }
        }
    }

    func dismissCatchUpDigest() {
        catchUpDigest = nil
    }

    private func dispatchAction(_ function: String, sessionKey: String) {
        Task {
            do {
                try await client.sendAction(function: function, sessionKey: sessionKey)
            } catch {
                actionError = error.localizedDescription
            }
        }
    }

    // MARK: - Setup, Hooks, Bridge & Devices

    func refreshSetupAndDevices() async {
        do {
            async let st = client.fetchSetupStatus()
            async let devs = client.fetchDevices()
            async let relay = try? client.fetchRelayStatus()
            async let gate = try? client.fetchGateConfig()
            async let steer = try? client.fetchSteeringConfig()
            async let hCfg = try? client.fetchHandoffConfig()
            async let fpCfg = try? client.fetchFilePreviewConfig()
            let (statusVal, devicesVal, relayVal, gateVal, steerVal, hCfgVal, fpCfgVal) = try await (st, devs, relay, gate, steer, hCfg, fpCfg)
            setupStatus = statusVal
            pairedDevices = devicesVal
            if let relayVal {
                relayStatus = relayVal
            }
            if let gateVal {
                gateConfig = gateVal
            }
            if let steerVal {
                steeringConfig = steerVal
            }
            if let hCfgVal {
                handoffConfig = hCfgVal
            }
            if let fpCfgVal {
                filePreviewConfig = fpCfgVal
            }
        } catch {
            // Keep prior state if transient
        }
    }

    func setRelayEnabled(_ enabled: Bool) async {
        setupBusy = true
        setupMessage = nil
        defer { setupBusy = false }
        do {
            relayStatus = try await client.updateRelayConfig(enabled: enabled)
        } catch {
            setupMessage = error.localizedDescription
        }
    }

    func setRelayPrivacyMode(_ enabled: Bool) async {
        setupBusy = true
        setupMessage = nil
        defer { setupBusy = false }
        do {
            relayStatus = try await client.updateRelayConfig(pushPrivacyMode: enabled)
        } catch {
            setupMessage = error.localizedDescription
        }
    }

    func setRelayUrl(_ rawUrl: String) async {
        setupBusy = true
        setupMessage = nil
        defer { setupBusy = false }
        do {
            relayStatus = try await client.updateRelayConfig(url: rawUrl)
            setupMessage = "Relay URL saved."
        } catch {
            setupMessage = error.localizedDescription
        }
    }

    func rotateRelayRoom() async {
        setupBusy = true
        setupMessage = nil
        defer { setupBusy = false }
        do {
            relayStatus = try await client.rotateRelayRoom()
            setupMessage = "Relay room rotated. Re-pair remote mobile devices to resume 5G access."
        } catch {
            setupMessage = error.localizedDescription
        }
    }

    func applyOnboardingSetup(
        enabledAgents: [AgentKind],
        enableBridge: Bool,
        enableLoginItem: Bool
    ) async -> Bool {
        setupBusy = true
        setupMessage = nil
        defer { setupBusy = false }

        do {
            _ = await daemon.ensureDaemonRunning()
            _ = try await client.syncHooks(agents: enabledAgents, installBin: true)
            let bridgeRes = try await client.updateBridgeConfig(enabled: enableBridge, advertiseMdns: true)
            if daemon.isBundledApp {
                try? daemon.setLoginItem(enabled: enableLoginItem)
            }
            if bridgeRes.restartRequired {
                _ = await daemon.restartDaemon()
                startStreamLoop()
            }
            await refreshSetupAndDevices()
            return true
        } catch {
            setupMessage = error.localizedDescription
            return false
        }
    }

    func syncHooks(enabledAgents: [AgentKind]) async {
        setupBusy = true
        setupMessage = nil
        defer { setupBusy = false }
        do {
            _ = try await client.syncHooks(agents: enabledAgents, installBin: true)
            await refreshSetupAndDevices()
        } catch {
            setupMessage = error.localizedDescription
        }
    }

    func setBridgeEnabled(_ enabled: Bool) async {
        setupBusy = true
        setupMessage = nil
        defer { setupBusy = false }
        do {
            let res = try await client.updateBridgeConfig(enabled: enabled, advertiseMdns: true)
            if res.restartRequired {
                _ = await daemon.restartDaemon()
                startStreamLoop()
            }
            await refreshSetupAndDevices()
        } catch {
            setupMessage = error.localizedDescription
        }
    }

    func setLoginItem(enabled: Bool) {
        do {
            try daemon.setLoginItem(enabled: enabled)
        } catch {
            actionError = error.localizedDescription
        }
    }

    func revokeDevice(_ deviceId: String) async {
        do {
            try await client.revokeDevice(deviceId: deviceId)
            await refreshSetupAndDevices()
        } catch {
            actionError = error.localizedDescription
        }
    }

    // MARK: - Live Pairing QR + Auto-Confirmation Polling

    func startPairingSession() {
        pairingPollTask?.cancel()
        pairingBusy = true
        pairingError = nil
        newlyPairedDevice = nil

        Task {
            defer { pairingBusy = false }
            do {
                // Ensure at least one transport (LAN TLS Bridge or Remote E2EE Relay) is active before requesting QR
                if setupStatus?.bridge.listening != true && relayStatus?.enabled != true {
                    let res = try await client.updateBridgeConfig(enabled: true, advertiseMdns: true)
                    if res.restartRequired {
                        _ = await daemon.restartDaemon()
                        startStreamLoop()
                    }
                    await refreshSetupAndDevices()
                }
                let started = try await client.startPairing()
                activePairing = started
                beginPairingStatusPolling()
            } catch {
                pairingError = error.localizedDescription
            }
        }
    }

    func stopPairingPolling() {
        pairingPollTask?.cancel()
        pairingPollTask = nil
    }

    private func beginPairingStatusPolling() {
        pairingPollTask?.cancel()
        pairingPollTask = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                guard let self, !Task.isCancelled else { break }
                if let st = try? await self.client.fetchPairingStatus() {
                    if let paired = st.lastPaired {
                        self.newlyPairedDevice = paired
                        self.activePairing = nil
                        await self.refreshSetupAndDevices()
                        break
                    }
                    if !st.pending {
                        // Code expired
                        break
                    }
                }
            }
        }
    }

    func copyPairingUri() {
        guard let uri = activePairing?.pairingUri else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(uri, forType: .string)
    }

    // MARK: - Opt-in Update Check (Manual Only)

    func checkForUpdates() async {
        guard updateCheckState != .checking else { return }
        updateCheckState = .checking

        let endpoint = ProcessInfo.processInfo.environment["HERDALL_RELEASES_API_URL"]
            ?? "https://api.github.com/repos/Herdall-Dev/herdall-releases/releases/latest"
        guard let url = URL(string: endpoint) else {
            updateCheckState = .failed("Invalid release feed URL.")
            return
        }

        var req = URLRequest(url: url, timeoutInterval: 8)
        req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        req.setValue("HerdallMac/\(appVersion)", forHTTPHeaderField: "User-Agent")

        do {
            let (data, resp) = try await URLSession.shared.data(for: req)
            guard let http = resp as? HTTPURLResponse else {
                updateCheckState = .failed("Unexpected server response.")
                return
            }
            if http.statusCode == 404 {
                updateCheckState = .upToDate(appVersion)
                return
            }
            guard (200...299).contains(http.statusCode) else {
                updateCheckState = .failed("Update check returned HTTP \(http.statusCode).")
                return
            }
            struct GitHubRelease: Decodable {
                let tagName: String
                let htmlUrl: String
                enum CodingKeys: String, CodingKey {
                    case tagName = "tag_name"
                    case htmlUrl = "html_url"
                }
            }
            let release = try JSONDecoder().decode(GitHubRelease.self, from: data)
            let remoteVersion = release.tagName.trimmingCharacters(in: .whitespacesAndNewlines)
                .replacingOccurrences(of: "^v", with: "", options: .regularExpression)
            if Self.isNewerVersion(remoteVersion, than: appVersion),
               let downloadUrl = URL(string: release.htmlUrl) {
                updateCheckState = .available(version: remoteVersion, url: downloadUrl)
            } else {
                updateCheckState = .upToDate(appVersion)
            }
        } catch {
            updateCheckState = .failed("Could not reach release server.")
        }
    }

    static func isNewerVersion(_ remote: String, than current: String) -> Bool {
        let parse: (String) -> [Int] = { raw in
            raw.split(separator: ".").map { part in
                Int(part.prefix { $0.isNumber }) ?? 0
            }
        }
        let r = parse(remote)
        let c = parse(current)
        let count = max(r.count, c.count)
        for idx in 0..<count {
            let rv = idx < r.count ? r[idx] : 0
            let cv = idx < c.count ? c[idx] : 0
            if rv != cv { return rv > cv }
        }
        return false
    }

    // MARK: - Menu Bar Summary

    var menuBarIconName: String {
        if missionState.hasUnmutedWaitingAlert {
            return "exclamationmark.circle.fill"
        }
        if missionState.summary.running > 0 {
            return "sparkles"
        }
        return "circle.dotted"
    }

    var menuBarBadgeText: String? {
        let waiting = missionState.alertSessions.filter { $0.status == .waitingInput && !$0.muted }.count
        if waiting > 0 { return "\(waiting)" }
        let running = missionState.summary.running
        if running > 0 { return "\(running)" }
        return nil
    }
}

private extension String {
    var nilIfEmpty: String? { isEmpty ? nil : self }
}
