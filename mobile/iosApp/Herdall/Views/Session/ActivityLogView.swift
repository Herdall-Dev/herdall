import HerdallShared
import SwiftUI

/// What the agent did, newest first: a summary by task, or every single event.
struct ActivityLogView: View {
    let sessionKey: String
    @Environment(HerdallAppModel.self) private var model
    @State private var showsEvents = false
    @State private var failedOnly = false

    private struct Entry: Identifiable {
        let id: String
        let title: String
        let detail: String?
        let atMs: Int64
        let durationMs: Int64
        let isFailed: Bool
    }

    var body: some View {
        let detail = model.detailState.flatMap { $0.session.sessionKey == sessionKey ? $0 : nil }
        let entries = detail.map { showsEvents ? events($0) : milestones($0) } ?? []
        let shown = failedOnly ? entries.filter(\.isFailed) : entries

        List {
            Section {
                Picker(L10n.activityTitle, selection: $showsEvents) {
                    Text(L10n.activitySummary).tag(false)
                    Text(L10n.activityEvents).tag(true)
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .listRowBackground(Color.clear)
                .listRowInsets(EdgeInsets())
            }
            Section {
                ForEach(shown, content: row)
            }
        }
        .listStyle(.insetGrouped)
        .overlay {
            if detail == nil {
                ProgressView().accessibilityLabel(L10n.detailLoading)
            } else if shown.isEmpty {
                ContentUnavailableView(
                    failedOnly ? L10n.activityNoneFailed : L10n.activityEmpty,
                    systemImage: failedOnly ? "checkmark" : "clock"
                )
            }
        }
        .navigationTitle(L10n.activityTitle)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Menu(L10n.menuMore, systemImage: "line.3.horizontal.decrease") {
                    Toggle(L10n.activityFailedOnly, isOn: $failedOnly)
                }
            }
        }
    }

    private func row(_ entry: Entry) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                if entry.isFailed {
                    Image(systemName: "xmark.square.fill")
                        .foregroundStyle(Color.stateFailed)
                        .accessibilityLabel(L10n.detailStepFailed)
                }
                Text(entry.title).fixedSize(horizontal: false, vertical: true)
            }
            if let detail = entry.detail {
                Text(detail).font(.subheadline).foregroundStyle(Color.quietText)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let when = when(entry) {
                Text(when).font(.footnote).monospacedDigit().foregroundStyle(Color.quietText)
            }
        }
        .textSelection(.enabled)
        .accessibilityElement(children: .combine)
    }

    private func when(_ entry: Entry) -> String? {
        var parts: [String] = []
        if entry.atMs > 0 {
            let date = Date(timeIntervalSince1970: Double(entry.atMs) / 1000)
            parts.append(date.formatted(date: Calendar.current.isDateInToday(date) ? .omitted : .abbreviated,
                                        time: .standard))
        }
        if entry.durationMs >= 1000 { parts.append(InboxFormat.shared.duration(ms: entry.durationMs)) }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    private func milestones(_ detail: SessionDetailUiState) -> [Entry] {
        detail.milestones.reversed().map { item in
            var lines: [String] = []
            if let text = item.detail?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty {
                lines.append(text)
            }
            if item.count > 1 { lines.append(L10n.activityTimes(Int(item.count))) }
            return Entry(
                id: item.id,
                title: item.title,
                detail: lines.isEmpty ? nil : lines.joined(separator: "\n"),
                atMs: item.endedAtMs > 0 ? item.endedAtMs : item.startedAtMs,
                durationMs: item.endedAtMs > item.startedAtMs && item.startedAtMs > 0
                    ? item.endedAtMs - item.startedAtMs : 0,
                isFailed: !item.ok
            )
        }
    }

    private func events(_ detail: SessionDetailUiState) -> [Entry] {
        detail.events.enumerated().reversed().map { index, event in
            Entry(
                id: "\(event.timestampMs)-\(event.seq)-\(index)",
                title: event.summaryLine,
                detail: nil,
                atMs: event.timestampMs,
                durationMs: event.durationMs?.int64Value ?? 0,
                isFailed: event.isError
            )
        }
    }
}
