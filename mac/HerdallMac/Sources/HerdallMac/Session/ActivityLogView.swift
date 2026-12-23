import HerdallMacCore
import SwiftUI

/// Every recorded step of one session, newest first. The stream sends it only while this is open.
struct ActivityLogView: View {
    let sessionKey: String
    @Environment(MacAppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var onlyProblems = false

    var body: some View {
        let events = (model.detailState?.session.sessionKey == sessionKey ? model.detailState?.events : nil) ?? []
        let visible = (onlyProblems ? events.filter(\.isError) : events).sorted { $0.timestampMs > $1.timestampMs }
        VStack(spacing: 0) {
            HStack {
                Text("Activity log").font(.headline)
                Spacer()
                Toggle("Only problems", isOn: $onlyProblems).toggleStyle(.checkbox)
            }
            .padding(16)
            Divider()
            if visible.isEmpty {
                Text(onlyProblems ? "No problems recorded." : "Nothing recorded yet.")
                    .foregroundStyle(Theme.quiet)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                List(visible, id: \.stableId) { event in
                    HStack(alignment: .firstTextBaseline, spacing: 12) {
                        Text(Date(timeIntervalSince1970: Double(event.timestampMs) / 1000), format: .dateTime.hour().minute().second())
                            .foregroundStyle(Theme.quiet)
                            .monospacedDigit()
                        Text(event.summaryLine)
                            .foregroundStyle(event.isError ? Theme.failedText : .primary)
                            .lineLimit(4)
                            .textSelection(.enabled)
                        Spacer(minLength: 0)
                        if let duration = event.durationMs, duration >= 1000 {
                            Text(InboxFormat.duration(ms: duration)).foregroundStyle(Theme.quiet).monospacedDigit()
                        }
                    }
                    .font(.callout)
                    .accessibilityElement(children: .combine)
                    .accessibilityHint(event.isError ? "Problem" : "")
                }
                .listStyle(.inset)
            }
            Divider()
            HStack {
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.defaultAction)
            }
            .padding(12)
        }
        .frame(width: 600, height: 460)
        .task { model.watchActivity(of: sessionKey) }
        .onDisappear { model.stopWatchingActivity() }
    }
}
