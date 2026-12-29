import AppKit
import Darwin
import Foundation
import HerdallMacCore
import ServiceManagement

/// Manages the embedded `herdall` daemon child process (or attaches cleanly to an external
/// `dev.herdall.daemon` LaunchAgent without lock contention), synchronizes `~/.herdall/bin/herdall`
/// by SHA-256 digest for fast hook emissions, wraps `SMAppService.mainApp` Login Items, and
/// focuses agent Mac apps in one click.
@MainActor
final class DaemonManager {
    private let client: LocalHerdallClient
    private let backend: LiveDaemonBackend
    private let coordinator: DaemonLifecycleCoordinator

    init(client: LocalHerdallClient) {
        self.client = client
        let liveBackend = LiveDaemonBackend(client: client)
        self.backend = liveBackend
        self.coordinator = DaemonLifecycleCoordinator(backend: liveBackend)
    }

    var ownsDaemonProcess: Bool {
        coordinator.ownsDaemonProcess
    }

    var isBundledApp: Bool {
        Bundle.main.bundleURL.pathExtension == "app"
    }

    var isLoginItemEnabled: Bool {
        guard isBundledApp else { return false }
        return SMAppService.mainApp.status == .enabled
    }

    func setLoginItem(enabled: Bool) throws {
        guard isBundledApp else { return }
        if enabled {
            if SMAppService.mainApp.status != .enabled {
                try SMAppService.mainApp.register()
            }
        } else {
            if SMAppService.mainApp.status == .enabled {
                try SMAppService.mainApp.unregister()
            }
        }
    }

    func resolveHelperBinary() -> URL? {
        backend.resolveHelperBinary()
    }

