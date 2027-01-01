import HerdallShared
import SwiftUI

/// Everything that can be pushed. There is one stack and no tabs.
enum Route: Hashable {
    case session(String)
    case about(String)
    case activity(String)
    case file(sessionKey: String, path: String)
    case limits
    case history
    case settings
    case computer(String)
}

struct ScreenshotDraft: Identifiable {
    let id = UUID()
    let data: Data
    let sessionKey: String?
    let caption: String
}

/// The app shell: one navigation stack, the shared sheets, deep links, haptics and announcements.
struct RootView: View {
    @Environment(HerdallAppModel.self) private var model
    @Environment(\.scenePhase) private var scenePhase

    @State private var path: [Route] = []
    /// The request a notification pointed at, so an answered one can say so.
    @State private var linkedGateIds: [String: String] = [:]
    @State private var screenshotDraft: ScreenshotDraft?
    @State private var transitionHaptics = TransitionHaptics()

    /// The session whose detail is on the stack, also while a file or its log is pushed on top.
    private var openSessionKey: String? {
        for route in path.reversed() {
            if case .session(let key) = route { return key }
        }
        return nil
    }

    var body: some View {
        @Bindable var crashReports = CrashReports.shared
        NavigationStack(path: $path) {
            AgentListView(path: $path)
                .navigationDestination(for: Route.self, destination: destination)
        }
        .onChange(of: openSessionKey, initial: true) { old, new in
            openSessionChanged(from: old, to: new)
        }
        .onChange(of: scenePhase) { _, phase in
            if phase == .background { markSeen(openSessionKey) }
        }
        .onChange(of: model.inboxNotice) { _, notice in
            guard let notice, !notice.isEmpty else { return }
            model.confirm(notice)
            model.clearInboxNotice()
        }
        .onChange(of: model.confirmation) { _, text in
            if let text { AccessibilityNotification.Announcement(text).post() }
        }
        .onChange(of: model.actionError) { _, text in announceProblem(text) }
        .onChange(of: model.handoffError) { _, text in announceProblem(text) }
        .onAppear(perform: openPendingLink)
        .onChange(of: model.pendingSessionDeepLinkKey) { _, _ in openPendingLink() }
        .onChange(of: model.pendingLimits) { _, _ in openPendingLink() }
        .onChange(of: model.pendingDeepLinkUri) { _, _ in openPendingLink() }
        .onChange(of: model.missionState.isInitialLoaded) { _, _ in openPendingLink() }
        .onChange(of: holdsLinks) { _, holds in if !holds { openPendingLink() } }
        .onChange(of: TransitionHaptics.signature(model.missionState)) { _, _ in
            transitionHaptics.update(
                model.missionState, announcesTurnsAfterSecs: model.hostCapabilities.announcesTurnsAfterSecs
            )
        }
        .alert(L10n.crashTitle, isPresented: $crashReports.asks) {
            Button(L10n.crashSend) { crashReports.answer(.send) }
            Button(L10n.crashAlways) { crashReports.answer(.alwaysSend) }
            Button(L10n.crashDelete, role: .cancel) { crashReports.answer(.delete) }
        } message: {
            Text(L10n.crashText)
        }
        .sheet(isPresented: pairSheet) { PairHostView() }
        .sheet(isPresented: handoffSheet) { HandoffSheet(sessionKey: model.handoffSessionKey) }
        .fullScreenCover(item: $screenshotDraft) { draft in
            ScreenshotView(draft: draft) { screenshotDraft = nil }
        }
        #if DEBUG
        .onAppear {
            if let start = DebugLaunch.startPath {
                path = start
                // Only the page in front appears, so the history below it would stay empty.
                if start.first == .history { model.loadHistory() }
            }
            openDebugSheet()
        }
        #endif
    }

    #if DEBUG
    private func openDebugSheet() {
        guard let sheet = DebugLaunch.sheet else { return }
        switch sheet {
        case "pair": model.showPairSheet = true
        case "pair-link", "pair-error":
            model.pendingDeepLinkUri = "herdall://pair?v=1&h=192.0.2.10&p=7420&n=studio-mac"
            if sheet == "pair-error" {
                Task {
                    try? await Task.sleep(for: .seconds(1))
                    model.pairingError = "Connection timed out"
                }
            }
        case "screenshot":
            screenshotDraft = ScreenshotDraft(data: DebugLaunch.samplePicture, sessionKey: openSessionKey, caption: "")
        case let key where key.hasPrefix("handoff:"):
            let session = String(key.dropFirst("handoff:".count))
            Task {
                // The sample story needs a moment to arrive.
                try? await Task.sleep(for: .seconds(1))
                model.openHandoff(sessionKey: session)
            }
        default: break
        }
    }
    #endif

