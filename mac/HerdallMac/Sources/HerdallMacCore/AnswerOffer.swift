import Foundation

// "You can answer Claude from here": when the Mac offers it, what it says and the one call behind it.

/// The honest offer for one agent. `nil` when the agent never takes answers from Herdall.
public struct AnswerOffer: Equatable, Sendable {
    public let agent: AgentKind
    public let agentName: String
    public let text: String
    /// What the user still has to do in the agent after switching it on.
    public let nextStep: String?

    /// `agentName` is the name the session shows, because Cursor and Grok share one agent kind.
    public init?(agent: AgentKind, agentName: String) {
        guard GateConfig.gateCapableAgents.contains(agent) else { return nil }
        self.agent = agent
        self.agentName = agentName
        let lead = "You can answer \(agentName) from here."
        switch agent {
        case .claude, .opencode:
            text = "\(lead) Its own prompt stays open too, so use whichever is closer."
            nextStep = nil
        case .codex:
            // Codex runs the hook before its own prompt and waits idle behind it.
            text = "\(lead) While it waits for you here, it does not ask in the terminal. Esc there cancels the turn."
            nextStep = "Type /hooks in Codex and trust Herdall. Until then it asks in the terminal."
        default:
            text = "\(lead) After you allow something, \(agentName) may still ask in its own window. Deny always stops it."
            nextStep = nil
        }
    }
}

public enum AnswerSetup {
    /// `POST /v1/admin/gate` for "Turn on answering" on this Mac, for one agent.
    ///
    /// While the gate is off, nothing in it has an effect. Switching it on would wake the default
    /// agent list and every phone that is still listed, so both are named explicitly. While it is
    /// on, other agents and phones keep exactly what they have.
    public static func turnOn(_ agent: AgentKind, gate: GateConfig) -> GatePatch {
        guard gate.enabled else {
            return GatePatch(
                enabled: true,
                allowLocalMac: true,
                allowRemoteLan: false,
                allowRemoteRelay: false,
                enabledAgents: [agent]
            )
        }
        return GatePatch(enabled: true, allowLocalMac: true, addAgent: agent)
    }

    /// The daemon drops agents it never gates, so the answer decides, not the request.
    public static func isOn(_ agent: AgentKind, gate: GateConfig) -> Bool {
        gate.enabled && gate.allowLocalMac && gate.enabledAgents.contains(agent)
    }

    /// `POST /v1/admin/steering` for notes and pausing from this Mac. Same waking rule as the gate.
    public static func turnOnNotes(steering: SteeringConfig) -> SteeringPatch {
        steering.enabled
            ? SteeringPatch(enabled: true, allowLocalMac: true)
            : SteeringPatch(enabled: true, allowLocalMac: true, allowRemoteLan: false, allowRemoteRelay: false)
    }

    /// `POST /v1/admin/handoff-config` for replies to open sessions from this Mac. Same waking rule.
    public static func turnOnOpenReplies(handoff: HandoffConfig) -> HandoffPatch {
        HandoffPatch(openReplyEnabled: true, allowRemoteOpenReply: handoff.openReplyEnabled ? nil : false)
    }
}

/// Words for the daemon's 30 minute rule ("Edit src/routes/*", "npm test*").
public func allowRuleLabel(_ pattern: String) -> String {
    let clean = pattern.trimmingCharacters(in: .whitespacesAndNewlines)
    if clean.hasPrefix("Edit ") {
        let target = clean.dropFirst(5).trimmingCharacters(in: .whitespaces)
        return target.hasSuffix("/*")
            ? "Allow edits in \(target.dropLast(2)) for 30 min"
            : "Allow edits to \(target) for 30 min"
    }
    return clean.hasSuffix("*")
        ? "Allow commands that start with \(clean.dropLast()) for 30 min"
        : "Allow \(clean) for 30 min"
}