    /// Runs the herdall command next to this app's daemon and returns what it printed.
    func runHelper(_ arguments: [String]) async throws -> Data {
        guard let binary = resolveHelperBinary() else { throw HelperError.notFound }
        let herdallHome = client.herdallRoot.path
        return try await withCheckedThrowingContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                let proc = Process()
                proc.executableURL = binary
                proc.arguments = arguments
                proc.environment = ProcessInfo.processInfo.environment.merging(["HERDALL_HOME": herdallHome]) { $1 }
                let output = Pipe()
                let problem = Pipe()
                proc.standardInput = FileHandle.nullDevice
                proc.standardOutput = output
                proc.standardError = problem
                do { try proc.run() } catch { return continuation.resume(throwing: HelperError.notFound) }
                // One after the other: both are far shorter than what a pipe holds.
                let printed = output.fileHandleForReading.readDataToEndOfFile()
                let complaint = problem.fileHandleForReading.readDataToEndOfFile()
                proc.waitUntilExit()
                if proc.terminationStatus == 0 {
                    continuation.resume(returning: printed)
                } else {
                    continuation.resume(throwing: HelperError.failed(String(decoding: complaint, as: UTF8.self)))
                }
            }
        }
    }

    func ensureDaemonRunning() async -> Bool {
        await coordinator.ensureDaemonRunning()
    }

    func restartDaemon() async -> Bool {
        await coordinator.restartDaemon()
    }

    func stopIfOwned() {
        coordinator.stopIfOwnedSynchronously(timeoutSec: 1.5)
    }

    func focusAgentApp(agent: AgentKind, extraBundleIds: [String] = []) {
        let workspace = NSWorkspace.shared
        let ids = extraBundleIds + agent.defaultBundleIds
        for bid in ids {
            if let appUrl = workspace.urlForApplication(withBundleIdentifier: bid) {
                let config = NSWorkspace.OpenConfiguration()
                config.activates = true
                workspace.openApplication(at: appUrl, configuration: config)
                return
            }
        }
        for name in agent.fallbackAppNames {
            for base in ["/Applications", "\(NSHomeDirectory())/Applications"] {
                let path = "\(base)/\(name).app"
                if FileManager.default.fileExists(atPath: path) {
                    let config = NSWorkspace.OpenConfiguration()
                    config.activates = true
                    workspace.openApplication(at: URL(fileURLWithPath: path), configuration: config)
                    return
                }
            }
        }
    }

    /// Deep Session Teleport (Phase 4A): routes directly to the exact tmux pane, iTerm2 tab,
    /// Terminal.app tab, Kitty window, WezTerm pane, or matching IDE workspace window using strictly
    /// validated argv-only invocations (never `/bin/sh -c`, zero string interpolation).
    func teleportToSession(
        agent: AgentKind,
        surface: AgentSurface,
        hints: LocalTeleportHints?,
        extraBundleIds: [String] = [],
        allowAppleEvents: Bool = false
    ) {
        if let hints {
            // 1. Tier 0 Zero-TCC: tmux pane selection (works inside any host terminal)
            if let pane = hints.tmuxPane, Self.isValidTmuxPane(pane) {
                var baseArgs: [String] = []
                if let sock = hints.tmuxSocket, Self.isValidLocalSocketPath(sock) {
                    baseArgs += ["-S", sock]
                }
                if let tmuxBin = Self.resolveBinary("tmux") {
                    Self.runFireAndForget(executable: tmuxBin, arguments: baseArgs + ["select-window", "-t", pane])
                    Self.runFireAndForget(executable: tmuxBin, arguments: baseArgs + ["select-pane", "-t", pane])
                }
            }

            // 2. Tier 1 Opt-In: iTerm2 exact session selection (only when user opted into Automation)
            if allowAppleEvents, let itermId = hints.itermSessionId, Self.isValidSafeIdentifier(itermId) {
                let script = """
                on run argv
                    set targetId to item 1 of argv
                    tell application "iTerm2"
                        activate
                        repeat with w in windows
                            repeat with t in tabs of w
                                repeat with s in sessions of t
                                    if (unique ID of s is targetId) or (targetId ends with (unique ID of s)) then
                                        select w
                                        select t
                                        select s
                                        return
                                    end if
                                end repeat
                            end repeat
                        end repeat
                    end tell
                end run
                """
                Self.runFireAndForget(
                    executable: URL(fileURLWithPath: "/usr/bin/osascript"),
                    arguments: ["-e", script, "--", itermId]
                )
                return
            } else if hints.itermSessionId != nil {
                if activateBundle(ids: ["com.googlecode.iterm2"]) {
                    return
                }
            }

            // 3. Tier 0 Zero-TCC: Kitty native CLI focus-window
            if let kittyId = hints.kittyWindowId, Self.isValidNumericId(kittyId),
               let kittyBin = Self.resolveBinary("kitty")
            {
                Self.runFireAndForget(
                    executable: kittyBin,
                    arguments: ["@", "focus-window", "--match", "id:\(kittyId)"]
                )
                activateBundle(ids: ["net.kovidgoyal.kitty"])
                return
            }

            // 4. Tier 0 Zero-TCC: WezTerm native CLI activate-pane
            if let wezPane = hints.weztermPane, Self.isValidNumericId(wezPane),
               let wezBin = Self.resolveBinary("wezterm")
            {
                Self.runFireAndForget(
                    executable: wezBin,
                    arguments: ["cli", "activate-pane", "--pane-id", wezPane]
                )
                activateBundle(ids: ["com.github.wez.wezterm"])
                return
            }

            // 5. Apple Terminal.app (Tier 1 opt-in tab scripting, Tier 0 zero-TCC bundle activation)
            if hints.termProgram == "Apple_Terminal" || hints.termSessionId != nil {
                if allowAppleEvents,
                   let projectHint = (hints.projectRoot ?? hints.cwd).map({ URL(fileURLWithPath: $0).lastPathComponent }),
                   Self.isValidSafeTitleHint(projectHint)
                {
                    let script = """
                    on run argv
                        set needle to item 1 of argv
                        tell application "Terminal"
                            activate
                            repeat with w in windows
                                repeat with t in tabs of w
                                    if (custom title of t contains needle) or (name of w contains needle) then
                                        set selected of t to true
                                        set index of w to 1
                                        return
                                    end if
                                end repeat
                            end repeat
                        end tell
                    end run
                    """
                    Self.runFireAndForget(
                        executable: URL(fileURLWithPath: "/usr/bin/osascript"),
                        arguments: ["-e", script, "--", projectHint]
                    )
                    return
                }
                activateBundle(ids: ["com.apple.Terminal"])
                return
            }

            // 6. Tier 0 Zero-TCC: Host terminal / IDE bundle from TERM_PROGRAM (including Zellij host terminal)
            if let termProg = hints.termProgram {
                if let termBundles = Self.bundleIdsForTermProgram(termProg) {
                    let lower = termProg.lowercased()
                    if let projectRoot = hints.projectRoot ?? hints.cwd,
                       (lower.contains("vscode") || lower.contains("cursor") || lower.contains("zed") || lower.contains("windsurf") || lower.contains("antigravity")),
                       openWorkspaceInApp(workspacePath: projectRoot, bundleIds: termBundles)
                    {
                        return
                    }
                    if activateBundle(ids: termBundles) {
                        return
                    }
                }
            } else if hints.zellijSession != nil {
                if activateBundle(ids: ["com.mitchellh.ghostty", "com.googlecode.iterm2", "com.github.wez.wezterm", "net.kovidgoyal.kitty", "com.apple.Terminal"]) {
                    return
                }
            }

            // 7. IDE workspace window targeting (VS Code / Cursor / Windsurf / Antigravity IDE)
            if surface == .ide, let root = hints.projectRoot ?? hints.cwd {
                let ids = extraBundleIds + agent.defaultBundleIds
                if openWorkspaceInApp(workspacePath: root, bundleIds: ids) {
                    return
                }
            }
        }

        focusAgentApp(agent: agent, extraBundleIds: extraBundleIds)
    }

    /// Phase 6 Baton Pass 2.0 Stage 1 (Mac Local): Opens the target agent in `projectRoot` with
    /// the fenced handoff brief ready in clipboard and saved safely (`0600`) under `~/.herdall/inbox/`.
    func openInTargetAgent(
        agent: AgentKind,
        projectRoot: String?,
        briefMarkdown: String,
        extraBundleIds: [String] = [],
        allowAppleEvents: Bool = false
    ) {
        let pb = NSPasteboard.general
        pb.clearContents()
        pb.setString(briefMarkdown, forType: .string)

        // Persist a 0600 brief copy under ~/.herdall/inbox/handoff for CLI workflows (no TOCTOU window)
        let inboxDir = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".herdall/inbox/handoff", isDirectory: true)
        try? FileManager.default.createDirectory(
            at: inboxDir,
            withIntermediateDirectories: true,
            attributes: [.posixPermissions: 0o700]
        )
        let briefUrl = inboxDir.appendingPathComponent("handoff-latest.md")
        if let data = briefMarkdown.data(using: .utf8) {
            FileManager.default.createFile(
                atPath: briefUrl.path,
                contents: data,
                attributes: [.posixPermissions: 0o600]
            )
        }

        let ids = extraBundleIds + agent.defaultBundleIds
        if let root = projectRoot, !root.isEmpty, openWorkspaceInApp(workspacePath: root, bundleIds: ids) {
            return
        }
        if !ids.isEmpty && activateBundle(ids: ids) {
            return
        }

        // Tier 0 Zero-TCC CLI target fallback: open Terminal.app directly at `projectRoot` via NSWorkspace
        if let root = projectRoot, FileManager.default.fileExists(atPath: root) {
            if !allowAppleEvents, openWorkspaceInApp(workspacePath: root, bundleIds: ["com.apple.Terminal"]) {
                return
            }
            if allowAppleEvents {
                let script = """
                on run argv
                    set targetDir to item 1 of argv
                    tell application "Terminal"
                        activate
                        do script "cd " & quoted form of targetDir
                    end tell
                end run
                """
                Self.runFireAndForget(
                    executable: URL(fileURLWithPath: "/usr/bin/osascript"),
                    arguments: ["-e", script, "--", root]
                )
                return
            }
        }
        focusAgentApp(agent: agent, extraBundleIds: extraBundleIds)
    }

    /// The agents whose command is on this Mac and can start in a terminal with the brief.
    func agentsToStartInTerminal() -> Set<AgentKind> {
        Set(AgentKind.allCases.filter { HandoffStart.program(for: $0).flatMap(Self.resolveBinary) != nil })
    }

    /// Opens a terminal window in `folder` where `agent` starts in plan mode with the brief. A script
    /// file does it, because opening a file needs no Automation permission.
    func startInTerminal(agent: AgentKind, folder: String, briefMarkdown: String) async throws {
        guard let program = HandoffStart.program(for: agent).flatMap(Self.resolveBinary) else {
            throw TerminalStartError.agentMissing
        }
        let files = FileManager.default
        guard files.fileExists(atPath: folder) else { throw TerminalStartError.folderMissing }
        // The daemon removes what is left here after a day.
        let inbox = files.homeDirectoryForCurrentUser.appendingPathComponent(".herdall/inbox/handoff", isDirectory: true)
        try files.createDirectory(at: inbox, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let name = "start-\(UUID().uuidString)"
        let brief = inbox.appendingPathComponent(name + ".md")
        let script = inbox.appendingPathComponent(name + ".command")
        guard let text = HandoffStart.script(agent: agent, programPath: program.path, folder: folder, briefPath: brief.path),
              files.createFile(atPath: brief.path, contents: Data(briefMarkdown.utf8), attributes: [.posixPermissions: 0o600]),
              files.createFile(atPath: script.path, contents: Data(text.utf8), attributes: [.posixPermissions: 0o700])
        else { throw TerminalStartError.terminalFailed }

        let workspace = NSWorkspace.shared
        let handler = workspace.urlForApplication(toOpen: script).flatMap { Bundle(url: $0)?.bundleIdentifier }
        let terminal = HandoffStart.terminalBundleId(defaultHandler: handler)
        let config = NSWorkspace.OpenConfiguration()
        config.activates = true
        do {
            guard let app = workspace.urlForApplication(withBundleIdentifier: terminal) else { throw TerminalStartError.terminalFailed }
            _ = try await workspace.open([script], withApplicationAt: app, configuration: config)
        } catch {
            try? files.removeItem(at: script)
            try? files.removeItem(at: brief)
            throw TerminalStartError.terminalFailed
        }
    }

    enum TerminalStartError: LocalizedError {
        case agentMissing, folderMissing, terminalFailed

        var errorDescription: String? {
            switch self {
            case .agentMissing: return "The agent's command was not found on this Mac."
            case .folderMissing: return "The folder of this session is no longer there."
            case .terminalFailed: return "The terminal could not be opened. You can still copy the brief."
            }
        }
    }

    @discardableResult
    private func activateBundle(ids: [String]) -> Bool {
        let workspace = NSWorkspace.shared
        for bid in ids {
            if let appUrl = workspace.urlForApplication(withBundleIdentifier: bid) {
                let config = NSWorkspace.OpenConfiguration()
                config.activates = true
                workspace.openApplication(at: appUrl, configuration: config)
                return true
            }
        }
        return false
    }

    @discardableResult
    private func openWorkspaceInApp(workspacePath: String, bundleIds: [String]) -> Bool {
        guard FileManager.default.fileExists(atPath: workspacePath) else { return false }
        let workspace = NSWorkspace.shared
        let folderUrl = URL(fileURLWithPath: workspacePath)
        for bid in bundleIds {
            if let appUrl = workspace.urlForApplication(withBundleIdentifier: bid) {
                let config = NSWorkspace.OpenConfiguration()
                config.activates = true
                workspace.open([folderUrl], withApplicationAt: appUrl, configuration: config)
                return true
            }
        }
        return false
    }

    private static func isValidTmuxPane(_ s: String) -> Bool {
        guard s.hasPrefix("%"), s.count >= 2, s.count <= 9 else { return false }
        return s.dropFirst().allSatisfy(\.isNumber)
    }

    private static func isValidNumericId(_ s: String) -> Bool {
        guard !s.isEmpty, s.count <= 8 else { return false }
        return s.allSatisfy(\.isNumber)
    }

    private static func isValidSafeIdentifier(_ s: String) -> Bool {
        guard !s.isEmpty, s.count <= 128 else { return false }
        return s.unicodeScalars.allSatisfy { scalar in
            CharacterSet.alphanumerics.contains(scalar)
                || scalar == "." || scalar == "_" || scalar == "-" || scalar == ":"
        }
    }

    private static func isValidSafeTitleHint(_ s: String) -> Bool {
        guard !s.isEmpty, s.count <= 128 else { return false }
        return s.unicodeScalars.allSatisfy { scalar in
            CharacterSet.alphanumerics.contains(scalar)
                || scalar == "." || scalar == "_" || scalar == "-" || scalar == ":" || scalar == " "
        }
    }

    private static func isValidLocalSocketPath(_ s: String) -> Bool {
        guard s.hasPrefix("/"), s.count <= 256, !s.contains(".."), !s.contains("\n"), !s.contains("\0") else {
            return false
        }
        return FileManager.default.fileExists(atPath: s)
    }

    private static func resolveBinary(_ name: String) -> URL? {
        let home = NSHomeDirectory()
        var searchPaths = [
            "/opt/homebrew/bin/\(name)",
            "/usr/local/bin/\(name)",
            "/usr/bin/\(name)",
            "\(home)/.local/bin/\(name)",
            "\(home)/.npm-global/bin/\(name)",
            "\(home)/.bun/bin/\(name)",
            "\(home)/.volta/bin/\(name)",
            "\(home)/.cargo/bin/\(name)",
            "/Applications/kitty.app/Contents/MacOS/\(name)",
            "/Applications/WezTerm.app/Contents/MacOS/\(name)",
        ]
        if let pathEnv = ProcessInfo.processInfo.environment["PATH"] {
            for dir in pathEnv.split(separator: ":").map(String.init) where !dir.isEmpty {
                searchPaths.append("\(dir)/\(name)")
            }
        }
        for path in searchPaths {
            if FileManager.default.isExecutableFile(atPath: path) {
                return URL(fileURLWithPath: path)
            }
        }
        return nil
    }

    private static func bundleIdsForTermProgram(_ termProgram: String) -> [String]? {
        switch termProgram.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
        case "iterm.app", "iterm2": return ["com.googlecode.iterm2"]
        case "apple_terminal": return ["com.apple.Terminal"]
        case "ghostty": return ["com.mitchellh.ghostty"]
        case "warpterminal", "warp": return ["dev.warp.Warp-Stable", "dev.warp.Warp"]
        case "wezterm": return ["com.github.wez.wezterm"]
        case "kitty": return ["net.kovidgoyal.kitty"]
        case "alacritty": return ["org.alacritty"]
        case "hyper": return ["co.zeit.hyper"]
        case "tabby": return ["org.tabby"]
        case "rio": return ["com.raphaelamorim.rio"]
        case "vscode": return ["com.microsoft.VSCode", "com.todesktop.230313mzl4w4u92"]
        case "vscode-insiders": return ["com.microsoft.VSCodeInsiders"]
        case "vscodium": return ["com.visualstudio.code.oss"]
        case "cursor": return ["com.todesktop.230313mzl4w4u92"]
        case "windsurf": return ["com.exafunction.windsurf"]
        case "antigravity": return ["com.google.antigravity"]
        case "zed": return ["dev.zed.Zed"]
        default: return nil
        }
    }

    private static func runFireAndForget(executable: URL, arguments: [String]) {
        DispatchQueue.global(qos: .userInitiated).async {
            let proc = Process()
            proc.executableURL = executable
            proc.arguments = arguments
            proc.standardOutput = FileHandle.nullDevice
            proc.standardError = FileHandle.nullDevice
            try? proc.run()
            proc.waitUntilExit()
        }
    }
}

