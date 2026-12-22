import SwiftUI
import WidgetKit

private struct HerdallHomeWidgetEntry: TimelineEntry {
    let date: Date
    let snapshot: HerdallWidgetSnapshot
}

private struct HerdallHomeWidgetProvider: TimelineProvider {
    func placeholder(in context: Context) -> HerdallHomeWidgetEntry {
        HerdallHomeWidgetEntry(
            date: Date(),
            snapshot: HerdallWidgetSnapshot(
                hostName: "Studio Mac",
                updatedAtMs: Int64(Date().timeIntervalSince1970 * 1000),
                waitingCount: 1,
                runningCount: 2,
                errorCount: 0,
                primaryDeepLinkUri: "herdall://",
                items: [
                    HerdallActivityAttributes.QueueItem(
                        sessionKey: "demo:claude",
                        badgeKind: "med",
                        badgeLabel: "Med",
                        agentName: "Claude",
                        summary: "cargo test --workspace",
                        expiresAtMs: nil,
                        deepLinkUri: "herdall://"
                    ),
                ]
            )
        )
    }

    func getSnapshot(in context: Context, completion: @escaping (HerdallHomeWidgetEntry) -> Void) {
        let snap = HerdallWidgetStore.load() ?? (context.isPreview ? placeholder(in: context).snapshot : .empty)
        completion(HerdallHomeWidgetEntry(date: Date(), snapshot: snap))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<HerdallHomeWidgetEntry>) -> Void) {
        let now = Date()
        let snap = HerdallWidgetStore.load() ?? .empty
        let entry = HerdallHomeWidgetEntry(date: now, snapshot: snap)
        let nextRefresh = Calendar.current.date(byAdding: .minute, value: 15, to: now) ?? now.addingTimeInterval(900)
        completion(Timeline(entries: [entry], policy: .after(nextRefresh)))
    }
}

/// Phase 4 Home Screen, StandBy & Lock Screen static widget.
/// Strictly preserves the Lock-Screen Red Line: zero 1-tap Allow buttons; tapping opens Herdall
/// directly at the prioritized decision or session.
struct HerdallHomeWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: HerdallWidgetStore.widgetKind, provider: HerdallHomeWidgetProvider()) { entry in
            HerdallHomeWidgetView(entry: entry)
                .containerBackground(for: .widget) {
                    Color(red: 0.06, green: 0.07, blue: 0.09)
                }
        }
        .configurationDisplayName(L10n.widgetHomeTitle)
        .description(L10n.widgetHomeDescription)
        .supportedFamilies([.systemSmall, .systemMedium, .accessoryRectangular])
    }
}

private struct HerdallHomeWidgetView: View {
    @Environment(\.widgetFamily) private var family
    let entry: HerdallHomeWidgetEntry

    private var snap: HerdallWidgetSnapshot { entry.snapshot }

    private func badgeColor(_ kind: String) -> Color {
        switch kind {
        case "high", "error":
            return Color(red: 0.97, green: 0.44, blue: 0.44)
        case "med", "question":
            return Color(red: 0.98, green: 0.75, blue: 0.14)
        case "low":
            return Color(red: 0.22, green: 0.74, blue: 0.97)
        default:
            return Color(red: 0.20, green: 0.83, blue: 0.60)
        }
    }

    private var primaryURL: URL? {
        URL(string: snap.primaryDeepLinkUri.isEmpty ? "herdall://" : snap.primaryDeepLinkUri)
    }

    var body: some View {
        Group {
            switch family {
            case .accessoryRectangular:
                rectangularAccessoryBody
            case .systemSmall:
                smallBody
            default:
                mediumBody
            }
        }
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
    }

