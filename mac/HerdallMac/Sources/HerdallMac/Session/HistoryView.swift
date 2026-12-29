import HerdallMacCore
import SwiftUI

/// The sessions of the last 30 days that left the list, newest first. The panel opens a row in place,
/// the window passes `onPick` and shows the session on the right.
struct HistoryView: View {
    var onPick: ((String) -> Void)?
    @Environment(MacAppModel.self) private var model

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { context in
            let rows = model.history.rows(listed: Set(model.missionState.sessions.keys), nowMs: context.date.ms)
            VStack(alignment: .leading, spacing: 14) {
                ForEach(rows) { row in
                    if let onPick {
                        Button { onPick(row.sessionKey) } label: { RowLabel(row: row) }
                            .buttonStyle(.plain)
                            .accessibilityLabel(row.accessibilityLabel)
                    } else {
                        PanelRow(row: row)
                    }
                }
                if let error = model.history.error {
                    Text(error).fixedSize(horizontal: false, vertical: true)
                    Button("Try again") { model.loadHistory(older: model.history.failedOlder) }
                } else if model.history.isBusy {
                    ProgressView().controlSize(.small).accessibilityLabel("Loading the history")
                } else if model.history.hasMore {
                    Button("Show older sessions") { model.loadHistory(older: true) }.buttonStyle(.link)
                } else if model.history.isLoaded, rows.isEmpty {
                    Text("Nothing here yet.")
                }
                Text("Sessions of the last 30 days that were closed or that you removed from the list. After 7 days only the summary is left.")
                    .font(.callout)
                    .foregroundStyle(Theme.quiet)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .onAppear { model.loadHistory() }
    }
}