    @ViewBuilder
    private func destination(_ route: Route) -> some View {
        switch route {
        case .session(let key):
            SessionView(
                sessionKey: key,
                linkedGateId: linkedGateIds[key],
                path: $path,
                screenshotDraft: $screenshotDraft
            )
            .id(key)
        case .about(let key):
            AboutSessionView(sessionKey: key, path: $path)
        case .activity(let key):
            ActivityLogView(sessionKey: key)
        case .file(let key, let filePath):
            FilePreviewView(sessionKey: key, path: filePath)
        case .limits:
            LimitsView()
        case .history:
            HistoryView(path: $path)
        case .settings:
            SettingsView(path: $path)
        case .computer(let hostId):
            ComputerView(hostId: hostId, path: $path)
        }
    }

    // MARK: - Open session

    private func openSessionChanged(from old: String?, to new: String?) {
        // Marked when it closes, not when it opens: the row stays where it was while you read.
        if old != new { markSeen(old) }
        if let new {
            model.openSessionDetail(new)
        } else if old != nil {
            model.closeSessionDetail()
        }
    }

    private func markSeen(_ key: String?) {
        guard let key, let session = model.missionState.sessions[key] else { return }
        model.markOutcomeSeen(session)
    }

    /// Something typed, drawn or being paired is on top. An alert or a link waits until it is done.
    private var holdsLinks: Bool {
        screenshotDraft != nil || model.isWritingNote || (model.showPairSheet && model.pairingBusy)
    }

    /// Opens what an alert or a link asked for, in front of everything else.
    private func openPendingLink() {
        guard !holdsLinks else { return }
        if model.pendingDeepLinkUri != nil {
            // The sheet takes the link itself.
            model.closeHandoffSheet()
            model.showPairSheet = true
            return
        }
        if model.pendingLimits {
            model.pendingLimits = false
            closeSheets()
            path = [.limits]
            return
        }
        guard let key = model.pendingSessionDeepLinkKey, !key.isEmpty else { return }
        guard model.missionState.isInitialLoaded || model.missionState.sessions[key] != nil else { return }
        closeSheets()
        linkedGateIds[key] = model.pendingSessionDeepLinkGateId.flatMap { $0.isEmpty ? nil : $0 }
        model.consumeSessionDeepLink()
        path = [.session(key)]
    }

    private func announceProblem(_ text: String?) {
        guard let text, !text.isEmpty else { return }
        HerdallHaptics.error()
        AccessibilityNotification.Announcement(text).post()
    }

    // MARK: - Shared sheets

    private func closeSheets() {
        model.closeHandoffSheet()
        model.showPairSheet = false
    }

    private var pairSheet: Binding<Bool> {
        Binding { model.showPairSheet } set: { model.showPairSheet = $0 }
    }

    private var handoffSheet: Binding<Bool> {
        Binding { model.showHandoffSheet } set: { model.showHandoffSheet = $0 }
    }
}

/// One tap of the haptic engine when a session that was working now waits, failed or finished. Finished
/// work counts by the computer's own setting for long tasks, as its push alerts do.
private struct TransitionHaptics {
    private var sessions: [String: SessionSnapshot]?
    private var lastPlayedAt = Date.distantPast

    static func signature(_ mission: MissionControlUiState) -> String {
        guard mission.isInitialLoaded else { return "" }
        return mission.orderedSessions
            .map { "\($0.sessionKey):\($0.status.name):\($0.isCompletedState):\($0.muted)" }
            .joined(separator: "|")
    }

    mutating func update(_ mission: MissionControlUiState, announcesTurnsAfterSecs: Int64) {
        guard mission.isInitialLoaded else { return }
        let previous = sessions
        sessions = Dictionary(mission.orderedSessions.map { ($0.sessionKey, $0) }, uniquingKeysWith: { $1 })
        guard let previous else { return }

        let changed = mission.orderedSessions.filter { !$0.muted && previous[$0.sessionKey]?.status == .running }
        let play: () -> Void
        if changed.contains(where: { $0.status == .waitingInput }) {
            play = HerdallHaptics.warning
        } else if changed.contains(where: { $0.status == .error }) {
            play = HerdallHaptics.error
        } else if changed.contains(where: { now in
            guard let before = previous[now.sessionKey] else { return false }
            return HerdallModelsKt.isFinishedTurnWorthAnAlert(
                before: before, now: now, announcesTurnsAfterSecs: announcesTurnsAfterSecs
            )
        }) {
            play = HerdallHaptics.success
        } else {
            return
        }
        guard Date().timeIntervalSince(lastPlayedAt) >= 2 else { return }
        lastPlayedAt = Date()
        play()
    }
}
