import HerdallMacCore
import SwiftUI

/// One session. A click opens it in place, under its own line.
struct PanelRow: View {
    let row: InboxRow
    @Environment(MacAppModel.self) private var model

    var body: some View {
        let isOpen = model.openRowKey == row.sessionKey
        VStack(alignment: .leading, spacing: 9) {
            Button { model.toggleRow(row) } label: {
                RowLabel(row: row, isOpened: model.openedKeys.contains(row.sessionKey), layout: .panel, isOpen: isOpen)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(row.accessibilityLabel)
            .accessibilityValue(isOpen ? "Open" : "Closed")
            if isOpen {
                OpenRow(session: row.session, section: row.session.pageSection(seenOutcomes: model.seenOutcomes))
                    .padding(.leading, 25)
            }
        }
        .contextMenu { SessionMenu(session: row.session) }
    }
}

/// Mark, title, line, place and time, shared by the panel, the window and the floating panel.
struct RowLabel: View {
    enum Layout {
        /// Three lines for "Needs you", two for the rest.
        case panel
        /// Always two lines; `place` names what the grouping does not say.
        case sidebar(place: String)
    }

    let row: InboxRow
    var isOpened = false
    var layout: Layout = .panel
    var isOpen = false

    var body: some View {
        HStack(alignment: .top, spacing: 9) {
            StateMark(section: row.section, isOpened: isOpened)
            VStack(alignment: .leading, spacing: 1) {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(row.title).fontWeight(.semibold).lineLimit(isOpen ? 3 : 1)
                    if row.session.cloud != nil { small("cloud.fill", "In the cloud") }
                    if row.isPinned { small("pin.fill", "Pinned") }
                    if row.isMuted { small("bell.slash.fill", "Muted") }
                    if row.session.watched { small("bell.badge.fill", "Will notify when done") }
                    Spacer(minLength: 6)
                    Text(row.timeLabel).font(.callout).quietInRow().monospacedDigit().fixedSize()
                }
                switch layout {
                case .panel where row.section == .needsYou:
                    Text(row.line).font(.callout).lineLimit(isOpen ? 4 : 1)
                    Text(row.place).font(.callout).quietInRow().lineLimit(1)
                case .panel:
                    Text("\(row.line) · \(row.place)")
                        .font(.callout).quietInRow().lineLimit(isOpen ? 3 : 1)
                case .sidebar(let place):
                    Text("\(row.line) · \(place)").font(.callout).quietInRow().lineLimit(1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .contentShape(.rect)
    }

    private func small(_ symbol: String, _ label: String) -> some View {
        Image(systemName: symbol).font(.caption2).quietInRow().accessibilityLabel(label)
    }
}

/// What an open row shows, by state.
private struct OpenRow: View {
    let session: SessionSnapshot
    let section: InboxSection
    @Environment(MacAppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            NoticesView(session: session)
            switch section {
            case .needsYou:
                AskView(session: session)
            case .failed:
                FailedView(session: session)
            case .done, .earlier:
                OutcomeView(session: session, maxHeight: 220)
                HStack(spacing: 10) {
                    ChangesLine(session: session)
                    Spacer(minLength: 0)
                    details
                }
                ProgressLine(session: session)
                InlineMessageField(session: session)
            case .working:
                working
            }
        }
    }

    @ViewBuilder
    private var working: some View {
        if !session.planSteps.isEmpty {
            StepsView(steps: session.compactPlanSteps(limit: 5))
        }
        if !session.activeSubagents.isEmpty { SubagentsView(session: session) }
        ProgressLine(session: session)
        InlineMessageField(session: session)
        HStack(spacing: 8) {
            if session.cloud == nil { Button(session.terminalTitle) { model.goToTerminal(session) } }
            if model.capabilities(for: session).canSteer {
                Button("Pause") { model.pause(session) }
                    .disabled(session.brakePending)
                    .help("Stops \(session.plainAgentName) at its next step")
            }
            Spacer(minLength: 0)
            details
        }
        .controlSize(.large)
    }

    private var details: some View {
        Button("Details") { model.showInWindow(session.sessionKey) }.buttonStyle(.link)
    }
}