private final class LiveDaemonBackend: DaemonLifecycleBackend {
    private static let launchAgentLabel = "dev.herdall.daemon"

    private let client: LocalHerdallClient
    private let processLock = NSLock()
    private var childProcess: Process?

    init(client: LocalHerdallClient) {
        self.client = client
    }

    func checkHealth() async -> Bool {
        await client.checkHealth()
    }

    func isLaunchAgentLoaded() async -> Bool {
        let plist = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/LaunchAgents/\(Self.launchAgentLabel).plist")
        guard FileManager.default.fileExists(atPath: plist.path) else {
            return false
        }
        let target = "gui/\(getuid())/\(Self.launchAgentLabel)"
        return await runCommand(
            executable: URL(fileURLWithPath: "/bin/launchctl"),
            arguments: ["print", target]
        )
    }

    func isDaemonLockHeld() -> Bool {
        DaemonFilesystemHelpers.isDaemonLockHeld(
            at: client.herdallRoot.appendingPathComponent("daemon.lock")
        )
    }

    func hasRunningOwnedChild() -> Bool {
        processLock.lock()
        defer { processLock.unlock() }
        return childProcess?.isRunning == true
    }

    func resolveHelperBinary() -> URL? {
        let fm = FileManager.default
        let bundled = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/herdall")
        if fm.isExecutableFile(atPath: bundled.path) {
            return bundled
        }
        let installed = client.herdallRoot.appendingPathComponent("bin/herdall")
        if fm.isExecutableFile(atPath: installed.path) {
            return installed
        }
        // Dev fallback when launching via `swift run` from repo
        let cwd = URL(fileURLWithPath: fm.currentDirectoryPath)
        for candidate in [
            cwd.appendingPathComponent("target/release/herdall"),
            cwd.deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("target/release/herdall"),
        ] {
            if fm.isExecutableFile(atPath: candidate.path) {
                return candidate
            }
        }
        return nil
    }

