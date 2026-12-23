@testable import HerdallMacCore
import XCTest

final class SessionTextsTests: XCTestCase {
    private let now: Int64 = 1_800_000_000_000

    private func session(_ key: String, _ status: String, _ extra: [String: Any] = [:]) throws -> SessionSnapshot {
        var json: [String: Any] = [
            "session_key": key, "agent": "claude", "surface": "cli", "project_name": "api-gateway",
            "status": status, "agent_title": "Title \(key)", "last_event_at_ms": now, "status_changed_at_ms": now,
        ]
        json.merge(extra) { $1 }
        return try JSONDecoder().decode(SessionSnapshot.self, from: JSONSerialization.data(withJSONObject: json))
    }

    private func state(_ sessions: [SessionSnapshot]) -> MissionControlState {
        var state = MissionControlState()
        state.sessions = Dictionary(uniqueKeysWithValues: sessions.map { ($0.sessionKey, $0) })
        state.order = sessions.map(\.sessionKey)
        return state
    }

    func testDiffKeepsEveryCodeLineAndDropsFileHeaders() {
        let diff = "--- a/x.sql\n+++ b/x.sql\n@@ -1,2 +1,2 @@\n SELECT 1;\n--- old comment\n+-- new comment\n\\ No newline at end of file\n"
        XCTAssertEqual(DiffLine.parse(diff), [
            DiffLine(kind: .hunk, text: "@@ -1,2 +1,2 @@"),
            DiffLine(kind: .context, text: "SELECT 1;"),
            // A removed SQL comment looks like a file header and must still be shown.
            DiffLine(kind: .removed, text: "-- old comment"),
            DiffLine(kind: .added, text: "-- new comment"),
        ])
        XCTAssertEqual(DiffLine.parse("-a\n+b").map(\.kind), [.removed, .added])
    }

    func testQuestionDraft() {
        let one = GateQuestionItem(question: "Format?", options: [.init(label: "ISO"), .init(label: "Local")])
        let many = GateQuestionItem(question: "Columns?", multiSelect: true, options: [.init(label: "A"), .init(label: "B")])
        var draft = QuestionDraft()
        draft.toggle("ISO", in: one)
        draft.toggle("Local", in: one)
        draft.toggle("B", in: many)
        draft.toggle("A", in: many)
        XCTAssertEqual(draft.answers(for: [one, many]), ["Format?": "Local", "Columns?": "A, B"])
        XCTAssertTrue(draft.isComplete(for: [one, many]))
        draft.type(" RFC 3339 ", in: one)
        XCTAssertEqual(draft.answers(for: [one])["Format?"], "RFC 3339")
        draft.type("  ", in: one)
        XCTAssertFalse(draft.isComplete(for: [one, many]))
    }

    func testFailureMarkGoesAwayOnceOpenedAndComesBackForANewOne() throws {
        let mission = state([try session("a", "error"), try session("b", "error", ["muted": true])])
        XCTAssertEqual(mission.unseenFailureCount(seenOutcomes: [:]), 1)
        XCTAssertEqual(mission.unseenFailureCount(seenOutcomes: ["a": now]), 0)
        XCTAssertEqual(mission.unseenFailureCount(seenOutcomes: ["a": now - 1]), 1)
    }

    func testShortcutTarget() throws {
        let waiting = try session("w", "waiting_input", ["muted": true])
        let running = try session("r", "running")
        let failed = try session("f", "error")
        XCTAssertEqual(state([running, failed, waiting]).mostUrgentSession(seenOutcomes: [:], nowMs: now)?.sessionKey, "f")
        XCTAssertEqual(state([waiting]).mostUrgentSession(seenOutcomes: [:], nowMs: now)?.sessionKey, "w")
        XCTAssertNil(state([]).mostUrgentSession(seenOutcomes: [:], nowMs: now))
    }

    func testProjectGroupsFollowTheMostUrgentRowAndKeepWorktreesTogether() throws {
        let sections = state([
            try session("1", "running", ["project_name": "docs", "repo_root": "/code/docs"]),
            try session("2", "waiting_input", ["project_name": "api", "repo_root": "/code/api"]),
            try session("3", "running", ["project_name": "docs-fix", "repo_root": "/code/docs"]),
        ]).inboxSections(seenOutcomes: [:], nowMs: now)
        let groups = ProjectGroup.groups(from: sections)
        XCTAssertEqual(groups.map(\.title), ["api", "docs"])
        XCTAssertEqual(groups.last?.rows.count, 2)
        XCTAssertTrue(groups[0].rows[0].matches("API title"))
        XCTAssertFalse(groups[0].rows[0].matches("api docs"))
    }

    func testFailureSentence() throws {
        let failed = try session("a", "error", ["files_touched": ["src/a.ts", "src/b.ts"]])
        func choice(_ agent: AgentKind, _ left: Int?, recommended: Bool = false) -> HandoffChoice {
            HandoffChoice(agent: agent, name: agent.plainName, percentLeft: left, limitLine: "", isLow: false, isExhausted: left == 0, isRecommended: recommended)
        }
        XCTAssertEqual(failed.failureSentence(choices: []), "It stopped with 2 files changed.")
        XCTAssertEqual(
            failed.failureSentence(choices: [choice(.codex, 82, recommended: true), choice(.gemini, 40)]),
            "It stopped with 2 files changed. Codex has the most room left, 82%."
        )
        XCTAssertEqual(
            failed.failureSentence(choices: [choice(.codex, 40, recommended: true), choice(.gemini, 82)]),
            "It stopped with 2 files changed. Codex has 40% left."
        )
    }
}
