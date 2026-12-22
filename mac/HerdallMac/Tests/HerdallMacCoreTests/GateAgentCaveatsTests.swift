@testable import HerdallMacCore
import XCTest

/// The one-line caveat under each gate agent toggle. Every string states only behavior verified
/// against the agent (spikes 0.1-0.6 and the agents' sources); see `GateAgentCaveats.swift`.
final class GateAgentCaveatsTests: XCTestCase {
    func testCodexWaitsAndEscCancelsTheTurn() {
        XCTAssertEqual(
            gateAgentCaveat(.codex),
            "Codex waits for your answer. Esc in the terminal cancels the turn."
        )
    }

    func testGeminiAllowMayStillAskAndDenyBlocks() {
        XCTAssertEqual(
            gateAgentCaveat(.gemini),
            "After Allow, Gemini may still ask in the terminal. Deny blocks the tool."
        )
    }

    func testGrokAndCursorAllowOnlyMeansNotBlocked() {
        XCTAssertEqual(
            gateAgentCaveat(.grok),
            "Allow means not blocked: Grok Build or Cursor may still ask. Deny blocks the tool."
        )
    }

    func testOpenCodeCanBeAnsweredInEitherPlace() {
        XCTAssertEqual(gateAgentCaveat(.opencode), "You can answer here or in OpenCode.")
    }

    func testClaudeNeedsNoCaveat() {
        XCTAssertNil(gateAgentCaveat(.claude))
    }

    func testAgentsWithoutAGateHaveNoCaveat() {
        for agent in [AgentKind.antigravity, .cline, .windsurf, .custom] {
            XCTAssertNil(gateAgentCaveat(agent), "\(agent) is not offered as a gate agent")
        }
    }

    func testEveryOfferedGateAgentExceptClaudeHasOneSentenceCaseLine() {
        for agent in GateConfig.gateCapableAgents where agent != .claude {
            let caveat = try? XCTUnwrap(gateAgentCaveat(agent), "\(agent) needs a caveat")
            guard let caveat else { continue }
            XCTAssertFalse(caveat.contains("\n"), "\(agent) caveat must be one line")
            XCTAssertTrue(caveat.hasSuffix("."), "\(agent) caveat ends with a period")
            XCTAssertEqual(caveat.first.map { $0.isUppercase }, true)
            XCTAssertLessThanOrEqual(caveat.count, 90, "\(agent) caveat stays short")
        }
    }
}
