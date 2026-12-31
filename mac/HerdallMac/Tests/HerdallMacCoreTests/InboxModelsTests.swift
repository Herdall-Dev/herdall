@testable import HerdallMacCore
import XCTest

/// Mirrors `InboxModelsTest.kt`: keep the cases and the expected texts the same.
final class InboxModelsTests: XCTestCase {
    private let now: Int64 = 1_800_000_000_000
    private let minute: Int64 = 60_000
    private let allOn = HostCapabilities(canApprove: true, canSteer: true, idleReplyEnabled: true)
    private let allOff = HostCapabilities()

    // MARK: Builders

    private func session(
        _ key: String = "a",
        _ status: String,
        agent: String = "claude",
        surface: String = "cli",
        ageMin: Int64 = 5,
        startedMin: Int64 = 60,
        _ extra: [String: Any] = [:]
    ) throws -> SessionSnapshot {
        var json: [String: Any] = [
            "session_key": key, "agent": agent, "surface": surface, "project_name": "api-gateway",
            "status": status, "agent_title": "Title \(key)",
            "started_at_ms": now - startedMin * minute,
            "status_changed_at_ms": now - ageMin * minute,
            "last_event_at_ms": now - ageMin * minute,
        ]
        json.merge(extra) { $1 }
        return try JSONDecoder().decode(SessionSnapshot.self, from: JSONSerialization.data(withJSONObject: json))
    }

    private func waiting(_ ageMin: Int64) -> [String: Any] {
        ["waiting": ["reason": "permission", "since_ms": now - ageMin * minute]]
    }

    private func gate(
        _ kind: String = "command",
        _ preview: String = "npm test",
        path: String? = nil,
        tool: String = "Bash",
        expiresAtMs: Int64? = nil,
        remoteAllowed: Bool = true,
        questions: [[String: Any]] = []
    ) -> [String: Any] {
        var json: [String: Any] = [
            "gate_id": "g1", "payload_digest": "d1", "tool_name": tool, "command_preview": preview,
            "expires_at_ms": expiresAtMs ?? now + minute, "remote_allowed": remoteAllowed, "kind": kind,
            "questions": questions,
        ]
        if let path { json["target_path"] = path }
        return json
    }

    private func asking(
        _ gate: [String: Any]?,
        agent: String = "claude",
        surface: String = "cli",
        _ extra: [String: Any] = [:]
    ) throws -> SessionSnapshot {
        var wait: [String: Any] = ["reason": "permission", "since_ms": now - minute]
        if let gate { wait["gate"] = gate }
        return try session("a", "waiting_input", agent: agent, surface: surface, extra.merging(["waiting": wait]) { $1 })
    }

    private func state(_ sessions: [SessionSnapshot], quotas: [AgentQuota] = []) -> MissionControlState {
        var state = MissionControlState()
        state.sessions = Dictionary(uniqueKeysWithValues: sessions.map { ($0.sessionKey, $0) })
        state.order = sessions.map(\.sessionKey)
        state.quotas = quotas
        return state
    }

    private func keys(_ group: InboxGroup) -> [String] { group.rows.map(\.sessionKey) }

    // MARK: Sections

    func testEverySessionAppearsOnceInTheFixedSectionOrder() throws {
        let mission = state([
            try session("idle", "idle"),
            try session("run", "running"),
            try session("seen", "idle", ["last_outcome_preview": "All good"]),
            try session("fresh", "idle", ["last_outcome_preview": "All good"]),
            try session("stale", "stale"),
            try session("ended", "ended"),
            try session("err", "error", ["last_error": "Boom"]),
            try session("wait", "waiting_input", waiting(1)),
        ])
        let groups = mission.inboxSections(seenOutcomes: ["seen": now - 5 * minute], nowMs: now)
        XCTAssertEqual(groups.map(\.section), InboxSection.allCases)
        XCTAssertEqual(keys(groups[0]), ["wait"])
        XCTAssertEqual(keys(groups[1]), ["err"])
        XCTAssertEqual(keys(groups[2]), ["fresh"])
        XCTAssertTrue(groups[2].rows[0].isUnread)
        XCTAssertEqual(keys(groups[3]), ["run"])
        XCTAssertEqual(Set(keys(groups[4])), ["idle", "seen", "stale", "ended"])
        XCTAssertEqual(groups.reduce(0) { $0 + $1.rows.count }, mission.sessions.count)

        // Empty sections are left out.
        let one = state([try session("run", "running")]).inboxSections(seenOutcomes: [:], nowMs: now)
        XCTAssertEqual(one.map(\.section), [.working])
        XCTAssertTrue(state([]).inboxSections(seenOutcomes: [:], nowMs: now).isEmpty)
    }

    func testNeedsYouPutsPinnedThenOldestFirstAndMutedLastWithoutCounting() throws {
        let mission = state([
            try session("new", "waiting_input", waiting(1)),
            try session("mutedPinned", "waiting_input", waiting(90).merging(["muted": true, "pinned": true]) { $1 }),
            try session("old", "waiting_input", waiting(30)),
            try session("pinned", "waiting_input", waiting(2).merging(["pinned": true]) { $1 }),
        ])
        let group = try XCTUnwrap(mission.inboxSections(seenOutcomes: [:], nowMs: now).first)
        XCTAssertEqual(keys(group), ["pinned", "old", "new", "mutedPinned"])
        XCTAssertEqual(group.count, 3)
        XCTAssertEqual(mission.needsYouCount, 3)
        XCTAssertTrue(group.rows[3].isMuted)
    }

    func testFinishedSectionsAreNewestFirstAndWorkingRowsNeverJump() throws {
        let failed = state([
            try session("e30", "error", ageMin: 30),
            try session("e2muted", "error", ageMin: 2, ["muted": true]),
            try session("e9", "error", ageMin: 9),
            try session("e40pinned", "error", ageMin: 40, ["pinned": true]),
        ]).inboxSections(seenOutcomes: [:], nowMs: now)
        XCTAssertEqual(keys(failed[0]), ["e9", "e30", "e40pinned", "e2muted"])

        func working(_ ages: [Int64]) throws -> [String] {
            keys(state([
                try session("b", "running", ageMin: ages[0], startedMin: 20),
                try session("a", "running", ageMin: ages[1], startedMin: 50),
                try session("p", "running", ageMin: ages[2], startedMin: 5, ["pinned": true]),
            ]).inboxSections(seenOutcomes: [:], nowMs: now)[0])
        }
        XCTAssertEqual(try working([1, 2, 3]), ["p", "a", "b"])
        XCTAssertEqual(try working([3, 2, 1]), ["p", "a", "b"])
    }

    // MARK: Rows

