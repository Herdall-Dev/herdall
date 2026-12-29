#if DEBUG
import Foundation
import HerdallShared
import UIKit
import UserNotifications

// Launch arguments for screenshots and manual checks. Debug builds only.
//
//   --demo                     the sample story
//   --open <screen>            limits, history, history-session:<key>, settings, computer, session:<key>, about:<key>, activity:<key>,
//                              file:<key>:<path>
//   --sheet <sheet>            pair, pair-link, pair-error, screenshot, handoff:<key>; note (with --open session)
//   --glance                   Live Activity, widget and one real alert from the state on screen
//   --alert <screen>           an alert after 8 seconds: limits, limits:<identifier>, or session:<key>
//   --fixture <name>           a frozen state that the sample story does not have, see `DebugFixture`

enum DebugLaunch {
    private static let arguments = ProcessInfo.processInfo.arguments

    static let isDemo = arguments.contains("--demo")

    static let fixture: DebugFixture? = value(after: "--fixture").flatMap(DebugFixture.named)

    static let startPath: [Route]? = {
        guard let screen = value(after: "--open") else { return nil }
        let parts = screen.split(separator: ":", maxSplits: 1).map(String.init)
        let key = parts.count > 1 ? parts[1] : ""
        switch parts[0] {
        case "limits": return [.limits]
        case "history": return [.history]
        case "history-session": return [.history, .session(key)]
        case "settings": return [.settings]
        case "computer": return [.settings, .computer(DebugFixture.hostId)]
        case "session": return [.session(key)]
        case "about": return [.session(key), .about(key)]
        case "activity": return [.session(key), .activity(key)]
        case "file":
            // A session key has a colon of its own.
            let cut = key.lastIndex(of: ":") ?? key.endIndex
            let session = String(key[..<cut])
            return [.session(session), .file(sessionKey: session, path: String(key[cut...].dropFirst()))]
        default: return nil
        }
    }()

    static let sheet: String? = value(after: "--sheet")

    static let showsGlance = arguments.contains("--glance")

    /// A made-up app screen to draw on.
    static var samplePicture: Data {
        let size = CGSize(width: 900, height: 1400)
        return UIGraphicsImageRenderer(size: size).pngData { context in
            UIColor(white: 0.97, alpha: 1).setFill()
            context.fill(CGRect(origin: .zero, size: size))
            let bold = [NSAttributedString.Key.font: UIFont.boldSystemFont(ofSize: 60)]
            let plain = [NSAttributedString.Key.font: UIFont.systemFont(ofSize: 40)]
            ("Your order" as NSString).draw(at: CGPoint(x: 60, y: 90), withAttributes: bold)
            for row in 0..<4 {
                UIColor.white.setFill()
                let y = CGFloat(220 + row * 190)
                UIBezierPath(roundedRect: CGRect(x: 60, y: y, width: 780, height: 160), cornerRadius: 24).fill()
                ("Item \(row + 1)" as NSString).draw(at: CGPoint(x: 100, y: y + 55), withAttributes: plain)
            }
            UIColor.systemIndigo.setFill()
            UIBezierPath(roundedRect: CGRect(x: 60, y: 1180, width: 780, height: 120), cornerRadius: 60).fill()
        }
    }

    /// Goes through the same tap handling as a real alert.
    static func scheduleSampleAlert() {
        guard let target = value(after: "--alert") else { return }
        let content = UNMutableNotificationContent()
        content.title = "Sample alert"
        content.body = target
        var identifier = "herdall.quota.sample"
        if target.hasPrefix("limits:") {
            identifier = String(target.dropFirst("limits:".count))
        } else if target.hasPrefix("session:") {
            identifier = "sample.session"
            content.userInfo = ["session_key": String(target.dropFirst("session:".count))]
        }
        let request = UNNotificationRequest(
            identifier: identifier, content: content,
            trigger: UNTimeIntervalNotificationTrigger(timeInterval: 8, repeats: false)
        )
        Task {
            let center = UNUserNotificationCenter.current()
            _ = try? await center.requestAuthorization(options: [.alert])
            try? await center.add(request)
        }
    }

    private static func value(after flag: String) -> String? {
        guard let index = arguments.firstIndex(of: flag), index + 1 < arguments.count else { return nil }
        return arguments[index + 1]
    }
}

/// A state built from wire JSON, so it goes through the same decoding as real data.
struct DebugFixture {
    static let hostId = "room-studio"

