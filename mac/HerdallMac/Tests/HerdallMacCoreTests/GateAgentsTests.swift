@testable import HerdallMacCore
import XCTest

/// Mirrors the daemon's `gate::is_passive_only_agent`: Antigravity and Cline answer approvals in
/// their own app, so the Mac must never offer them as gate agents or count them as active.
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

    func testActiveGateAgentsIgnoresAStaleClineEntry() throws {
        // A gate.json written before Cline became passive (the daemon strips it on load, but an
        // older daemon may still report it).
        let raw = """
        {"enabled":true,"allow_local_mac":true,"allow_remote_lan":false,"allow_remote_relay":false,"timeout_sec":60,"approved_device_ids":[],"enabled_agents":["claude","cline","antigravity","codex"]}
        """
        let cfg = try JSONDecoder().decode(GateConfig.self, from: Data(raw.utf8))
        XCTAssertEqual(cfg.enabledAgents, [.claude, .cline, .antigravity, .codex])
        XCTAssertEqual(cfg.activeGateAgents, [.claude, .codex])
    }
}