    func testWaitingLineSaysWhatTheAgentWants() throws {
        func line(_ gate: [String: Any]) throws -> String { try asking(gate).inboxLine }
        XCTAssertEqual(
            try line(gate("file_edit", "Edit", path: "src/routes/login.ts", tool: "Edit")),
            "Wants to edit src/routes/login.ts"
        )
        XCTAssertEqual(
            try line(gate("file_edit", "Edit", path: "/Users/demo/code/api/src/routes/login.ts", tool: "Edit")),
            "Wants to edit routes/login.ts"
        )
        XCTAssertEqual(try line(gate("file_edit", "apply_patch", tool: "apply_patch")), "Wants to edit a file")
        XCTAssertEqual(try line(gate()), "Wants to run npm test")
        XCTAssertEqual(try line(gate("command", "\n  cd api\n  npm test\n")), "Wants to run cd api \u{2026}")
        XCTAssertEqual(try line(gate("command", "  ")), "Wants to run a command")
        XCTAssertEqual(try line(gate("plan_approval", "Plan", tool: "ExitPlanMode")), "Has a plan for you to review")
        XCTAssertEqual(try line(gate("generic", "{\"url\":\"x\"}", tool: "WebFetch")), "Wants to use WebFetch")
        XCTAssertEqual(try line(gate("generic", "{}", tool: "mcp__tracker__create_issue")), "Wants to use create issue")
        XCTAssertEqual(
            try line(gate("question", "x", questions: [["question": "Which **date format** should the export use?"]])),
            "Which date format should the export use?"
        )
    }

    func testPassiveWaitingLineNeverShowsPlaceholders() throws {
        func line(_ reason: String, message: String? = nil, tool: String? = nil, target: String? = nil) throws -> String {
            var wait: [String: Any] = ["reason": reason, "since_ms": now]
            wait["message_preview"] = message
            wait["tool_name"] = tool
            wait["target_summary"] = target
            return try session("a", "waiting_input", ["waiting": wait]).inboxLine
        }
        XCTAssertEqual(try line("permission", tool: "run_command", target: "npm run build"), "Wants to run npm run build")
        XCTAssertEqual(try line("permission", message: "Approve Edit?", tool: "Edit", target: "src/a.ts"), "Wants to edit src/a.ts")
        XCTAssertEqual(try line("permission", tool: "Read", target: "src/a.ts"), "Wants to read src/a.ts")
        XCTAssertEqual(try line("permission", message: "rm old.log", tool: "bash"), "Wants to run rm old.log")
        XCTAssertEqual(try line("permission", message: "Tool approval needed in Antigravity CLI"), "Waiting for your approval")
        XCTAssertEqual(try line("question", message: "Waiting for your review"), "Has something for you to review")
        XCTAssertEqual(try line("question", message: "Use `tabs` or spaces?"), "Use tabs or spaces?")
        XCTAssertEqual(try line("question"), "Waiting for your answer")
        XCTAssertEqual(try line("unknown"), "Waiting for you")
        XCTAssertEqual(try session("a", "waiting_input").inboxLine, "Waiting for you")
    }

    func testFailedLineNamesTheLimitOrTheFirstLineOfTheError() throws {
        func line(_ error: String?, headline: String? = nil) throws -> String {
            var extra: [String: Any] = [:]
            extra["last_error"] = error
            if let headline { extra["digest"] = ["phase": "error", "headline": headline] }
            return try session("a", "error", extra).inboxLine
        }
        XCTAssertEqual(try line("Usage limit reached for this account"), "Hit its usage limit")
        XCTAssertEqual(try line("HTTP 429"), "Hit its usage limit")
        XCTAssertEqual(try line("RESOURCE_EXHAUSTED"), "Hit its usage limit")
        XCTAssertEqual(try line(nil, headline: "Quota / rate limit reached"), "Hit its usage limit")
        XCTAssertEqual(try line("\n**Build failed** in `core`\nsecond line"), "Build failed in core")
        XCTAssertEqual(try line(nil, headline: "Authentication failed"), "Authentication failed")
        XCTAssertEqual(try line(nil), "Stopped with an error")
    }

    func testFinishedLineUsesARealDurationElseThePlainOutcome() throws {
        func line(_ ms: Int64?) throws -> String {
            var extra: [String: Any] = ["last_outcome_preview": "**Done**, see `README.md`"]
            extra["last_turn_duration_ms"] = ms
            return try session("a", "idle", extra).inboxLine
        }
        XCTAssertEqual(try line(nil), "Done, see README.md")
        XCTAssertEqual(try line(18 * minute + 20_000), "Finished in 18 min")
        XCTAssertEqual(try line(45_000), "Finished in 45 sec")
        XCTAssertEqual(try line(72 * minute), "Finished in 1 h 12 min")
        XCTAssertEqual(try line(300), "Done, see README.md")
        XCTAssertEqual(try session("a", "ended").inboxLine, "Finished")
        XCTAssertEqual(try session("a", "idle").inboxLine, "Ready for the next task")
        XCTAssertEqual(try session("a", "stale").inboxLine, "No news for a while")
    }

    func testWorkingLineAndStepText() throws {
        let base = try session("a", "running")
        XCTAssertEqual(base.inboxLine, "Working")
        XCTAssertNil(base.stepText)
        func steps(_ states: [String]) -> [[String: Any]] {
            zip(["Read the code", "Run the tests", "Clean up"], states).enumerated().map { index, step in
                ["id": "\(index)", "label": step.0, "state": step.1]
            }
        }
        let digest: [String: Any] = ["phase": "editing", "headline": "Editing a.ts"]
        let active = steps(["done", "active", "pending"])
        let stepped = try session("a", "running", ["plan_steps": active, "digest": digest])
        XCTAssertEqual(stepped.inboxLine, "Run the tests")
        XCTAssertEqual(stepped.stepText, "Step 2 of 3")
        XCTAssertEqual(try session("a", "running", ["plan_steps": steps(["done", "done", "done"])]).stepText, "Step 3 of 3")
        XCTAssertEqual(
            try session("a", "running", ["run": ["iteration_current": 14, "iteration_total": 20]]).stepText,
            "Round 14 of 20"
        )
        // Subagents say more than the step they belong to.
        let subagents: [[String: Any]] = (0..<3).map { ["id": "s\($0)", "status": "running", "started_at_ms": now] }
        let done: [String: Any] = ["id": "d", "status": "done", "started_at_ms": now]
        XCTAssertEqual(
            try session("a", "running", ["plan_steps": active, "active_subagents": subagents + [done]]).inboxLine,
            "3 subagents running"
        )
        XCTAssertEqual(
            try session("a", "running", ["active_subagents": [subagents[0]]]).inboxLine,
            "1 subagent running"
        )
        XCTAssertEqual(try session("a", "running", ["digest": digest]).inboxLine, "Editing a.ts")
        XCTAssertEqual(
            try session("a", "running", ["digest": ["phase": "planning", "headline": "Thinking on task"]]).inboxLine,
            "Planning the next step"
        )
        XCTAssertEqual(
            try session("a", "running", ["active_tools": [["name": "Bash", "target_summary": "npm test", "started_at_ms": now]]]).inboxLine,
            "Running npm test"
        )
        // The step belongs to work in progress only.
        XCTAssertEqual(stepped.inboxRow(seenOutcomes: [:], nowMs: now).stepText, "Step 2 of 3")
        XCTAssertNil(try session("a", "error", ["plan_steps": active]).inboxRow(seenOutcomes: [:], nowMs: now).stepText)
    }