    private var smallBody: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 4) {
                Text("HERDALL")
                    .herdallFont(11, weight: .bold, design: .monospaced)
                    .foregroundStyle(Color(red: 0.22, green: 0.74, blue: 0.97))
                    .lineLimit(1)
                Spacer(minLength: 4)
                if snap.waitingCount > 0 {
                    Text("\(snap.waitingCount)")
                        .herdallFont(11, weight: .bold, design: .monospaced)
                        .foregroundStyle(Color(red: 0.98, green: 0.75, blue: 0.14))
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1)
                        .background(Color(red: 0.98, green: 0.75, blue: 0.14).opacity(0.18), in: Capsule())
                }
            }

            if let first = snap.items.first {
                let tint = badgeColor(first.badgeKind)
                HStack(spacing: 5) {
                    Text(first.badgeLabel.uppercased())
                        .herdallFont(11, weight: .bold, design: .monospaced)
                        .foregroundStyle(tint)
                        .lineLimit(1)
                    Text(first.agentName)
                        .herdallFont(11, weight: .semibold)
                        .foregroundStyle(Color.white.opacity(0.75))
                        .lineLimit(1)
                }
                Text(first.summary)
                    .herdallFont(13, weight: .semibold)
                    .foregroundStyle(.white)
                    .lineLimit(2)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Spacer(minLength: 0)
                Text(snap.waitingCount > 0 ? L10n.lockOpenToApprove : snap.hostName)
                    .herdallFont(11, weight: .medium)
                    .foregroundStyle(Color.white.opacity(0.65))
                    .lineLimit(1)
            } else {
                Spacer(minLength: 0)
                Text(L10n.widgetHomeAllQuiet)
                    .herdallFont(14, weight: .bold)
                    .foregroundStyle(.white)
                    .lineLimit(1)
                Text(snap.hostName)
                    .herdallFont(11, weight: .medium)
                    .foregroundStyle(Color.white.opacity(0.65))
                    .lineLimit(1)
                Spacer(minLength: 0)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .widgetURL(primaryURL)
    }

    private var mediumBody: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Text(snap.hostName)
                    .herdallFont(12, weight: .bold)
                    .foregroundStyle(.white)
                    .lineLimit(1)
                Spacer(minLength: 4)
                if snap.waitingCount > 0 {
                    summaryPill(L10n.widgetHomeSummaryWaiting(snap.waitingCount), color: Color(red: 0.98, green: 0.75, blue: 0.14))
                }
                if snap.errorCount > 0 {
                    summaryPill(L10n.widgetHomeSummaryError(snap.errorCount), color: Color(red: 0.97, green: 0.44, blue: 0.44))
                }
                if snap.runningCount > 0 && snap.waitingCount == 0 && snap.errorCount == 0 {
                    summaryPill(L10n.widgetHomeSummaryRunning(snap.runningCount), color: Color(red: 0.20, green: 0.83, blue: 0.60))
                }
            }

            if snap.items.isEmpty {
                Spacer(minLength: 0)
                VStack(alignment: .leading, spacing: 3) {
                    Text(L10n.widgetHomeAllQuiet)
                        .herdallFont(15, weight: .bold)
                        .foregroundStyle(.white)
                    Text(L10n.widgetHomeOpenApp)
                        .herdallFont(12, weight: .medium)
                        .foregroundStyle(Color.white.opacity(0.65))
                }
                Spacer(minLength: 0)
            } else {
                VStack(spacing: 5) {
                    ForEach(Array(snap.items.prefix(3).enumerated()), id: \.offset) { _, item in
                        let tint = badgeColor(item.badgeKind)
                        let rowURL = URL(string: item.deepLinkUri) ?? primaryURL ?? URL(string: "herdall://")!
                        Link(destination: rowURL) {
                            HStack(spacing: 7) {
                                Text(item.badgeLabel)
                                    .herdallFont(11, weight: .bold, design: .monospaced)
                                    .foregroundStyle(tint)
                                    .padding(.horizontal, 6)
                                    .padding(.vertical, 2)
                                    .background(tint.opacity(0.18), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                                    .fixedSize()
                                Text(item.agentName)
                                    .herdallFont(12, weight: .semibold)
                                    .foregroundStyle(Color.white.opacity(0.78))
                                    .lineLimit(1)
                                Text(item.summary)
                                    .herdallFont(12, weight: .medium)
                                    .foregroundStyle(.white)
                                    .lineLimit(1)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                            }
                            .padding(.horizontal, 8)
                            .padding(.vertical, 5)
                            .background(Color.white.opacity(0.07), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        }
                    }
                }
                Spacer(minLength: 0)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .widgetURL(primaryURL)
    }

    private var rectangularAccessoryBody: some View {
        VStack(alignment: .leading, spacing: 2) {
            if let first = snap.items.first {
                HStack(spacing: 4) {
                    Text(first.badgeLabel.uppercased())
                        .herdallFont(11, weight: .bold, design: .monospaced)
                    Text("· \(first.agentName)")
                        .herdallFont(11, weight: .semibold)
                        .lineLimit(1)
                }
                Text(first.summary)
                    .herdallFont(12, weight: .medium)
                    .lineLimit(2)
            } else {
                Text("Herdall")
                    .herdallFont(11, weight: .bold, design: .monospaced)
                Text(L10n.widgetHomeAllQuiet)
                    .herdallFont(12, weight: .medium)
                    .lineLimit(1)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .widgetURL(primaryURL)
    }

    private func summaryPill(_ text: String, color: Color) -> some View {
        Text(text)
            .herdallFont(11, weight: .bold, design: .monospaced)
            .foregroundStyle(color)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(color.opacity(0.18), in: Capsule())
            .lineLimit(1)
    }
}
