import HerdallShared
import SwiftUI

/// The facts that are good to have and never urgent.
struct AboutSessionView: View {
    let sessionKey: String
    @Binding var path: [Route]
    @Environment(HerdallAppModel.self) private var model

    var body: some View {
        Group {
            if let session = model.session(sessionKey) {
                list(session)
            } else {
                ContentUnavailableView(L10n.requestGone, systemImage: "tray")
            }
        }
        .navigationTitle(L10n.aboutTitle)
        .navigationBarTitleDisplayMode(.inline)
    }

    private func list(_ session: SessionSnapshot) -> some View {
        List {
            if let goal = goal(session) { textSection(L10n.aboutGoal, goal) }
            if let latest = session.distinctLatestRequest { textSection(L10n.aboutLatest, latest) }
            Section {
                FactRow(title: L10n.aboutAgent, value: session.plainAgentName)
                if let name = session.shortModelName { FactRow(title: L10n.aboutModel, value: name) }
                if let usage = session.usage {
                    let used = Int(usage.contextUsedPctOrMinusOne)
                    if used >= 0 { FactRow(title: L10n.aboutContext, value: L10n.aboutContextUsed(used)) }
                    if let tokens = usage.formattedTokensSummary { FactRow(title: L10n.aboutTokens, value: tokens) }
                    if let cost = usage.formattedCost { FactRow(title: L10n.aboutCost, value: cost) }
                }
                if let approvals = session.approvalPostureBadge {
                    FactRow(title: L10n.aboutApprovals, value: approvals)
                }
            }
            workSection(session)
            if session.cloud == nil {
                Section {
                    Button { path.append(.activity(sessionKey)) } label: {
                        SettingsLinkRow(title: L10n.activityTitle, symbol: "chevron.right")
                    }
                    .foregroundStyle(.primary)
                }
            }
        }
        .listStyle(.insetGrouped)
    }

    private func textSection(_ title: String, _ text: String) -> some View {
        Section {
            Text(text).textSelection(.enabled)
        } header: {
            ListTitle(title)
        }
    }

    @ViewBuilder
    private func workSection(_ session: SessionSnapshot) -> some View {
        let stats = session.digest?.stats
        let totals = session.lineTotals
        let results = session.effectiveRhythm
        Section {
            if session.activeMs > 0 {
                FactRow(title: L10n.aboutWorked, value: InboxFormat.shared.duration(ms: session.activeMs))
            }
            if let totals, totals.added + totals.removed > 0 {
                HStack {
                    Text(L10n.aboutLines)
                    Spacer()
                    LineDelta(added: Int(totals.added), removed: Int(totals.removed))
                }
                .accessibilityElement(children: .combine)
            }
            if let stats {
                if stats.reads > 0 { FactRow(title: L10n.aboutReads, value: "\(stats.reads)") }
                if stats.edits > 0 { FactRow(title: L10n.aboutEdits, value: "\(stats.edits)") }
                if stats.commands > 0 { FactRow(title: L10n.aboutCommands, value: "\(stats.commands)") }
            }
            if !results.isEmpty {
                let good = results.filter { $0 == .ok }.count
                FactRow(title: L10n.aboutRecentResults, value: L10n.aboutGoodOf(good, results.count))
            }
        } header: {
            ListTitle(L10n.aboutWork)
        }
    }

    private func goal(_ session: SessionSnapshot) -> String? {
        guard let text = session.sessionGoalText?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty,
              text.caseInsensitiveCompare(session.displayTitle) != .orderedSame
        else { return nil }
        return text
    }
}