    func testRowCarriesPlaceTimeAndASpokenLabelThatStartsWithTheState() throws {
        let row = try asking(gate(), ["pinned": true, "muted": true]).inboxRow(seenOutcomes: [:], nowMs: now)
        XCTAssertEqual(row.title, "Title a")
        XCTAssertEqual(row.place, "api-gateway · Claude")
        XCTAssertEqual(row.timeLabel, "1m")
        XCTAssertEqual(
            row.accessibilityLabel,
            "Needs you. Title a. Wants to run npm test. api-gateway, Claude. 1 minute. Pinned. Muted"
        )
        let waiting = try asking(gate())
        func place(_ host: String?) -> String { waiting.inboxRow(seenOutcomes: [:], nowMs: now, hostName: host).place }
        XCTAssertEqual(place("build-box"), "api-gateway · Claude on build-box")
        XCTAssertEqual(place("This Mac"), "api-gateway · Claude on your computer")
        XCTAssertEqual(place("  "), "api-gateway · Claude")
        XCTAssertEqual(try session("g", "idle", agent: "gemini").plainAgentName, "Gemini")
        XCTAssertEqual(try session("c", "idle", agent: "grok", surface: "ide").plainAgentName, "Cursor")
        XCTAssertEqual(waiting.detailStatusLine(hostName: "studio-mac", nowMs: now), "Claude on studio-mac · waiting 1m")
        XCTAssertEqual(waiting.detailStatusLine(hostName: nil, nowMs: now - minute), "Claude · waiting now")
        XCTAssertEqual(
            try session("d", "idle", ["last_outcome_preview": "x"]).detailStatusLine(hostName: nil, nowMs: now),
            "Claude · finished 5m ago"
        )
        XCTAssertEqual(try asking(gate(), ["git_branch": " main "]).repoBranchLine, "api-gateway · main")
    }

    func testTheDetailLineSaysFinishedOnlyWhenSomethingFinished() throws {
        func detail(_ session: SessionSnapshot, at: Int64? = nil, _ locale: HerdallLocale = .en) -> String {
            session.detailStatusLine(hostName: nil, nowMs: at ?? now, locale: locale)
        }
        let quiet = try session("s", "stale", ageMin: 120, ["last_outcome_preview": "An older answer"])
        let opened = try session("o", "idle")
        XCTAssertEqual(detail(quiet), "Claude · no news for 2h")
        XCTAssertEqual(detail(opened), "Claude · idle 5m")
        XCTAssertEqual(detail(opened, at: now - 5 * minute), "Claude · idle")
        XCTAssertEqual(detail(try session("o", "idle", ["last_turn_duration_ms": 90_000])), "Claude · finished 5m ago")
        XCTAssertEqual(detail(try session("e", "ended")), "Claude · finished 5m ago")
        XCTAssertEqual(detail(quiet, .tr), "Claude · 2 saattir haber yok")
        XCTAssertEqual(detail(opened, .tr), "Claude · 5 dakikadır boşta")
        XCTAssertEqual(detail(try session("r", "running", ageMin: 72 * 60), .tr), "Claude · 3 gündür çalışıyor")
        XCTAssertEqual(detail(try asking(gate()), at: now - minute, .tr), "Claude · az önce sordu")
    }

    func testActivityKeepsFileNamesAndEmojiWhole() throws {
        func line(_ headline: String, _ locale: HerdallLocale = .en) throws -> String {
            try session("a", "running", ["digest": ["phase": "editing", "headline": headline]]).inboxLine(locale: locale)
        }
        XCTAssertEqual(try line("Editing __init__.py"), "Editing __init__.py")
        XCTAssertEqual(try line("rm *.log *.tmp"), "rm *.log *.tmp")
        XCTAssertEqual(try line("Building & testing"), "Building and testing")
        // 198 letters and an emoji: the cut would fall inside the emoji.
        XCTAssertEqual(try line(String(repeating: "x", count: 198) + "\u{1F680}yyy"), String(repeating: "x", count: 198) + "\u{2026}")
        for emoji in ["\u{1F468}\u{200D}\u{1F4BB}", "\u{1F44D}\u{1F3FD}", "e\u{301}\u{302}"] {
            let letters = String(repeating: "x", count: 197)
            XCTAssertEqual(try line(letters + emoji + "yyy"), letters + "\u{2026}")
        }
        XCTAssertEqual(try line("Running Rust tests", .tr), "Rust testlerini çalıştırıyor")
        XCTAssertEqual(try line("Running Docker Compose", .tr), "Çalıştırılıyor: Docker Compose")
    }

    func testPlaceNeverRepeatsTheAgent() throws {
        let unknown = try session("a", "running", ["project_name": " "])
        let row = try XCTUnwrap(state([unknown]).inboxSections(seenOutcomes: [:], nowMs: now).first?.rows.first)
        XCTAssertEqual(row.place, "Claude")
        XCTAssertEqual(row.repoName, "Claude")
    }

    func testTimeLabelsAreCompact() {
        func label(_ ageMs: Int64) -> String { InboxFormat.timeLabel(sinceMs: now - ageMs, nowMs: now) }
        XCTAssertEqual(label(59_000), "now")
        XCTAssertEqual(label(-5_000), "now")
        XCTAssertEqual(label(minute), "1m")
        XCTAssertEqual(label(59 * minute), "59m")
        XCTAssertEqual(label(150 * minute), "2h")
        XCTAssertEqual(label(3 * 24 * 60 * minute), "3d")
        XCTAssertEqual(InboxFormat.timeLabel(sinceMs: 0, nowMs: now), "")
        XCTAssertEqual(InboxFormat.spokenTime(sinceMs: now - 150 * minute, nowMs: now), "2 hours")
    }

    // MARK: Answering

    func testALiveGateIsAnsweredHereOnlyWhenAllowed() throws {
        func capability(_ gate: [String: Any], _ caps: HostCapabilities) throws -> AnswerCapability? {
            try asking(gate).answerState(capabilities: caps, hostName: "studio-mac", nowMs: now)?.capability
        }
        XCTAssertEqual(try capability(gate(), allOn), .answerHere)
        XCTAssertEqual(try capability(gate(expiresAtMs: 0), allOn), .answerHere)
        XCTAssertEqual(try capability(gate(), allOff), .offForThisDevice)
        XCTAssertEqual(try capability(gate(remoteAllowed: false), allOn), .offForThisDevice)
        XCTAssertEqual(try capability(gate(expiresAtMs: now), allOn), .timedOut)
        XCTAssertEqual(try capability(gate(expiresAtMs: now - 1), allOff), .timedOut)
        XCTAssertNil(try session("r", "running").answerState(capabilities: allOn, hostName: nil, nowMs: now))
        let live = try XCTUnwrap(asking(gate(expiresAtMs: now + 47_000)).waiting?.gate)
        XCTAssertEqual(live.answerWindowLabel(nowMs: now), "Answer here for 0:47")
    }

    func testTheMacAnswersWithItsOwnRightsNotThePhonesRights() throws {
        let on = GateConfig(enabled: true, allowLocalMac: true, enabledAgents: [.claude])
        let steering = SteeringConfig(enabled: true, allowLocalMac: true)
        let claude = HostCapabilities.local(gate: on, steering: steering, handoff: HandoffConfig(), agent: .claude)
        XCTAssertEqual(claude, HostCapabilities(canApprove: true, canSteer: true, idleReplyEnabled: true, isLocal: true))
        // `remote_allowed` is about phones; the Mac may answer although no phone may.
        let waiting = try asking(gate(remoteAllowed: false))
        XCTAssertEqual(waiting.answerState(capabilities: claude, hostName: nil, nowMs: now)?.capability, .answerHere)
        XCTAssertFalse(HostCapabilities.local(gate: on, steering: steering, handoff: HandoffConfig(), agent: .codex).canApprove)
        XCTAssertTrue(HostCapabilities.local(gate: on, steering: steering, handoff: HandoffConfig(), agent: .custom).canApprove)
        // Everything that answers is off by default.
        let fresh = HostCapabilities.local(gate: GateConfig(), steering: SteeringConfig(), handoff: HandoffConfig(), agent: .claude)
        XCTAssertFalse(fresh.canApprove)
        XCTAssertFalse(fresh.canSteer)
        let phoneOnly = GateConfig(enabled: true, allowLocalMac: false, enabledAgents: [.claude])
        XCTAssertFalse(HostCapabilities.local(gate: phoneOnly, steering: steering, handoff: HandoffConfig(), agent: .claude).canApprove)
    }

