import HerdallMacCore
import SwiftUI

struct AgentsSettings: View {
    @Environment(MacAppModel.self) private var model

    var body: some View {
        SettingsForm {
            Section {
                AgentTickList(ticked: hooked) { agent, on in
                    // The daemon removes its hook from every agent left out, so the whole list goes along.
                    var next = hooked
                    if on { next.insert(agent) } else { next.remove(agent) }
                    Task { await model.syncHooks(enabledAgents: next.sorted { $0.rawValue < $1.rawValue }) }
                }
            } header: {
                SettingsHeader(note: "Herdall adds its own hook to the agents you tick and backs up any file it changes. Restart sessions that are already open.")
            }
            CloudSection()
            Section {
                ForEach(GateConfig.gateCapableAgents, id: \.self) { agent in
                    Toggle(isOn: .remote(
                        model.access.gate.enabled && model.access.gate.enabledAgents.contains(agent),
                        set: { await model.setAnswering(agent, on: $0) }
                    )) {
                        Text(agent == .grok ? "Cursor and Grok Build" : agent.plainName)
                        if let caveat = gateAgentCaveat(agent) { Text(caveat).foregroundStyle(Theme.quiet) }
                    }
                }
            } header: {
                SettingsHeader("Answer from Herdall", note: "Off: the agent asks only in its own window. Phones that can answer use the same list.")
            }
        }
    }

    private var hooked: Set<AgentKind> {
        Set(model.setupStatus?.agents.filter(\.hooksInstalled).map(\.agent) ?? [])
    }
}

/// Every agent Herdall knows, with one honest note each. Also used by the setup window.
struct AgentTickList: View {
    let ticked: Set<AgentKind>
    let set: (AgentKind, Bool) -> Void
    @Environment(MacAppModel.self) private var model

    var body: some View {
        let agents = (model.setupStatus?.agents ?? []).sorted { rank($0) < rank($1) }
        if agents.isEmpty {
            Text("Looking for agents").foregroundStyle(Theme.quiet)
        }
        ForEach(agents) { status in
            let note = note(for: status)
            HStack(spacing: 8) {
                // The form would put the box behind the name.
                Toggle(status.fullName, isOn: Binding(
                    get: { ticked.contains(status.agent) }, set: { set(status.agent, $0) }
                ))
                .toggleStyle(.checkbox)
                .labelsHidden()
                .accessibilityHint(note.text)
                Text(status.fullName).accessibilityHidden(true)
                Spacer(minLength: 8)
                Text(note.text)
                    .foregroundStyle(note.isWarning ? Theme.warningText : Theme.quiet)
                    .accessibilityHidden(true)
            }
            .help(status.configPaths.map(tildePath).joined(separator: "\n"))
        }
    }

    private func rank(_ status: AgentSetupStatus) -> Int {
        let order: [AgentKind] = [.claude, .codex, .gemini, .grok, .opencode, .antigravity, .cline, .windsurf]
        return (status.detected || status.hooksInstalled ? 0 : 100) + (order.firstIndex(of: status.agent) ?? 50)
    }

    private func note(for status: AgentSetupStatus) -> (text: String, isWarning: Bool) {
        if !status.detected, !status.hooksInstalled { return ("Not found on this Mac", false) }
        if status.hooksInstalled, let hint = model.setupHint(for: status) { return (hint, true) }
        switch status.agent {
        case .claude, .opencode, .codex: return ("Answers work here", false)
        case .gemini, .grok: return ("May ask again after you allow", false)
        default: return ("Watch only", false)
        }
    }
}

extension AgentSetupStatus {
    var fullName: String {
        switch agent {
        case .claude: return "Claude Code"
        case .grok: return "Cursor and Grok Build"
        default: return displayName
        }
    }
}

/// A section's title with one line that explains it. Above the rows, where it is read first.
struct SettingsHeader: View {
    var title: String?
    let note: String

    init(_ title: String? = nil, note: String) {
        self.title = title
        self.note = note
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            if let title { Text(title) }
            Text(note)
                .font(.callout.weight(.regular))
                .foregroundStyle(Theme.quiet)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}