    func syncStableBinaryIfNeeded(from helper: URL) -> Bool {
        DaemonFilesystemHelpers.syncStableBinaryIfNeeded(from: helper, herdallRoot: client.herdallRoot)
    }

    func spawnOwnedChild(binary: URL, onExit: @escaping @Sendable () -> Void) -> Bool {
        let proc = Process()
        proc.executableURL = binary
        proc.arguments = ["daemon", "--port", "7337"]
        var env = ProcessInfo.processInfo.environment
        env["HERDALL_HOME"] = client.herdallRoot.path
        env["RUST_LOG"] = env["RUST_LOG"] ?? "info"
        proc.environment = env
        proc.standardOutput = FileHandle.nullDevice
        proc.standardError = FileHandle.nullDevice
        proc.terminationHandler = { [weak self] exited in
            self?.clearChildIfMatching(exited)
            onExit()
        }
        // Store childProcess before proc.run() so even an instant exit triggers clearChildIfMatching cleanly.
        processLock.lock()
        childProcess = proc
        processLock.unlock()
        do {
            try proc.run()
            return true
        } catch {
            clearChildIfMatching(proc)
            return false
        }
    }

    func terminateOwnedChildAndWait(timeoutSec: Double) async {
        guard let proc = takeOwnedChild() else { return }
        if proc.isRunning {
            proc.terminate()
            let deadline = Date().addingTimeInterval(max(0.2, timeoutSec))
            while proc.isRunning && Date() < deadline {
                try? await Task.sleep(nanoseconds: 50_000_000)
            }
            if proc.isRunning {
                kill(proc.processIdentifier, SIGKILL)
                try? await Task.sleep(nanoseconds: 100_000_000)
            }
        }
    }