    func testWithoutAGateTheReasonDecides() throws {
        func after(_ reason: String, atMs: Int64? = nil, _ caps: HostCapabilities? = nil) throws -> AnswerState {
            let fallback: [String: Any] = ["gate_id": "g0", "reason": reason, "at_ms": atMs ?? now - minute]
            return try XCTUnwrap(asking(nil, ["last_gate_fallback": fallback])
                .answerState(capabilities: caps ?? allOn, hostName: "studio-mac", nowMs: now))
        }
        let timedOut = try after("timeout")
        XCTAssertEqual(timedOut.capability, .timedOut)
        XCTAssertEqual(timedOut.sentence, "Not answered in time. Claude is still asking in the terminal on studio-mac.")
        XCTAssertFalse(timedOut.canAnswerHere)
        XCTAssertEqual(try after("answered_on_host").sentence, "Answered on studio-mac.")
        XCTAssertEqual(try after("shutdown").sentence, "Claude is asking in the terminal on studio-mac.")
        // An unknown wire value is never a crash and never a claim.
        XCTAssertEqual(try after("moon_phase").capability, .inTerminal)
        // A fallback from an earlier request says nothing about this one.
        XCTAssertEqual(try after("timeout", atMs: now - 5 * minute).capability, .inTerminal)
        XCTAssertEqual(try after("timeout", atMs: now - 5 * minute, allOff).capability, .offForThisDevice)

        let off = try XCTUnwrap(asking(nil).answerState(capabilities: allOff, hostName: "studio-mac", nowMs: now))
        XCTAssertTrue(off.canBeSwitchedOn)
        XCTAssertEqual(off.sentence, "Answering from this device is off. You can switch it on in Herdall on studio-mac.")
        // The agent never asks in this mode, so switching it on would change nothing.
        func posture(_ value: String) throws -> AnswerCapability? {
            try asking(nil, ["approval_posture": ["posture": value, "label": "x"]])
                .answerState(capabilities: allOff, hostName: nil, nowMs: now)?.capability
        }
        XCTAssertEqual(try posture("ungated"), .inTerminal)
        XCTAssertEqual(try posture("future"), .offForThisDevice)
    }

    func testOnTheComputerItselfNoHostIsNamed() throws {
        func sentence(_ session: SessionSnapshot, _ caps: HostCapabilities) -> String? {
            session.answerState(capabilities: caps, hostName: nil, nowMs: now)?.sentence
        }
        XCTAssertEqual(
            sentence(try asking(gate(expiresAtMs: now - 1)), allOn),
            "Not answered in time. Claude is still asking in the terminal."
        )
        XCTAssertEqual(
            sentence(try asking(gate()), allOff),
            "Answering from Herdall is off. You can switch it on in Settings."
        )
        XCTAssertEqual(
            sentence(try asking(nil, agent: "grok", surface: "ide"), allOn),
            "Cursor is asking in its own window."
        )
    }

    func testPassiveOnlyAgentsAreOnlyAnsweredInTheirOwnWindow() throws {
        for agent in ["antigravity", "cline", "windsurf"] {
            let session = try asking(nil, agent: agent)
            let answer = try XCTUnwrap(session.answerState(capabilities: allOff, hostName: "studio-mac", nowMs: now))
            XCTAssertEqual(answer.capability, .onlyInAgent)
            XCTAssertEqual(answer.sentence, "\(session.agent.displayName) only takes answers in its own window.")
            XCTAssertEqual(answer.detail, "This one waits for you on studio-mac.")
            XCTAssertNil(session.answerState(capabilities: allOff, hostName: nil, nowMs: now)?.detail)
        }
        for agent in GateConfig.gateCapableAgents {
            let session = try asking(nil, agent: agent.rawValue)
            XCTAssertEqual(session.answerState(capabilities: allOn, hostName: nil, nowMs: now)?.capability, .inTerminal)
        }
    }

    // MARK: Message box

    func testMessageBoxFollowsTheSession() throws {
        func box(_ session: SessionSnapshot, _ caps: HostCapabilities? = nil) -> MessageBox {
            session.messageBox(capabilities: caps ?? allOn, hostName: "studio-mac", nowMs: now)
        }
        let codex = box(try session("a", "running", agent: "codex"))
        XCTAssertEqual(codex.kind, .runningNote)
        XCTAssertEqual(codex.placeholder, "Note for Codex's next step")
        // Codex only reads notes when a turn ends, so the confirmation must not promise the next step.
        XCTAssertEqual(codex.noteMode, .turnEnd)
        XCTAssertEqual(codex.noteConfirmation, "Codex gets it when this turn ends.")
        let claude = box(try session("a", "running"))
        XCTAssertEqual(claude.noteMode, .whisper)
        XCTAssertEqual(claude.noteConfirmation, "Claude gets it at the next step.")

        let cursor = box(try session("a", "running", agent: "grok", surface: "ide"))
        XCTAssertEqual(cursor.kind, .unavailable)
        XCTAssertFalse(cursor.isAvailable)
        XCTAssertEqual(cursor.reason, "Cursor does not take notes while it works.")
        XCTAssertEqual(
            box(try session("a", "running"), allOff).reason,
            "Notes from this device are off. You can switch them on in Herdall on studio-mac."
        )

        let gemini = box(try session("a", "idle", agent: "gemini"))
        XCTAssertEqual(gemini.kind, .reply)
        XCTAssertEqual(gemini.placeholder, "Reply to Gemini")
        XCTAssertEqual(box(try session("a", "ended")).kind, .reply)
        XCTAssertEqual(box(try session("a", "error", ["last_error": "Build failed"])).kind, .reply)
        XCTAssertEqual(
            box(try session("a", "idle"), allOff).reason,
            "Replies from this device are off. You can switch them on in Herdall on studio-mac."
        )
        // An idle Codex has no turn that could end: its note waits for the next one.
        XCTAssertEqual(
            box(try session("a", "idle", agent: "codex"), HostCapabilities(canApprove: true, canSteer: true)).noteConfirmation,
            "Codex gets it when its next turn ends."
        )
        // Without replies a note still reaches an open session at its next step.
        XCTAssertEqual(box(try session("a", "idle", agent: "opencode")).kind, .runningNote)
        XCTAssertEqual(
            box(try session("a", "ended", agent: "opencode")).reason,
            "OpenCode cannot continue from here. Use it on studio-mac."
        )
        XCTAssertEqual(
            box(try session("a", "error", agent: "opencode", ["last_error": "Usage limit reached"])).reason,
            "OpenCode hit its usage limit. Continue with another agent."
        )
    }

