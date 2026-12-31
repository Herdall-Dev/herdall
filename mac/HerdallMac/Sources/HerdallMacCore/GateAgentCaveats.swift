// One-line caveat shown under each gate agent toggle in Settings. Each agent's gate means
// something different, so every string states only behavior verified against that agent:
// - Codex: the PermissionRequest hook runs before Codex's own prompt and Codex waits idle behind
//   it; Esc kills the hook and ends the turn (spike 0.1 (b), Codex 0.179.0).
// - Gemini: from 0.36 BeforeTool runs before policy and `allow` does not skip Gemini's own
//   prompt (up to 0.35 the terminal asks first); `deny` blocks the tool (GM5, GM3).
// - Grok (Cursor IDE, cursor-agent, Grok desktop, Grok Build TUI): Allow only means "not
//   blocked". cursor-agent continues to its own approval (spike 0.4'), and the Grok Build TUI
//   still runs its permission flow after a hook Allow (grok-build 1.0.45 `tool_calls.rs`).
//   The combined deny document blocks in both (spikes 0.3, 0.4').
// - OpenCode: the plugin gate does not block OpenCode's own prompt, and an answer given in
//   OpenCode clears the card here (spike 0.6, E2).
// - Claude needs none; passive-only agents (Antigravity, Cline) are never offered as gate agents.

/// The caveat under `agent`'s gate toggle, or `nil` when none applies.
public func gateAgentCaveat(_ agent: AgentKind) -> String? {
    switch agent {
    case .codex:
        return "Codex waits for your answer. Esc in the terminal cancels the turn."
    case .gemini:
        return "After Allow, Gemini may still ask in the terminal. Deny blocks the tool."
    case .grok:
        return "Allow means not blocked: Grok Build or Cursor may still ask. Deny blocks the tool."
    case .opencode:
        return "You can answer here or in OpenCode."
    case .claude, .antigravity, .cline, .windsurf, .devin, .custom:
        return nil
    }
}