    func terminateOwnedChildSynchronously(timeoutSec: Double) {
        guard let proc = takeOwnedChild() else { return }
        if proc.isRunning {
            proc.terminate()
            let deadline = Date().addingTimeInterval(max(0.1, timeoutSec))
            while proc.isRunning && Date() < deadline {
                Thread.sleep(forTimeInterval: 0.025)
            }
            if proc.isRunning {
                kill(proc.processIdentifier, SIGKILL)
            }
        }
    }

    func restartLaunchAgent(helper: URL) async -> Bool {
        await runCommand(executable: helper, arguments: ["service", "restart"])
    }

    func sleep(milliseconds: UInt64) async {
        try? await Task.sleep(nanoseconds: milliseconds * 1_000_000)
    }

    private func takeOwnedChild() -> Process? {
        processLock.lock()
        defer { processLock.unlock() }
        let proc = childProcess
        childProcess = nil
        return proc
    }

    private func clearChildIfMatching(_ proc: Process) {
        processLock.lock()
        if childProcess === proc {
            childProcess = nil
        }
        processLock.unlock()
    }

    private func runCommand(executable: URL, arguments: [String]) async -> Bool {
        let herdallHome = client.herdallRoot.path
        return await withCheckedContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                let proc = Process()
                proc.executableURL = executable
                proc.arguments = arguments
                var env = ProcessInfo.processInfo.environment
                env["HERDALL_HOME"] = herdallHome
                proc.environment = env
                proc.standardOutput = FileHandle.nullDevice
                proc.standardError = FileHandle.nullDevice
                do {
                    try proc.run()
                    proc.waitUntilExit()
                    continuation.resume(returning: proc.terminationStatus == 0)
                } catch {
                    continuation.resume(returning: false)
                }
            }
        }
    }
}