    private let openReplies = HostCapabilities(
        canApprove: true, canSteer: true, idleReplyEnabled: true, openReplyEnabled: true, remoteOpenReplyEnabled: true
    )

    private func routed(_ route: String, _ status: String = "idle", agent: String = "claude") throws -> SessionSnapshot {
        try session("a", status, agent: agent, ["reply_route": route])
    }

    func testAFinishedSessionTakesTheReplyWhereItsRouteLeads() throws {
        func box(
            _ session: SessionSnapshot, _ caps: HostCapabilities, _ host: String? = "studio-mac", _ locale: HerdallLocale = .en
        ) -> MessageBox {
            session.messageBox(capabilities: caps, hostName: host, nowMs: now, locale: locale)
        }
        // Any agent, also one that cannot be continued in a new run.
        for status in ["idle", "error", "stale", "ended"] {
            let open = box(try routed("open", status, agent: "opencode"), openReplies)
            XCTAssertEqual(open.kind, .reply)
            XCTAssertEqual(open.placeholder, "Reply to OpenCode")
        }
        // The right to continue closed sessions does not open this one.
        XCTAssertEqual(
            box(try routed("open"), allOn).reason,
            "Replies to open sessions are off for this phone. You can switch them on in Herdall on studio-mac."
        )
        XCTAssertEqual(
            box(try routed("setup"), allOn).reason,
            "Claude is still open. Herdall on studio-mac can send your reply there once that is switched on."
        )
        XCTAssertEqual(
            box(try routed("setup"), allOn, nil).reason,
            "Claude is still open. Herdall can send your reply there once that is switched on."
        )
        XCTAssertEqual(
            box(try routed("setup"), openReplies).reason,
            "This session does not take messages yet. Reply in its window, or open it again once."
        )
        XCTAssertEqual(box(try routed("stopped"), openReplies).reason, "You stopped Claude. Type in its window to go on.")
        for route in ["terminal", "something-new"] {
            XCTAssertEqual(box(try routed(route), openReplies).reason, "Claude is still open. Reply in its window.")
        }

        XCTAssertEqual(
            box(try routed("open"), allOn, "studio-mac", .tr).reason,
            "Açık oturumlara yanıt bu telefon için kapalı. studio-mac üzerindeki Herdall'dan açabilirsin."
        )
        XCTAssertEqual(
            box(try routed("setup"), allOn, "studio-mac", .tr).reason,
            "Claude hâlâ açık. Bu özellik studio-mac üzerinde açılınca Herdall yanıtını oraya gönderebilir."
        )
        XCTAssertEqual(
            box(try routed("setup"), openReplies, nil, .tr).reason,
            "Bu oturum henüz mesaj almıyor. Penceresinden yanıtla ya da oturumu bir kez yeniden aç."
        )
        XCTAssertEqual(
            box(try routed("stopped"), openReplies, nil, .tr).reason,
            "Claude durduruldu. Devam etmek için penceresine yaz."
        )
        XCTAssertEqual(box(try routed("terminal"), openReplies, nil, .tr).reason, "Claude hâlâ açık. Penceresinden yanıtla.")
    }

    func testAClosedSessionContinuesInANewRunAlsoWhenItWentQuiet() throws {
        func box(_ session: SessionSnapshot, _ caps: HostCapabilities) -> MessageBox {
            session.messageBox(capabilities: caps, hostName: "studio-mac", nowMs: now)
        }
        for status in ["idle", "error", "stale", "ended"] {
            XCTAssertEqual(box(try routed("closed", status), allOn).kind, .reply)
        }
        XCTAssertEqual(
            box(try routed("closed"), HostCapabilities(canSteer: true)).reason,
            "Replies from this device are off. You can switch them on in Herdall on studio-mac."
        )
        XCTAssertEqual(
            box(try routed("closed", agent: "opencode"), openReplies).reason,
            "OpenCode cannot continue from here. Use it on studio-mac."
        )
    }

    func testAFinishedSessionWithARouteNeverOffersANote() throws {
        let onlyNotes = HostCapabilities(canSteer: true)
        for route in ["open", "setup", "stopped", "terminal", "closed", "something-new"] {
            for status in ["idle", "error", "stale", "ended"] {
                for (agent, caps) in [("claude", openReplies), ("opencode", openReplies), ("claude", onlyNotes), ("opencode", onlyNotes)] {
                    let box = try routed(route, status, agent: agent).messageBox(capabilities: caps, hostName: nil, nowMs: now)
                    XCTAssertNotEqual(box.kind, .runningNote)
                    XCTAssertNil(box.noteMode)
                }
            }
        }
        // An older daemon sends no route: nothing changes.
        XCTAssertEqual(try session("a", "stale").messageBox(capabilities: openReplies, hostName: nil, nowMs: now).kind, .runningNote)
        // The usage limit is the more useful thing to say.
        XCTAssertEqual(
            try session("a", "error", ["last_error": "Usage limit reached", "reply_route": "open"])
                .messageBox(capabilities: openReplies, hostName: nil, nowMs: now).reason,
            "Claude hit its usage limit. Continue with another agent."
        )
    }

    func testTheMacOffersItsOwnSwitchOnlyWhenThatIsAllThatIsMissing() throws {
        func box(_ route: String, isOn: Bool) throws -> MessageBox {
            let caps = HostCapabilities.local(
                gate: GateConfig(), steering: SteeringConfig(), handoff: HandoffConfig(openReplyEnabled: isOn), agent: .claude
            )
            return try routed(route).messageBox(capabilities: caps, hostName: nil, nowMs: now)
        }
        XCTAssertTrue(try box("setup", isOn: false).canTurnOnOpenReplies)
        XCTAssertEqual(
            try box("setup", isOn: false).reason,
            "Claude is still open. Herdall can send your reply there once that is switched on."
        )
        XCTAssertTrue(try box("open", isOn: false).canTurnOnOpenReplies)
        XCTAssertEqual(
            try box("open", isOn: false).reason, "Replies to open sessions are off. You can switch them on in Settings."
        )
        XCTAssertEqual(try box("open", isOn: true).kind, .reply)
        XCTAssertFalse(try box("setup", isOn: true).canTurnOnOpenReplies)
        for route in ["stopped", "terminal", "closed"] {
            XCTAssertFalse(try box(route, isOn: false).canTurnOnOpenReplies)
        }
        // A phone cannot switch it on.
        XCTAssertFalse(try routed("setup").messageBox(capabilities: allOn, hostName: "studio-mac", nowMs: now).canTurnOnOpenReplies)
    }

    func testMessageBoxWhileWaitingIsOnlyForASingleOpenQuestion() throws {
        func box(_ gate: [String: Any], _ caps: HostCapabilities? = nil) throws -> MessageBox {
            try asking(gate).messageBox(capabilities: caps ?? allOn, hostName: nil, nowMs: now)
        }
        let which: [String: Any] = ["question": "Which?", "options": [["label": "A"], ["label": "B"]]]
        let one = try box(gate("question", "x", questions: [which]))
        XCTAssertEqual(one.kind, .answer)
        XCTAssertEqual(one.placeholder, "Another answer")
        XCTAssertEqual(try box(gate("question", "x", questions: [["question": "Name?"]])).placeholder, "Your answer")
        XCTAssertEqual(
            try box(gate("question", "x", questions: [["question": "A?"], ["question": "B?"]])).reason,
            "Answer each question above."
        )
        XCTAssertEqual(
            try box(gate("question", "x", expiresAtMs: now - 1, questions: [which])).reason,
            "Not answered in time. Claude is still asking in the terminal."
        )
        let approval = try box(gate())
        XCTAssertEqual(approval.kind, .unavailable)
        XCTAssertEqual(approval.reason, "Answer the request first.")
        // A note stays possible from the menu.
        XCTAssertEqual(approval.noteMode, .whisper)
        XCTAssertNil(try box(gate(), HostCapabilities(canApprove: true)).noteMode)
    }

