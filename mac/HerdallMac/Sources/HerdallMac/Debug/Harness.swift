#if DEBUG
import AppKit
import HerdallMacCore
import SwiftUI

/// Draws the real views with sample data. Debug builds only, and never connected to a daemon: its
/// client points at an empty folder, so it has no token and every call fails before the network.
///
///     HerdallMac --harness <folder> [name filter]    PNG of every state, light and dark
///     HerdallMac --harness-live                      the real app with sample data
@MainActor
enum Harness {
    nonisolated static var isRequested: Bool { CommandLine.arguments.contains("--harness") }
    nonisolated static var isLive: Bool { CommandLine.arguments.contains("--harness-live") }

    static func liveModel() -> MacAppModel {
        let model = makeModel()
        model.windowSelection = ProcessInfo.processInfo.environment["HARNESS_SELECT"] ?? "docs"
        if let name = ProcessInfo.processInfo.environment["HARNESS_LOOK"] {
            DispatchQueue.main.async { NSApp.appearance = NSAppearance(named: name == "dark" ? .darkAqua : .aqua) }
        }
        let show = ProcessInfo.processInfo.environment["HARNESS_SHOW"] ?? "main"
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
            for item in show.split(separator: ",") {
                switch item {
                case "hud": model.openFloatingHud()
                case "panel": showPanel(model)
                case "glass": showOnPicture(FloatingHudView(onClose: {}).environment(model))
                default:
                    let parts = item.split(separator: ":")
                    if parts.count == 2, let tab = SettingsTab(rawValue: String(parts[1])) { model.settingsTab = tab }
                    if let window = AppWindow(rawValue: String(parts[0])) { model.openWindowById?(window) }
                }
            }
        }
        return model
    }

    /// Glass only shows what is behind it in the same window or on the screen.
    private static func showOnPicture(_ view: some View) {
        let stripes = LinearGradient(colors: [.white, .orange, .blue, .black, .white, .green, .black], startPoint: .topLeading, endPoint: .bottomTrailing)
        let window = NSWindow(contentViewController: NSHostingController(rootView: view.padding(40).background(stripes)))
        window.orderFrontRegardless()
    }

    /// The panel in a window like the system's: checks that it notices opening and closing.
    private static func showPanel(_ model: MacAppModel) {
        let panel = NSPanel(
            contentRect: NSRect(x: 300, y: 300, width: 360, height: 500), styleMask: [.titled, .fullSizeContentView, .nonactivatingPanel],
            backing: .buffered, defer: false
        )
        panel.titlebarAppearsTransparent = true
        panel.contentViewController = NSHostingController(rootView: PanelView().environment(model))
        func step(_ name: String, after seconds: Double, _ work: @escaping () -> Void) {
            DispatchQueue.main.asyncAfter(deadline: .now() + seconds) {
                work()
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
                    print(name, "open row:", model.openRowKey ?? "none", "visible:", model.isPanelVisible, "height:", panel.frame.height, to: &errors)
                }
            }
        }
        step("shown", after: 0) { panel.orderFrontRegardless() }
        step("second row", after: 0.5) { model.toggleRow(model.missionState.sessions["docs"]!.inboxRow(seenOutcomes: [:], nowMs: MacAppModel.nowMs)) }
        step("hidden", after: 1) { panel.orderOut(nil) }
        step("shown again", after: 1.5) { panel.orderFrontRegardless() }
    }

    private struct StandardError: TextOutputStream {
        mutating func write(_ string: String) { FileHandle.standardError.write(Data(string.utf8)) }
    }

    private static var errors = StandardError()

    static func makeModel(_ state: MissionControlState = SampleData.state(SampleData.allSessions)) -> MacAppModel {
        let empty = FileManager.default.temporaryDirectory.appendingPathComponent("herdall-harness-empty")
        let defaults = UserDefaults(suiteName: "dev.herdall.mac.harness")!
        defaults.removePersistentDomain(forName: "dev.herdall.mac.harness")
        let model = MacAppModel(client: LocalHerdallClient(herdallRoot: empty), defaults: defaults)
        model.isStarted = true
        model.connectionState = .connected
        model.missionState = state
        model.access.gate = GateConfig(
            enabled: true, allowLocalMac: true, allowRemoteLan: true, allowRemoteRelay: true, timeoutSec: 60,
            approvedDeviceIds: ["p1"], enabledAgents: [.claude, .codex, .opencode]
        )
        model.access.steering = SteeringConfig(enabled: true, allowLocalMac: true)
        model.access.handoff = HandoffConfig(allowedRepoRoots: ["/Users/demo/code/api-gateway", "/Users/demo/code/docs"])
        model.setupStatus = SampleData.setup()
        model.pairedDevices = [SampleData.phones[0]]
        model.relayStatus = SampleData.relay
        model.handoffResponses = ["import": SampleData.handoff]
        return model
    }

    private struct Scenario {
        let name: String
        var size: CGSize?
        let view: AnyView
    }

    // MARK: Scenes

    private static func panel(_ name: String, _ sessions: [SampleData.JSON], open: String?, _ change: (MacAppModel) -> Void = { _ in }) -> Scenario {
        let model = makeModel(SampleData.state(sessions))
        // Already open, so showing it does not pick another row.
        model.isPanelVisible = true
        model.openRowKey = open
        change(model)
        return Scenario(name: "panel-\(name)", view: AnyView(
            PanelView().environment(model).background(Color(nsColor: .windowBackgroundColor))
        ))
    }

    private static func window(_ name: String, _ selection: String, _ sessions: [SampleData.JSON] = SampleData.allSessions, small: Bool = false, _ change: (MacAppModel) -> Void = { _ in }) -> Scenario {
        let model = makeModel(SampleData.state(sessions))
        model.windowSelection = selection
        change(model)
        return Scenario(name: "window-\(name)", size: small ? CGSize(width: 760, height: 460) : CGSize(width: 1000, height: 660), view: AnyView(MainWindow().environment(model)))
    }

    private static func settings(_ tab: SettingsTab, _ name: String? = nil, height: CGFloat = 560, _ change: (MacAppModel) -> Void = { _ in }) -> Scenario {
        let model = makeModel()
        change(model)
        let view: AnyView
        switch tab {
        case .phones: view = AnyView(PhonesSettings())
        case .agents: view = AnyView(AgentsSettings())
        case .alerts: view = AnyView(AlertsSettings())
        case .general: view = AnyView(GeneralSettings())
        case .advanced: view = AnyView(AdvancedSettings())
        }
        return Scenario(
            name: "settings-\(name ?? tab.rawValue)", size: CGSize(width: 560, height: height),
            view: AnyView(view.environment(model))
        )
    }

    private static func openReply(_ name: String, route: String, isOn: Bool, _ change: @escaping (MacAppModel) -> Void = { _ in }) -> Scenario {
        panel("open-reply-\(name)", [SampleData.open(route), SampleData.sync()], open: "docs") { model in
            model.openedKeys = ["docs"]
            model.access.handoff = HandoffConfig(openReplyEnabled: isOn)
            change(model)
        }
    }

    /// Claude's 5-hour limit is used up and resets in about two hours.
    private static func waitsForLimit(_ model: MacAppModel) {
        let sessions = [SampleData.failedClaude, SampleData.sync()].filter {
            model.missionState.sessions[$0["session_key"] as! String] != nil
        }
        model.missionState = SampleData.state(sessions, claudeLeft: 0)
        model.handoffResponses = ["import": SampleData.handoffFromClaude]
    }

    private static func scenarios() -> [Scenario] {
        let all = SampleData.allSessions
        let failedKey = "import"
        return [
            panel("approval", all, open: "login"),
            panel("deny", [SampleData.login(), SampleData.sync()], open: "login") { model in
                model.draft(for: model.missionState.sessions["login"]!).isDenying = true
            },
            panel("risky", [SampleData.push(), SampleData.sync()], open: "login"),
            panel("risky-confirm", [SampleData.push()], open: "login") { model in
                model.draft(for: model.missionState.sessions["login"]!).isConfirmingRisk = true
            },
            panel("question", all, open: "csv"),
            panel("questions", [SampleData.question([
                ["header": "A", "question": "Which columns?", "multi_select": true, "options": [["label": "Date"], ["label": "Amount"], ["label": "Customer"]]],
                ["header": "B", "question": "One file or one per month?", "options": [["label": "One file"], ["label": "One per month", "description": "Easier to archive, but more to download at once"]]],
            ])], open: "csv"),
            panel("only-in-agent", [SampleData.landing], open: "landing"),
            panel("timed-out", [SampleData.login(gate: ["expires_at_ms": SampleData.now - 5000])], open: "login"),
            panel("sending", [SampleData.login()], open: "login") { $0.progress["login"] = .sending },
            panel("continued", [SampleData.sync()], open: "sync") { $0.progress["sync"] = .note("Codex continued.") },
            panel("problem", [SampleData.login()], open: "login") { $0.progress["login"] = .problem("This request cannot get more time.", at: $0.missionState.sessions["login"]!.moment) },
            panel("failed", [SampleData.failed, SampleData.sync()], open: failedKey),
            panel("done", [SampleData.docs, SampleData.sync()], open: "docs") { $0.openedKeys = ["docs"] },
            panel("working", [SampleData.sync(), SampleData.evals], open: "sync"),
            panel("subagents", [SampleData.evals], open: "evals"),
            panel("notices", [SampleData.noisySync, SampleData.evals], open: "sync"),
            panel("notes-off", [SampleData.sync()], open: "sync") { $0.access.steering = SteeringConfig() },
            openReply("ready", route: "open", isOn: true),
            openReply("off", route: "setup", isOn: false),
            openReply("setting-up", route: "setup", isOn: false) { $0.isSettingUpOpenReplies = true },
            openReply("not-loaded", route: "setup", isOn: true),
            openReply("stopped", route: "stopped", isOn: true),
            openReply("window-only", route: "terminal", isOn: true),
            openReply("problem", route: "open", isOn: true) { model in
                let error = LocalClientError.httpError(504, "", code: "reply_unconfirmed")
                model.progress["docs"] = .problem(plainSentence(for: error), at: model.missionState.sessions["docs"]!.moment)
            },
            window("small-open-reply-off", "docs", [SampleData.open("setup")], small: true),
            panel("quiet", [SampleData.docs, SampleData.sync(), SampleData.evals], open: nil) { model in
                model.openedKeys = ["docs"]
                model.settleOpened()
                model.missionState = SampleData.state([SampleData.docs, SampleData.sync(), SampleData.evals], claudeLeft: 71)
            },
            panel("offer", [SampleData.login(minutesAgo: 0, gate: nil)], open: "login") { $0.access.gate = GateConfig() },
            panel("offer-codex", [SampleData.login(minutesAgo: 0, gate: nil).merging(["agent": "codex"]) { _, new in new }], open: "login") { $0.access.gate = GateConfig() },
            panel("first-run", [], open: nil) { model in
                model.missionState = SampleData.state([], limits: false)
                model.setupStatus = SampleData.setup(fresh: true)
                model.pairedDevices = []
            },
            panel("offline", [], open: nil) { model in
                model.missionState = MissionControlState()
                model.connectionState = .didNotStart
            },
            panel("starting", [], open: nil) { model in
                model.missionState = MissionControlState()
                model.connectionState = .starting
            },
            panel("reconnecting", [SampleData.sync()], open: nil) { $0.connectionState = .reconnecting },
            panel("limits", all, open: nil) { $0.panelPage = .limits },
            panel("history", [SampleData.sync()], open: nil) { model in
                model.history = HistoryState(sessions: SampleData.state(all).orderedSessions.filter { $0.status != .waitingInput })
                model.panelPage = .history
            },
            Scenario(name: "history-sheet", view: {
                let model = makeModel()
                model.missionState = SampleData.state([])
                model.history = HistoryState(sessions: SampleData.state(all).orderedSessions.filter { $0.status != .waitingInput })
                return AnyView(SheetFrame(title: "History", width: 480) { HistoryView(onPick: { _ in }) }.environment(model))
            }()),
            panel("handoff", all, open: nil) { model in
                model.panelPage = .handoff
                model.handoff = HandoffState(sessionKey: failedKey, target: .codex, response: SampleData.handoff)
            },
            panel("handoff-start", all, open: nil) { model in
                model.agentsToStart = [.claude]
                model.panelPage = .handoff
                model.handoff = HandoffState(sessionKey: failedKey, target: .claude, response: SampleData.handoff)
            },
            panel("limit-wait", [SampleData.failedClaude, SampleData.sync()], open: failedKey, waitsForLimit),
            panel("limit-far", [SampleData.failedClaude, SampleData.sync()], open: failedKey) { model in
                waitsForLimit(model)
                model.missionState.quotas = [AgentQuota(agent: .claude, windows: [
                    QuotaWindow(label: "7d", remainingPct: 0, resetsAtMs: SampleData.now + 3 * 1440 * SampleData.minute),
                ], updatedAtMs: SampleData.now)]
            },
            panel("handoff-limit-wait", [SampleData.failedClaude], open: nil) { model in
                waitsForLimit(model)
                model.panelPage = .handoff
                model.handoff = HandoffState(sessionKey: failedKey, target: .codex, response: SampleData.handoffFromClaude)
            },
            panel("handoff-new-session", [SampleData.looping], open: nil) { model in
                model.missionState = SampleData.state([SampleData.looping], claudeLeft: 61)
                model.agentsToStart = [.claude]
                model.handoffResponses = ["import": SampleData.handoffToNewSession]
                model.panelPage = .handoff
                model.handoff = HandoffState(
                    sessionKey: failedKey, target: .claude, response: SampleData.handoffToNewSession,
                    note: "Opened in the terminal. Claude starts there and waits for your OK."
                )
            },
            panel("cloud-asks", [SampleData.inCloud(SampleData.login()), SampleData.sync()], open: "login"),
            panel("cloud-question", [SampleData.inCloud(SampleData.question(), url: nil)], open: "csv"),
            panel("cloud-working", [SampleData.inCloud(SampleData.sync())], open: "sync") { $0.access.steering = SteeringConfig() },
            panel("cloud-failed", [SampleData.inCloud(SampleData.failed)], open: failedKey),
            panel("cloud-done", [SampleData.inCloud(SampleData.docs)], open: "docs") { $0.openedKeys = ["docs"] },
            window("cloud-asks", "login", [SampleData.inCloud(SampleData.login()), SampleData.sync()]),
            window("cloud-done", "docs", [SampleData.inCloud(SampleData.docs), SampleData.sync()]),
            window("small-cloud-failed", failedKey, [SampleData.inCloud(SampleData.failed)], small: true),
            window("limit-wait", failedKey, [SampleData.failedClaude, SampleData.sync()], waitsForLimit),
            window("small-limit-wait", failedKey, [SampleData.failedClaude], small: true, waitsForLimit),
            window("done", "docs"),
            window("working", "sync"),
            window("notices", "sync", [SampleData.noisySync, SampleData.evals]),
            window("approval", "login"),
            window("timed-out", "login", [SampleData.login(gate: ["expires_at_ms": SampleData.now - 5000]), SampleData.sync()]),
            window("runs-out", "login", [SampleData.login(gate: ["expires_at_ms": SampleData.now + 1000]), SampleData.sync()]),
            window("only-in-agent", "landing"),
            window("small-offer", "login", [SampleData.login(minutesAgo: 0, gate: nil).merging(["agent": "codex"]) { _, new in new }], small: true) { $0.access.gate = GateConfig() },
            window("small-problem", "login", [SampleData.login()], small: true) {
                $0.progress["login"] = .problem("This request is no longer open. It was already answered or ran out of time.", at: $0.missionState.sessions["login"]!.moment)
            },
            window("small-risky", "login", [SampleData.push()], small: true) { model in
                model.draft(for: model.missionState.sessions["login"]!).isConfirmingRisk = true
            },
            window("small-deny", "login", [SampleData.login()], small: true) { model in
                model.draft(for: model.missionState.sessions["login"]!).isDenying = true
            },
            window("question", "csv"),
            window("failed", failedKey),
            window("project", "evals"),
            settings(.phones),
            settings(.phones, "phones-custom") { model in
                model.pairedDevices = SampleData.phones
                model.access.gate = GateConfig()
                model.access.steering = SteeringConfig(enabled: true, allowRemoteLan: true, approvedDeviceIds: ["p1"])
                model.access.handoff = HandoffConfig()
            },
            settings(.phones, "phones-none") { $0.pairedDevices = [] },
            settings(.agents, height: 860) { $0.cloud = SampleData.cloudOff },
            settings(.agents, "cloud-on", height: 1100) { $0.cloud = SampleData.cloud("both") },
            settings(.agents, "cloud-old", height: 900) { model in
                model.cloudMessage = plainSentence(for: HelperError.failed("error: unrecognized subcommand 'cloud'"))
            },
            Scenario(name: "cloud-environment", view: AnyView(CloudEnvironmentSheet(cloud: SampleData.cloud("both")).environment(makeModel()))),
            Scenario(name: "cloud-environment-cursor", view: AnyView(CloudEnvironmentSheet(cloud: SampleData.cloud("both"), host: .cursor).environment(makeModel()))),
            Scenario(name: "cloud-environment-devin", view: AnyView(CloudEnvironmentSheet(cloud: SampleData.cloud("both"), host: .devin).environment(makeModel()))),
            Scenario(name: "cloud-environment-own", view: AnyView(CloudEnvironmentSheet(cloud: SampleData.cloud("both"), host: .own).environment(makeModel()))),
            Scenario(name: "cloud-phone", view: AnyView(CloudPhoneSheet(cloud: SampleData.cloud("both")).environment(makeModel()))),
            settings(.alerts),
            settings(.general, height: 860),
            settings(.advanced, height: 2100),
            settings(.advanced, "open-reply", height: 2300) { model in
                model.access.handoff = HandoffConfig(openReplyEnabled: true, approvedDeviceIds: ["p1"])
                model.openReplyStatus = SampleData.openReply
            },
            Scenario(name: "activity-log", size: CGSize(width: 600, height: 460), view: {
                let model = makeModel()
                model.store.applyRawJson(SampleData.activityLog)
                return AnyView(ActivityLogView(sessionKey: "sync").environment(model))
            }()),
            Scenario(name: "pairing", size: CGSize(width: 380, height: 420), view: {
                let model = makeModel()
                model.activePairing = SampleData.pairing
                return AnyView(PairingView().padding(20).environment(model))
            }()),
            Scenario(name: "setup", size: CGSize(width: 480, height: 560), view: AnyView(SetupView().environment(makeModel()))),
            Scenario(name: "hud", view: AnyView(FloatingHudView(onClose: {}).padding(20).environment(makeModel()))),
        ]
    }

    // MARK: Drawing

    static func run() {
        let arguments = CommandLine.arguments
        let index = arguments.firstIndex(of: "--harness")!
        let folder = URL(fileURLWithPath: arguments.dropFirst(index + 1).first ?? "harness")
        let filter = arguments.dropFirst(index + 2).first
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let app = NSApplication.shared
        app.setActivationPolicy(.prohibited)
        UserDefaults.standard.set("state", forKey: "herdall.mac.windowGrouping.v1")
        for appearance in [NSAppearance.Name.aqua, .darkAqua] {
            app.appearance = NSAppearance(named: appearance)
            for scenario in scenarios() where filter.map(scenario.name.contains) ?? true {
                UserDefaults.standard.set(scenario.name == "window-project" ? "project" : "state", forKey: "herdall.mac.windowGrouping.v1")
                let suffix = appearance == .aqua ? "light" : "dark"
                draw(scenario, to: folder.appendingPathComponent("\(scenario.name)-\(suffix).png"))
            }
        }
    }

    /// Draws its controls as the window in front, without taking the focus from anyone.
    private final class FrontWindow: NSWindow {
        override var isKeyWindow: Bool { true }
        override var isMainWindow: Bool { true }
        override var canBecomeKey: Bool { true }
        // What AppKit asks before it draws a control in colour.
        @objc(_hasActiveAppearance) func hasActiveAppearance() -> Bool { true }
        @objc(_hasActiveControls) func hasActiveControls() -> Bool { true }
        @objc(_hasKeyAppearance) func hasKeyAppearance() -> Bool { true }
        @objc(_hasMainAppearance) func hasMainAppearance() -> Bool { true }
    }

    private static func active(_ view: AnyView) -> AnyView {
        if #available(macOS 15.0, *) { return AnyView(view.environment(\.appearsActive, true).environment(\.controlActiveState, .key)) }
        return AnyView(view.environment(\.controlActiveState, .key))
    }

    private static func draw(_ scenario: Scenario, to url: URL) {
        let host = NSHostingController(rootView: active(scenario.view))
        host.sceneBridgingOptions = .all
        let window = FrontWindow(contentViewController: host)
        window.styleMask = scenario.name.hasPrefix("window") ? [.titled, .closable, .resizable, .miniaturizable, .fullSizeContentView] : [.borderless]
        window.isReleasedWhenClosed = false
        if let size = scenario.size { window.setContentSize(size) }
        // Real, but outside every screen.
        window.setFrameOrigin(NSPoint(x: -20_000, y: -20_000))
        window.orderFrontRegardless()
        RunLoop.main.run(until: Date().addingTimeInterval(0.9))
        if scenario.size == nil { window.setContentSize(host.view.fittingSize) }
        RunLoop.main.run(until: Date().addingTimeInterval(0.3))
        guard let frame = window.contentView?.superview ?? window.contentView,
              let bitmap = frame.bitmapImageRepForCachingDisplay(in: frame.bounds)
        else { return }
        frame.cacheDisplay(in: frame.bounds, to: bitmap)
        try? bitmap.representation(using: .png, properties: [:])?.write(to: url)
        print(url.lastPathComponent, "keyboard:", window.firstResponder.map { String(describing: type(of: $0)) } ?? "none")
        window.close()
    }
}
#endif
