import HerdallMacCore
import SwiftUI

/// The floating panel: the same rows, never more than a few. It cannot take the keyboard, so
/// answering happens in the window or the terminal.
struct FloatingHudView: View {
    let onClose: () -> Void
    @Environment(MacAppModel.self) private var model
    @State private var isHovered = false

    static let width: CGFloat = 320
    private static let maxRows = 5

    var body: some View {
        TimelineView(.periodic(from: .now, by: 30)) { context in
            let sections = model.missionState.inboxSections(seenOutcomes: model.seenOutcomes, nowMs: context.date.ms)
            let current = sections.filter { $0.section != .earlier }.flatMap(\.rows).filter { !$0.isMuted }
            let rows = Array(current.prefix(Self.maxRows))
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Text(summary)
                        .font(.callout.weight(.semibold))
                        .foregroundStyle(Theme.quiet)
                    Spacer()
                    Button("Close", systemImage: "xmark", action: onClose)
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderless)
                        .opacity(isHovered ? 1 : 0.55)
                        .help("Close the floating panel")
                }
                ForEach(rows) { row in
                    Button { open(row) } label: { RowLabel(row: row, layout: .sidebar(place: row.agentName)) }
                        .buttonStyle(.plain)
                        .accessibilityLabel(row.accessibilityLabel)
                        .accessibilityHint(hint(row))
                        .contextMenu { SessionMenu(session: row.session) }
                }
                if current.count > rows.count {
                    Button("Show \(current.count - rows.count) more") { model.openWindowById?(.main) }
                        .buttonStyle(.link)
                }
            }
            .padding(14)
            .frame(width: Self.width, alignment: .leading)
            .readableGlass(in: .rect(cornerRadius: 20))
        }
        .onHover { isHovered = $0 }
    }

    private func hint(_ row: InboxRow) -> String {
        guard row.section == .working, row.session.hasTerminal else { return "Opens it in Herdall" }
        return row.session.cloud == nil ? "Goes to the terminal" : "Opens it in \(row.agentName)"
    }

    private var summary: String {
        if case .connected = model.connectionState {} else { return "Not connected" }
        switch model.missionState.needsYouCount {
        case 0: return "Nothing needs you"
        case 1: return "1 needs you"
        case let count: return "\(count) need you"
        }
    }

    /// What waits or finished opens in the window, what works in its terminal.
    private func open(_ row: InboxRow) {
        if row.section == .working { model.goToTerminal(row.session) } else { model.showInWindow(row.sessionKey) }
    }
}