    // MARK: Limits and handoff

    private func quota(_ agent: AgentKind, _ windows: [(String, Int)], updatedMin: Int64 = 1) -> AgentQuota {
        AgentQuota(
            agent: agent,
            windows: windows.map { QuotaWindow(label: $0.0, remainingPct: $0.1, resetsAtMs: now + 60 * minute) },
            updatedAtMs: now - updatedMin * minute
        )
    }

    func testLimitsShowPercentLeftTightestFirst() {
        let limits = state([], quotas: [
            quota(.codex, [("7d", 71), ("5h", 82)]),
            quota(.gemini, []),
            quota(.claude, [("5h", 24), ("7d", 58)]),
        ]).limitSummaries(nowMs: now)
        XCTAssertEqual(limits.map(\.barLine), ["Claude 24% left", "Codex 82% left"])
        XCTAssertEqual(limits.map(\.isLow), [true, false])
        XCTAssertEqual(limits[1].shortBarLine, "Codex 82%")
        XCTAssertEqual(limits[0].resetsAtMs, now + 60 * minute)
        XCTAssertEqual(limits[1].windows.map(\.title), ["5-hour", "Weekly"])
        XCTAssertEqual(limits[0].accessibilityLabel, "Claude. 5-hour, 24% left. Weekly, 58% left")
        XCTAssertFalse(limits[0].isStale)
    }

    func testALowLongerWindowTakesOverAndEdgesHold() throws {
        func one(_ quota: AgentQuota) throws -> LimitSummary {
            try XCTUnwrap(state([], quotas: [quota]).limitSummaries(nowMs: now).first)
        }
        XCTAssertEqual(try one(quota(.claude, [("5h", 90), ("7d", 25)])).headline.title, "Weekly")
        XCTAssertEqual(try one(quota(.claude, [("5h", 90), ("7d", 26)])).headline.title, "5-hour")
        XCTAssertTrue(try one(quota(.claude, [("5h", 25)])).isLow)
        XCTAssertFalse(try one(quota(.claude, [("5h", 26)])).isLow)
        XCTAssertEqual(try one(quota(.claude, [("5h", 140)])).percentLeft, 100)
        let stale = try one(quota(.claude, [("5h", 40)], updatedMin: 120))
        XCTAssertTrue(stale.isStale)
        XCTAssertEqual(stale.staleText, "Updated 2h ago")
        let spend = AgentQuota(
            agent: .claude,
            windows: [QuotaWindow(label: "spend", remainingPct: 64, period: "fortnightly")],
            updatedAtMs: now
        )
        XCTAssertEqual(try one(spend).headline.title, "Spend limit")
        let old = quota(.claude, [("5h", 40)], updatedMin: 60 * 25)
        XCTAssertTrue(state([], quotas: [old]).limitSummaries(nowMs: now).isEmpty)
    }

    func testHandoffChoicesAgreeWithTheLimits() throws {
        let response = try JSONDecoder().decode(HandoffResponse.self, from: Data("""
        {"ok":true,"session_key":"a","source_agent":"opencode","source_still_running":false,
         "recommended_target":"codex","brief_markdown":"","candidates":[
          {"agent":"codex","display_name":"Codex CLI","binding_remaining_pct":71},
          {"agent":"claude","display_name":"Claude Code","binding_remaining_pct":24},
          {"agent":"gemini","display_name":"Gemini CLI"},
          {"agent":"grok","display_name":"Grok","exhausted":true}]}
        """.utf8))
        let mission = state([], quotas: [quota(.codex, [("5h", 82), ("7d", 71)])])
        let choices = mission.handoffChoices(response: response, nowMs: now)
        XCTAssertEqual(choices.map(\.limitLine), ["82% left", "24% left", "No limit data", "Limit reached"])
        XCTAssertEqual(choices.map(\.isRecommended), [true, false, false, false])
        XCTAssertEqual(choices.map(\.isLow), [false, true, false, true])
        XCTAssertEqual(choices[2].name, "Gemini")
        XCTAssertNil(choices[2].percentLeft)
        XCTAssertTrue(choices[3].isExhausted)
    }

    // MARK: Limit advice

    private func stopped(agent: String = "claude", autoResume: String? = nil) throws -> SessionSnapshot {
        var extra: [String: Any] = ["last_error": "Usage limit reached"]
        // Older than any notice stays on screen: the state still counts.
        if let autoResume { extra["quota_auto_resume"] = ["state": autoResume, "at_ms": now - 60 * minute] }
        return try session("a", "error", agent: agent, extra)
    }

    /// Windows as label, percent left and minutes until the reset.
    private func limits(_ windows: [(String, Int, Int64?)], agent: AgentKind = .claude) -> [AgentQuota] {
        [AgentQuota(
            agent: agent,
            windows: windows.map { window in
                QuotaWindow(label: window.0, remainingPct: window.1, resetsAtMs: window.2.map { now + $0 * minute })
            },
            updatedAtMs: now - 5 * minute
        )]
    }

    private func advice(_ kind: LimitAdviceKind, _ resetMin: Int64?) -> LimitAdvice {
        LimitAdvice(kind: kind, resetAtMs: resetMin.map { now + $0 * minute })
    }

    func testClaudeWaitsForAResetWithinADay() throws {
        let claude = try stopped()
        func got(_ windows: [(String, Int, Int64?)]) -> LimitAdvice? { claude.limitAdvice(quotas: limits(windows), nowMs: now) }
        XCTAssertEqual(got([("5h", 0, 120), ("7d", 58, 5000)]), advice(.wait, 120))
        XCTAssertEqual(got([("5h", 0, 24 * 60)]), advice(.wait, 24 * 60))
        XCTAssertEqual(got([("5h", 0, 24 * 60 + 1)]), advice(.handOff, 24 * 60 + 1))
        // The latest reset decides.
        XCTAssertEqual(got([("5h", 0, 60), ("7d", 0, 300)]), advice(.wait, 300))
        XCTAssertEqual(got([("5h", 0, 60), ("7d", 0, 3000)]), advice(.handOff, 3000))
        // No reset time, nothing exhausted, no data at all.
        XCTAssertEqual(got([("5h", 0, nil)]), advice(.handOff, nil))
        XCTAssertEqual(got([("5h", 3, 60)]), advice(.handOff, nil))
        XCTAssertEqual(claude.limitAdvice(quotas: [], nowMs: now), advice(.handOff, nil))
        XCTAssertEqual(claude.limitAdvice(quotas: limits([("5h", 0, 60)], agent: .codex), nowMs: now), advice(.handOff, nil))
    }