    var mission: MissionControlUiState
    var connection: ConnectionState = ConnectionState.Connected(host: "studio-mac", transport: .lan)
    var hosts: [PairedHostConfig] = [host("studio-mac", room: hostId)]
    var capabilities = HostCapabilities(
        gateEnabled: true, canApprove: true, steeringEnabled: true, canSteer: true, inboxEnabled: true,
        remoteHandoffEnabled: true, remoteIdleReplyEnabled: true, openReplyEnabled: true,
        remoteOpenReplyEnabled: true, historyEnabled: true, filePreviewMode: "all_touched",
        longTurnNotifySecs: nil, alertHostTag: nil, hostOs: nil
    )
    var digest: CatchUpDigest?
    var handoff: HandoffResponse?
    var error: String?
    var foundHost: String?

    static func named(_ name: String) -> DebugFixture? {
        let now = currentTimeMs()
        var fixture = DebugFixture(mission: mission([]))
        switch name {
        case "unpaired":
            fixture.connection = ConnectionState.Unpaired.shared
            fixture.hosts = []
            fixture.foundHost = "studio-mac"
        case "revoked":
            fixture.connection = ConnectionState.Revoked.shared
        case "syncing":
            fixture.connection = ConnectionState.Connecting(host: "studio-mac")
            fixture.mission = A2uiStore(json: Kotlinx_serialization_jsonJson.companion).missionState.value
        case "empty":
            break
        case "offline":
            fixture.connection = ConnectionState.HostOffline(hostName: "studio-mac")
            fixture.mission = mission([edit(now), working(now), finished(now)])
        case "offline-empty":
            fixture.connection = ConnectionState.HostOffline(hostName: "studio-mac")
        case "hosts":
            fixture.hosts.append(host("build-box", room: "room-build"))
            fixture.mission = mission([working(now), finished(now)])
            fixture.digest = CatchUpDigest(
                sinceMs: now - 7_200_000, generatedAtMs: now, completedTurns: 3, filesTouchedCount: 9,
                waitingCount: 1, errorCount: 0, quotaExhaustedCount: 0, highlights: []
            )
        case "many":
            fixture.mission = mission([edit(now)] + (1...16).map { index in
                session("many-\(index)", "Tidy module \(index)", "running", now, minutes: index,
                        extra: #""last_tool_summary":"Reading src/module\#(index).ts""#)
            })
        case "plan":
            fixture.mission = mission([plan(now), edit(now)])
        case "questions":
            fixture.mission = mission([questions(now)])
        case "tool":
            fixture.mission = mission([tool(now)])
        case "off":
            fixture.capabilities = allOff
            fixture.mission = mission([edit(now), finished(now)])
        case "routes", "routes-off", "routes-linux":
            // Finished sessions, one for each place a reply can go to. The key is the route.
            if name == "routes-off" { fixture.capabilities = allOff }
            // There a command turns things on, not the Herdall app.
            if name == "routes-linux" { fixture.capabilities = allOff(on: "linux") }
            fixture.mission = mission(["open", "setup", "stopped", "terminal", "closed"].map { route in
                session(route, "Rewrite the install guide", "idle", now, minutes: 12, extra: """
                "last_outcome_preview":"The guide now starts with Homebrew.","last_turn_duration_ms":1080000,
                "files_touched":["docs/install.md"],"reply_route":"\(route)"
                """)
            })
        case "timeout":
            fixture.mission = mission([edit(now, seconds: 4)])
        case "cloud", "cloud-computer":
            // Read by the phone itself, or listed by a computer that allows everything.
            if name == "cloud" {
                fixture.hosts = [host("Cloud", room: hostId, cloud: CloudAccess(key: "", pinned: [], muted: [], alertsFor: nil, alertsAtMs: 0))]
                fixture.connection = ConnectionState.Connected(host: "Cloud", transport: .relay)
                fixture.capabilities = allOff(on: nil, hasHistory: false)
            }
            fixture.mission = mission([
                cloud("cloud-waiting", "waiting_input", now, extra: """
                "waiting":{"reason":"question","since_ms":\(now - 720_000)}
                """),
                cloud("cloud-working", "running", now, extra: #""last_tool_summary":"Reading docs/install.md""#),
                cloud("cloud-done", "idle", now, extra: #""last_outcome_preview":"The guide starts with Homebrew.""#),
                cloud("cloud-failed", "error", now, extra: #""last_error":"Usage limit reached""#),
            ])
        case "elsewhere":
            fixture.mission = mission([elsewhere(now)])
        case "error":
            fixture.mission = mission([edit(now)])
            fixture.error = "The computer did not answer. Check the connection and try again."
        case "warnings":
            fixture.mission = mission([warnings(now), working(now)])
            // The context is full, so a fresh session of the same agent comes first.
            fixture.handoff = handoff("warnings", candidates: [.claude, .codex, .gemini])
        case "limit":
            // Resets in two hours: Claude usually continues by itself.
            fixture.mission = mission([limited(now)], quotas: claudeLimit(resetsAt: now + 7_200_000))
            fixture.handoff = handoff("limited", candidates: [.codex, .gemini])
        case "limit-week":
            fixture.mission = mission([limited(now)], quotas: claudeLimit(resetsAt: now + 3 * 86_400_000))
            fixture.handoff = handoff("limited", candidates: [.codex, .gemini])
        default:
            return nil
        }
        return fixture
    }

    private static let allOff = allOff(on: nil)

    private static func allOff(on hostOs: String?, hasHistory: Bool = true) -> HostCapabilities { HostCapabilities(
        gateEnabled: false, canApprove: false, steeringEnabled: false, canSteer: false,
        inboxEnabled: false, remoteHandoffEnabled: false, remoteIdleReplyEnabled: false,
        openReplyEnabled: false, remoteOpenReplyEnabled: false, historyEnabled: hasHistory,
        filePreviewMode: "off", longTurnNotifySecs: nil, alertHostTag: nil, hostOs: hostOs
    ) }

    // MARK: - Sessions

    private static func edit(_ now: Int64, seconds: Int64 = 600) -> String {
        session("edit", "Rate-limit the login route", "waiting_input", now, minutes: 1, extra: """
        "git_branch":"feat/rate-limit","waiting":{"reason":"permission","since_ms":\(now - 60000),"gate":{
        "gate_id":"g-edit","payload_digest":"d","tool_name":"Edit","kind":"file_edit","remote_allowed":true,
        "target_path":"src/routes/login.ts","risk_level":"medium","lines_added":3,"lines_removed":1,
        "session_rule_suggestion":"Edit src/routes/*","expires_at_ms":\(now + seconds * 1000),
        "max_expires_at_ms":\(now + seconds * 1000 + 240_000),
        "diff_preview":"-const user = await signIn(req.body)\\n+const hit = await limiter.take(req.ip, { points: 5, duration: 60 })\\n+if (!hit.ok) return tooMany(res, hit)\\n+const user = await signIn(req.body)"}}
        """)
    }

    private static func plan(_ now: Int64) -> String {
        session("plan", "Move sessions to Redis", "waiting_input", now, minutes: 2, extra: """
        "waiting":{"reason":"permission","since_ms":\(now - 120000),"gate":{
        "gate_id":"g-plan","payload_digest":"d","tool_name":"ExitPlanMode","kind":"plan_approval",
        "remote_allowed":true,"expires_at_ms":\(now + 600_000),
        "plan_preview":"## Goal\\nSessions survive a restart.\\n\\n1. Add a `SessionStore` with a Redis backend\\n2. Write to both stores for one release\\n3. Read from Redis and drop the old table\\n\\n**Risk:** a slow Redis delays every request, so reads time out after 50 ms.\\n\\n```\\nredis://localhost:6379/0\\n```"}}
        """)
    }

    private static func questions(_ now: Int64) -> String {
        session("questions", "Set up the nightly report", "waiting_input", now, minutes: 3, extra: """
        "waiting":{"reason":"question","since_ms":\(now - 180000),"gate":{
        "gate_id":"g-q","payload_digest":"d","tool_name":"AskUserQuestion","kind":"question",
        "remote_allowed":true,"expires_at_ms":\(now + 600_000),"questions":[
        {"header":"Recipients","question":"Who should get the report?","multi_select":true,"options":[
        {"label":"Support","description":"3 people"},{"label":"Finance","description":"2 people"},
        {"label":"Everyone","description":"The whole company, including people on leave and contractors"}]},
        {"header":"Time","question":"When should it run?","multi_select":false,"options":[
        {"label":"06:00"},{"label":"22:00"}]}]}}
        """)
    }

    private static func tool(_ now: Int64) -> String {
        session("tool", "Sort the open tickets", "waiting_input", now, minutes: 1, extra: """
        "waiting":{"reason":"permission","since_ms":\(now - 60000),"gate":{
        "gate_id":"g-tool","payload_digest":"d","tool_name":"mcp__tracker__create_issue","kind":"generic",
        "remote_allowed":true,"expires_at_ms":\(now + 600_000),
        "command_preview":"{\\"title\\":\\"Login fails after a password reset\\",\\"project\\":\\"web\\",\\"labels\\":[\\"bug\\",\\"auth\\"]}"}}
        """)
    }

    private static func elsewhere(_ now: Int64) -> String {
        session("elsewhere", "Rate-limit the login route", "waiting_input", now, minutes: 1, extra: """
        "last_gate_fallback":{"gate_id":"g-old","reason":"answered_on_host","at_ms":\(now - 5000)},
        "waiting":{"reason":"permission","since_ms":\(now - 60000),"tool_name":"Bash",
        "target_summary":"npm run migrate -- --env staging"}
        """)
    }

    private static func cloud(_ key: String, _ status: String, _ now: Int64, extra: String) -> String {
        session(key, "Rewrite the install guide", status, now, minutes: 12, extra: """
        "reply_route":"cloud","cloud":{"url":"https://claude.ai/code/session_sample"},
        "active_plan_path":"docs/plan.md","files_touched":["docs/install.md"],\(extra)
        """)
    }

    private static func working(_ now: Int64) -> String {
        session("working", "Move sync to a queue", "running", now, minutes: 22, extra: """
        "git_branch":"sync-queue","plan_steps":[{"id":"1","label":"Read the sync service","state":"done"},
        {"id":"2","label":"Run the integration tests","state":"active"},
        {"id":"3","label":"Remove the old lock","state":"pending"}]
        """)
    }

    private static func warnings(_ now: Int64) -> String {
        session("warnings", "Clean up the image cache", "running", now, minutes: 14, extra: """
        "brake_pending":true,"pending_steering_count":2,"last_tool_summary":"Reading src/cache.ts",
        "usage":{"context_used_pct":91,"context_tokens":182000,"context_window_tokens":200000},
        "approval_posture":{"posture":"ungated","label":"Approvals off"},
        "advisories":[{"id":"a1","kind":"file_collision","severity":"warning",
        "title":"Two sessions edit the same file","detail":"The other session changed it 2 minutes ago.",
        "related_sessions":["working"],"target_path":"src/cache.ts"},
        {"id":"a2","kind":"fix_loop","severity":"warning","title":"The same test failed four times",
        "detail":"It may be going in circles."}]
        """)
    }

    private static func limited(_ now: Int64) -> String {
        session("limited", "Split the billing service", "error", now, minutes: 6, extra: """
        "last_error":"Usage limit reached","files_touched":["src/billing/invoice.ts","src/billing/tax.ts"]
        """)
    }

    private static func claudeLimit(resetsAt: Int64) -> String {
        """
        {"agent":"claude","updated_at_ms":\(currentTimeMs()),"windows":[
        {"label":"5h","remaining_pct":0,"resets_at_ms":\(resetsAt)},{"label":"7d","remaining_pct":41}]}
        """
    }

    private static func handoff(_ key: String, candidates: [AgentKind]) -> HandoffResponse {
        let left: [Int32] = [82, 71, 64]
        return HandoffResponse(
            ok: true, sessionKey: key, sourceAgent: .claude, sourceStillRunning: false,
            recommendedTarget: candidates.first, briefMarkdown: "# Sample brief\n\nContinue from the open steps.",
            candidates: zip(candidates, left).map { agent, percent in
                HandoffCandidate(
                    agent: agent, displayName: agent.displayName, bindingWindowLabel: "5h",
                    bindingRemainingPct: KotlinInt(value: percent), quotaUpdatedAtMs: nil, exhausted: false,
                    supportsGuiFocus: false, bundleIds: []
                )
            },
            briefTarget: candidates.first
        )
    }

    private static func finished(_ now: Int64) -> String {
        session("finished", "Rewrite the install guide", "ended", now, minutes: 12, extra: """
        "last_outcome_preview":"The guide now starts with Homebrew.","last_turn_duration_ms":1080000,
        "files_touched":["docs/install.md"]
        """)
    }

    private static func session(
        _ key: String, _ title: String, _ status: String, _ now: Int64, minutes: Int, extra: String
    ) -> String {
        let since = now - Int64(minutes) * 60_000
        return """
        "\(key)":{"session_key":"\(key)","agent":"claude","project_name":"api-gateway","agent_title":"\(title)",
        "status":"\(status)","started_at_ms":\(since),"status_changed_at_ms":\(since),"last_event_at_ms":\(since),
        \(extra)}
        """
    }

    private static func mission(_ sessions: [String], quotas: String = "") -> MissionControlUiState {
        let store = A2uiStore(json: Kotlinx_serialization_jsonJson.companion)
        store.applyRawJson(rawJson: """
        {"version":"1.0","createSurface":{"surfaceId":"mission_control",
        "catalogId":"https://herdall.dev/a2ui/v1_0/catalog.json","dataModel":{
        "host":{"name":"studio-mac"},"sessions":{\(sessions.joined(separator: ","))},
        "quotas":[\(quotas)]}}}
        """)
        return store.missionState.value
    }

    private static func host(_ name: String, room: String, cloud: CloudAccess? = nil) -> PairedHostConfig {
        PairedHostConfig(
            hostName: name, hosts: ["192.168.1.20"], tlsPort: 7443, fingerprintB64Url: "c2FtcGxlLWZpbmdlcnByaW50",
            deviceId: "sample-phone", deviceToken: "", e2eeKeyB64Url: nil, relayUrl: nil, roomId: room,
            clientTicket: nil, cachedPushGrants: [:], syncedFcmToken: nil,
            lastConnectedAtMs: currentTimeMs() - 2_400_000, alertHostTag: nil, cloud: cloud
        )
    }
}
#endif
