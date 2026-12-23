@testable import HerdallMacCore
import XCTest

/// Mirrors the daemon's `gate::is_passive_only_agent`: Antigravity and Cline answer approvals in
/// their own app, so the Mac must never offer them as gate agents.
final class GateAgentsTests: XCTestCase {
    func testPassiveOnlyAgentsAreAntigravityAndCline() {
        XCTAssertTrue(GateConfig.isPassiveOnlyAgent(.antigravity))
        XCTAssertTrue(GateConfig.isPassiveOnlyAgent(.cline))
        for agent in [AgentKind.claude, .codex, .opencode, .gemini, .grok] {
            XCTAssertFalse(GateConfig.isPassiveOnlyAgent(agent), "\(agent) should be gate-capable")
        }
    }

    func testGateCapableAgentsNeverOfferPassiveAgents() {
        XCTAssertEqual(GateConfig.gateCapableAgents, [.claude, .codex, .opencode, .gemini, .grok])
        XCTAssertFalse(GateConfig.gateCapableAgents.contains(.cline))
        XCTAssertFalse(GateConfig.gateCapableAgents.contains(.antigravity))
    }
}