    func testTheAdviceHoldsForTenMinutesAfterTheReset() throws {
        let claude = try stopped()
        func got(_ windows: [(String, Int, Int64?)]) -> LimitAdvice? { claude.limitAdvice(quotas: limits(windows), nowMs: now) }
        XCTAssertEqual(got([("5h", 0, -5)]), advice(.wait, -5))
        XCTAssertEqual(got([("5h", 0, -10)]), advice(.wait, -10))
        XCTAssertEqual(got([("5h", 0, -11)]), advice(.handOff, nil))
        XCTAssertEqual(got([("5h", 0, -11), ("7d", 0, 90)]), advice(.wait, 90))
    }

    func testOnlyClaudeWithAutoResumeAndNoSpendLimitWaits() throws {
        let fiveHours = limits([("5h", 0, 120)])
        for state in ["disabled", "stale"] {
            XCTAssertEqual(try stopped(autoResume: state).limitAdvice(quotas: fiveHours, nowMs: now), advice(.handOff, 120), state)
        }
        for state in ["fired", "something_new"] {
            XCTAssertEqual(try stopped(autoResume: state).limitAdvice(quotas: fiveHours, nowMs: now), advice(.wait, 120), state)
        }
        let claude = try stopped()
        XCTAssertEqual(claude.limitAdvice(quotas: limits([("5h", 0, 60), ("spend", 0, 120)]), nowMs: now), advice(.handOff, 120))
        XCTAssertEqual(claude.limitAdvice(quotas: limits([("5h", 0, 60), ("spend", 0, nil)]), nowMs: now), advice(.handOff, 60))
        XCTAssertEqual(claude.limitAdvice(quotas: limits([("5h", 0, 60), ("spend", 40, 120)]), nowMs: now), advice(.wait, 60))
        XCTAssertEqual(
            try stopped(agent: "codex").limitAdvice(quotas: limits([("5h", 0, 120)], agent: .codex), nowMs: now), advice(.handOff, 120)
        )
        XCTAssertNil(try session("a", "error", ["last_error": "Build failed"]).limitAdvice(quotas: fiveHours, nowMs: now))
        XCTAssertNil(try session("a", "running").limitAdvice(quotas: fiveHours, nowMs: now))
    }

    func testLimitAdviceTexts() throws {
        let wait = advice(.wait, 120)
        XCTAssertEqual(
            wait.sentence(when: "at 16:40"),
            "The limit resets at 16:40. Claude usually continues by itself then if you leave it open."
        )
        XCTAssertEqual(
            wait.sentence(when: "16:40", locale: .tr),
            "Sınır 16:40 saatinde yenilenir. Açık bırakırsan Claude genellikle kendisi devam eder."
        )
        XCTAssertEqual(
            wait.handoffWarning(when: "at 16:40"),
            "Press Esc in Claude or close it first. Otherwise it continues at 16:40 and both agents change the same files."
        )
        XCTAssertEqual(
            wait.handoffWarning(when: "16:40", locale: .tr),
            "Önce Claude'da Esc'e bas ya da pencereyi kapat. Yoksa 16:40 saatinde kendisi devam eder ve iki ajan aynı dosyaları değiştirir."
        )
        let handOff = advice(.handOff, 3000)
        XCTAssertEqual(handOff.sentence(when: "Sunday at 09:00"), "The limit resets Sunday at 09:00.")
        XCTAssertEqual(handOff.sentence(when: "Pazar 09:00", locale: .tr), "Sınır Pazar 09:00 saatinde yenilenir.")
        XCTAssertNil(handOff.handoffWarning(when: "Sunday at 09:00"))
    }

    func testTheMessageBoxAgreesWithTheAdvice() throws {
        func reason(_ quotas: [AgentQuota], _ locale: HerdallLocale = .en) throws -> String? {
            try stopped().messageBox(capabilities: allOn, hostName: nil, nowMs: now, quotas: quotas, locale: locale).reason
        }
        let soon = limits([("5h", 0, 120)])
        XCTAssertEqual(try reason(soon), "Claude hit its usage limit.")
        XCTAssertEqual(try reason(soon, .tr), "Claude kullanım sınırına ulaştı.")
        XCTAssertEqual(try reason(limits([("7d", 0, 3000)])), "Claude hit its usage limit. Continue with another agent.")
        XCTAssertEqual(try reason([]), "Claude hit its usage limit. Continue with another agent.")
    }

    func testTheSameAgentIsANewSession() throws {
        func choices(_ agents: [String], recommended: String, _ locale: HerdallLocale = .en) throws -> [HandoffChoice] {
            let response = try JSONDecoder().decode(HandoffResponse.self, from: JSONSerialization.data(withJSONObject: [
                "ok": true, "session_key": "a", "source_agent": "claude", "source_still_running": false,
                "recommended_target": recommended, "brief_markdown": "",
                "candidates": agents.map { ["agent": $0, "display_name": $0] },
            ] as [String: Any]))
            return state([]).handoffChoices(response: response, nowMs: now, locale: locale)
        }
        let list = try choices(["claude", "codex"], recommended: "claude")
        XCTAssertEqual(list.map(\.name), ["New Claude session", "Codex"])
        XCTAssertEqual(list.map(\.isSameAgent), [true, false])
        XCTAssertEqual(list.map(\.isRecommended), [true, false])
        XCTAssertEqual(list.map(\.actionTitle), ["Continue in a new session", "Hand off to Codex"])
        let turkish = try choices(["claude", "codex"], recommended: "claude", .tr)
        XCTAssertEqual(turkish.map(\.name), ["Yeni Claude oturumu", "Codex"])
        XCTAssertEqual(turkish.map { $0.actionTitle(locale: .tr) }, ["Yeni oturumda sürdür", "Codex ajanına devret"])
        // An older daemon leaves the source agent out.
        let old = try choices(["codex", "gemini"], recommended: "codex")
        XCTAssertEqual(old.map(\.name), ["Codex", "Gemini"])
        XCTAssertFalse(old.contains(where: \.isSameAgent))
    }

    // MARK: Turkish and unknown values

