@testable import HerdallMacCore
import XCTest

/// Text meant for one request must never answer the next, and an error stays with the moment it is about.
@MainActor
final class SessionDraftTests: XCTestCase {
    func testAnswerNeverReachesTheNextQuestion() {
        let draft = SessionDraft()
        draft.bind(to: "gate-1")
        draft[.answer] = "Use ISO dates"
        draft.isDenying = true
        draft.denyReason = "Too broad"
        draft.isConfirmingRisk = true
        draft.allowForAWhile = true

        draft.bind(to: "gate-1")
        XCTAssertEqual(draft[.answer], "Use ISO dates", "the same request keeps what was typed")

        draft.bind(to: "gate-2")
        XCTAssertEqual(draft[.answer], "")
        XCTAssertFalse(draft.isDenying)
        XCTAssertEqual(draft.denyReason, "")
        XCTAssertFalse(draft.isConfirmingRisk)
        XCTAssertFalse(draft.allowForAWhile)
        XCTAssertEqual(draft.question, QuestionDraft())
    }

    func testClickRightAfterTheRequestChangedIsNotAnAnswer() {
        let draft = SessionDraft()
        let start = ContinuousClock.now
        draft.bind(to: "gate-1", at: start)
        XCTAssertFalse(draft.isSettled(on: "gate-1", at: start + .milliseconds(499)))
        XCTAssertTrue(draft.isSettled(on: "gate-1", at: start + .milliseconds(500)))

        draft.bind(to: "gate-2", at: start + .seconds(9))
        XCTAssertFalse(draft.isSettled(on: "gate-1", at: start + .seconds(20)), "the old request is gone")
        XCTAssertFalse(draft.isSettled(on: "gate-2", at: start + .seconds(9.1)))
        draft.bind(to: "gate-2", at: start + .seconds(9.4))
        XCTAssertTrue(draft.isSettled(on: "gate-2", at: start + .seconds(9.5)), "drawing again does not restart the wait")
    }

    func testNoteIsKeptApartFromAnswersAndOutlivesTheTurn() {
        let draft = SessionDraft()
        draft[.runningNote] = "Also check the tests"
        draft.bind(to: "gate-1")
        XCTAssertEqual(draft[.answer], "", "a note must not show up as an answer")
        draft[.answer] = "Yes"
        draft.bind(to: nil)
        XCTAssertEqual(draft[.reply], "Also check the tests")
        XCTAssertEqual(draft[.answer], "")
    }

    func testClearLeavesNewerTextAlone() {
        let draft = SessionDraft()
        draft[.runningNote] = "  first note \n"
        draft.clear(.runningNote, sent: "first note")
        XCTAssertEqual(draft[.runningNote], "")

        draft[.runningNote] = "second note"
        draft.clear(.runningNote, sent: "first note")
        XCTAssertEqual(draft[.runningNote], "second note")
    }

    func testProblemBelongsToItsMoment() throws {
        let first = try session("waiting_input", gate: "gate-1")
        let problem = try XCTUnwrap(SessionProgress.problem("No longer open.", about: "gate-1", in: first))
        XCTAssertTrue(problem.isCurrent(for: first))
        XCTAssertFalse(problem.isCurrent(for: try session("waiting_input", gate: "gate-2")))
        XCTAssertFalse(problem.isCurrent(for: try session("running")))

        XCTAssertNil(SessionProgress.problem("x", about: "gate-1", in: nil))
        XCTAssertNil(SessionProgress.problem("x", about: "gate-1", in: try session("waiting_input", gate: "gate-2")))
        // The request is gone and nothing took its place: the answer came too late, and that is worth saying.
        XCTAssertNotNil(SessionProgress.problem("x", about: "gate-1", in: try session("running")))

        XCTAssertTrue(SessionProgress.sending.isCurrent(for: first))
        XCTAssertTrue(SessionProgress.note("Claude continued.").isCurrent(for: first))
    }

    private func session(_ status: String, gate: String? = nil) throws -> SessionSnapshot {
        var json: [String: Any] = [
            "session_key": "a", "agent": "claude", "surface": "cli", "project_name": "api-gateway", "status": status,
        ]
        if let gate {
            json["waiting"] = [
                "reason": "permission",
                "gate": [
                    "gate_id": gate, "action_kind": "command", "tool_name": "Bash", "payload_preview": "npm test",
                    "payload_digest": "d", "risk": "normal", "expires_at_ms": 60_000, "remote_allowed": true,
                ] as [String: Any],
            ] as [String: Any]
        }
        let snapshot = try JSONDecoder().decode(SessionSnapshot.self, from: JSONSerialization.data(withJSONObject: json))
        XCTAssertEqual(snapshot.moment.gateId, gate)
        return snapshot
    }
}
