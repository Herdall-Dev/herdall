import HerdallMacCore
import SwiftUI

/// No session has shown up yet: what to do, and whether each agent is ready.
struct FirstRunView: View {
    @Environment(MacAppModel.self) private var model

    var body: some View {
        let agents = model.setupStatus?.agents.filter { $0.detected || $0.hooksInstalled } ?? []
        VStack(alignment: .leading, spacing: 12) {
            VStack(alignment: .leading, spacing: 3) {
                Text("Start an agent the way you always do.").font(.headline)
                Text("It shows up here. Restart any session that is already open.")
                    .fixedSize(horizontal: false, vertical: true)
            }
            if !agents.isEmpty {
                VStack(spacing: 9) { ForEach(agents) { AgentReadyRow(status: $0) } }
            }
            HStack(spacing: 8) {
                if model.pairedDevices.isEmpty {
                    Button("Pair a phone") {
                        model.settingsTab = .phones
                        model.isPairing = true
                        model.openWindowById?(.settings)
                    }
                }
                if agents.contains(where: { !$0.hooksInstalled }) || agents.isEmpty {
                    Button("Set up agents") { model.openWindowById?(.setup) }
                }
            }
            .controlSize(.large)
        }
    }
}

private struct AgentReadyRow: View {
    let status: AgentSetupStatus
    @Environment(MacAppModel.self) private var model

    var body: some View {
        let hint = model.setupHint(for: status)
        HStack(alignment: .firstTextBaseline, spacing: 9) {
            StateMark(section: hint == nil ? .earlier : .needsYou)
                .alignmentGuide(.firstTextBaseline) { $0[.bottom] - 3 }
            Text(status.fullName)
            Spacer(minLength: 8)
            Text(hint ?? "Ready")
                .font(.callout)
                .foregroundStyle(Theme.quiet)
                .multilineTextAlignment(.trailing)
        }
        .accessibilityElement(children: .combine)
    }
}