    func testTurkishTextsMatchTheSharedCore() throws {
        XCTAssertEqual(
            InboxSection.allCases.map { $0.title(locale: .tr) },
            ["Seni bekliyor", "Başarısız", "Bitti", "Çalışıyor", "Daha önce"]
        )
        let edit = try asking(gate("file_edit", "Edit", path: "src/routes/login.ts", tool: "Edit"))
        XCTAssertEqual(edit.inboxLine(locale: .tr), "src/routes/login.ts dosyasını düzenlemek istiyor")
        XCTAssertEqual(try asking(gate()).inboxLine(locale: .tr), "Çalıştırmak istiyor: npm test")
        XCTAssertEqual(edit.inboxRow(seenOutcomes: [:], nowMs: now, locale: .tr).timeLabel, "1 dk")
        XCTAssertEqual(InboxFormat.timeLabel(sinceMs: now, nowMs: now, locale: .tr), "şimdi")
        XCTAssertEqual(InboxFormat.timeLabel(sinceMs: now - 120 * minute, nowMs: now, locale: .tr), "2 sa")
        XCTAssertEqual(InboxFormat.timeLabel(sinceMs: now - 72 * 60 * minute, nowMs: now, locale: .tr), "3 g")
        XCTAssertEqual(
            edit.detailStatusLine(hostName: "studio-mac", nowMs: now, locale: .tr),
            "Claude, studio-mac · 1 dakikadır bekliyor"
        )
        let late = try asking(gate(expiresAtMs: now - 1))
        func sentence(_ session: SessionSnapshot, _ caps: HostCapabilities, _ host: String?) -> String? {
            session.answerState(capabilities: caps, hostName: host, nowMs: now, locale: .tr)?.sentence
        }
        XCTAssertEqual(
            sentence(late, allOn, "studio-mac"),
            "Zamanında cevaplanmadı. Claude hâlâ studio-mac üzerindeki terminalde cevap bekliyor."
        )
        XCTAssertEqual(
            sentence(late, allOn, "Herdall Host"),
            "Zamanında cevaplanmadı. Claude hâlâ bilgisayarındaki terminalde cevap bekliyor."
        )
        XCTAssertEqual(
            sentence(try asking(gate()), allOff, "studio-mac"),
            "Bu cihazdan cevaplama kapalı. studio-mac üzerindeki Herdall'dan açabilirsin."
        )
        XCTAssertEqual(
            sentence(try asking(nil, agent: "grok", surface: "ide"), allOn, "studio-mac"),
            "Cursor studio-mac üzerinde kendi penceresinde cevap bekliyor."
        )
        let answered = try asking(nil, ["last_gate_fallback": ["gate_id": "g", "reason": "answered_on_host", "at_ms": now]])
        XCTAssertEqual(sentence(answered, allOn, "studio-mac"), "studio-mac üzerinde cevaplandı.")
        XCTAssertEqual(sentence(answered, allOn, "This Mac"), "Bilgisayarında cevaplandı.")
        XCTAssertEqual(sentence(answered, allOn, nil), "Terminalde cevaplandı.")

        let limit = try XCTUnwrap(quota(.claude, [("5h", 24), ("7d", 58)]).limitSummary(nowMs: now, locale: .tr))
        XCTAssertEqual(limit.barLine, "Claude %24 kaldı")
        XCTAssertEqual(limit.windows.map(\.title), ["5 saatlik", "Haftalık"])
        XCTAssertEqual(
            try session("a", "running", agent: "codex")
                .messageBox(capabilities: allOn, hostName: nil, nowMs: now, locale: .tr).placeholder,
            "Sonraki adım için not yaz"
        )
        XCTAssertEqual(
            try session("a", "running", ["digest": ["phase": "editing", "headline": "Editing login.ts"]]).inboxLine(locale: .tr),
            "login.ts düzenleniyor"
        )
    }

    // MARK: Kept open and history

    func testOldNewsOfAnOpenWindowIsEarlierHoweverItEnded() throws {
        let kept: [String: Any] = ["kept_open": true]
        let failed = try session("err", "error", ["last_error": "Boom"].merging(kept) { $1 })
        let mission = state([
            try session("done", "idle", ["last_outcome_preview": "All good"].merging(kept) { $1 }),
            failed,
            try session("wait", "waiting_input", waiting(1).merging(kept) { $1 }),
        ])
        let groups = mission.inboxSections(seenOutcomes: [:], nowMs: now)
        XCTAssertEqual(groups.map(\.section), [.needsYou, .earlier])
        XCTAssertEqual(Set(keys(groups[1])), ["done", "err"])
        XCTAssertFalse(groups[1].rows.contains(where: \.isUnread))
        XCTAssertEqual(mission.unseenFailureCount(seenOutcomes: [:]), 0)
        // The page of the session still says how it ended.
        let fresh = try session("err", "error", ["last_error": "Boom"])
        XCTAssertEqual(
            failed.detailStatusLine(hostName: "studio-mac", nowMs: now),
            fresh.detailStatusLine(hostName: "studio-mac", nowMs: now)
        )
        XCTAssertEqual(failed.pageSection(seenOutcomes: [:]), .failed)
        // Coming back into the list is no news either.
        var tracker = AlertTracker()
        _ = tracker.alerts(for: [:], preferences: AlertPreferences())
        XCTAssertTrue(tracker.alerts(for: ["err": failed], preferences: AlertPreferences()).isEmpty)
        XCTAssertEqual(tracker.alerts(for: ["new": try session("new", "error")], preferences: AlertPreferences()).count, 1)
    }

    func testANewHistoryPageStartsOverWithoutLosingAnOpenSession() throws {
        func ended(_ key: String, _ ageMin: Int64) throws -> SessionSnapshot { try session(key, "ended", ageMin: ageMin) }
        func keys(_ history: HistoryState) -> [String] { history.sessions.map(\.sessionKey) }
        let first = HistoryState().withPage(HistoryResponse(sessions: [try ended("a", 1), try ended("b", 2)], hasMore: true), older: false)
        XCTAssertEqual(keys(first), ["a", "b"])
        XCTAssertTrue(first.hasMore && first.isLoaded)
        let all = first.withPage(HistoryResponse(sessions: [try ended("b", 2), try ended("c", 3)]), older: true)
        XCTAssertEqual(keys(all), ["a", "b", "c"])
        XCTAssertFalse(all.hasMore)
        // One may have come in behind the first page: it is asked for again.
        let again = all.withPage(HistoryResponse(sessions: [try ended("new", 0), try ended("a", 1)], hasMore: true), older: false)
        XCTAssertEqual(keys(again), ["new", "a"])
        XCTAssertTrue(again.hasMore)
        XCTAssertEqual(again.session("c")?.sessionKey, "c")
        XCTAssertTrue(again.withPage(HistoryResponse(), older: false).sessions.isEmpty)
    }

    func testTheDaemonIsToldThatOldNewsIsUnderstood() {
        XCTAssertEqual(LocalHerdallClient.streamPath(detailSession: nil), "/v1/a2ui/stream?include_ended=false&kept_open=true")
        XCTAssertTrue(LocalHerdallClient.streamPath(detailSession: "claude:1").hasSuffix("&kept_open=true&detail_session=claude:1"))
    }

    func testTheHistoryFollowsASessionThatWasBackInTheList() throws {
        let history = HistoryState(sessions: [
            try session("other", "ended", ageMin: 60, ["last_outcome_preview": "Other"]),
            try session("again", "ended", ageMin: 90, ["last_outcome_preview": "Before"]),
        ])
        let live = try session("again", "idle", ageMin: 1, ["last_outcome_preview": "After"])
        let next = history.following(["again": live, "new": try session("new", "idle")])
        XCTAssertEqual(next.sessions.map(\.sessionKey), ["again", "other"])
        XCTAssertEqual(next.session("again")?.lastOutcomePreview, "After")
        XCTAssertEqual(next.session("again")?.keptOpen, true)
        XCTAssertEqual(history.following([:]), history)
    }

    func testHistoryRowsLeaveOutWhatIsBackInTheList() throws {
        let history = HistoryState(sessions: [
            try session("back", "idle", ["last_outcome_preview": "All good"]),
            try session("gone", "ended", ageMin: 3 * 24 * 60, ["last_outcome_preview": "Shipped"]),
        ])
        let rows = history.rows(listed: ["back"], nowMs: now)
        XCTAssertEqual(rows.map { [$0.sessionKey, $0.timeLabel, $0.line] }, [["gone", "3d", "Shipped"]])
        XCTAssertFalse(rows[0].isUnread)
        XCTAssertEqual(history.session("back")?.sessionKey, "back")
        XCTAssertNil(history.session("other"))
    }
}
