import SwiftUI
import WidgetKit

/// Which agents need you, on the home screen, the Lock Screen and in StandBy. It only opens the app.
struct HerdallHomeWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: HerdallWidgetStore.widgetKind, provider: GlanceProvider()) { entry in
            GlanceWidgetView(entry: entry)
                // The system may replace it with glass, a tint or nothing at all.
                .containerBackground(for: .widget) { Color(.systemBackground) }
        }
        .configurationDisplayName(L10n.agentsTitle)
        .description(L10n.widgetDescription)
        .supportedFamilies([.systemSmall, .systemMedium, .accessoryRectangular])
    }
}

private struct GlanceEntry: TimelineEntry {
    let date: Date
    /// Nil before the app wrote anything, or when no computer is paired.
    let snapshot: HerdallWidgetSnapshot?
    /// The app has not been open for a while, so the numbers may be old.
    var isStale = false
}

private struct GlanceProvider: TimelineProvider {
    private static let staleAfter: TimeInterval = 30 * 60

    private static var sample: HerdallWidgetSnapshot {
        HerdallWidgetSnapshot(
            updatedAtMs: 0,
            counts: GlanceCounts(needsYou: 1, failed: 0, working: 1),
            items: [
                GlanceItem(
                    sessionKey: "sample-1", state: .needsYou, title: L10n.widgetSampleTask,
                    line: L10n.widgetSampleLine, deepLinkUri: "herdall://"
                ),
                GlanceItem(
                    sessionKey: "sample-2", state: .working, title: L10n.widgetSampleTaskTwo,
                    line: L10n.widgetSampleLineTwo, deepLinkUri: "herdall://"
                ),
            ]
        )
    }

    func placeholder(in context: Context) -> GlanceEntry {
        GlanceEntry(date: .now, snapshot: Self.sample)
    }

    func getSnapshot(in context: Context, completion: @escaping (GlanceEntry) -> Void) {
        completion(GlanceEntry(date: .now, snapshot: context.isPreview ? Self.sample : HerdallWidgetStore.load()))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<GlanceEntry>) -> Void) {
        // The app reloads the widget whenever something changes; the second entry only marks old numbers.
        guard let snapshot = HerdallWidgetStore.load() else {
            completion(Timeline(entries: [GlanceEntry(date: .now, snapshot: nil)], policy: .never))
            return
        }
        let staleAt = Date(timeIntervalSince1970: Double(snapshot.updatedAtMs) / 1000 + Self.staleAfter)
        var entries = [GlanceEntry(date: .now, snapshot: snapshot, isStale: staleAt <= .now)]
        if staleAt > .now { entries.append(GlanceEntry(date: staleAt, snapshot: snapshot, isStale: true)) }
        completion(Timeline(entries: entries, policy: .never))
    }
}

private struct GlanceWidgetView: View {
    let entry: GlanceEntry
    @Environment(\.widgetFamily) private var family
    /// False in StandBy and on a tinted home screen, where there is more room for bigger text.
    @Environment(\.showsWidgetContainerBackground) private var hasBackground

    private var counts: GlanceCounts { entry.snapshot?.counts ?? GlanceCounts() }
    private var items: [GlanceItem] { entry.snapshot?.items ?? [] }
    private var isQuiet: Bool { items.isEmpty }

    var body: some View {
        Group {
            if entry.snapshot == nil {
                Text(L10n.widgetOpenText).font(.subheadline)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            } else {
                switch family {
                case .accessoryRectangular: rectangular
                case .systemMedium: medium
                default: small
                }
            }
        }
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .widgetURL(URL(string: items.first?.deepLinkUri ?? "herdall://"))
    }

    // MARK: - Sizes

    private var small: some View {
        VStack(alignment: .leading, spacing: 6) {
            lead.font(hasBackground ? .headline : .title2.bold())
            if let first = items.first { GlanceText(item: first, lines: hasBackground ? 3 : 2) }
            Spacer(minLength: 0)
            footer
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private var medium: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                lead.font(.headline)
                Spacer(minLength: 8)
                footer
            }
            if items.count == 1 {
                GlanceText(item: items[0], lines: 3)
            } else {
                ForEach(items.prefix(3), id: \.sessionKey) { item in
                    Link(destination: URL(string: item.deepLinkUri) ?? URL(string: "herdall://")!) {
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            GlanceMark(state: item.state).imageScale(.small)
                            Text(item.line).lineLimit(1).privacySensitive()
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .font(.subheadline)
                }
            }
            Spacer(minLength: 0)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private var rectangular: some View {
        VStack(alignment: .leading, spacing: 2) {
            lead.font(.headline)
            if entry.isStale {
                Text(L10n.glanceStale).font(.caption).lineLimit(2)
            } else if let first = items.first {
                Text(first.line).font(.caption).lineLimit(2).privacySensitive()
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }

    // MARK: - Parts

    private var lead: some View {
        HStack(spacing: 6) {
            if isQuiet {
                Text(L10n.agentsNothingNeedsYou).lineLimit(2)
            } else {
                GlanceMark(state: counts.state)
                Text(counts.lead).lineLimit(1).minimumScaleFactor(0.8)
            }
        }
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private var footer: some View {
        if let text = entry.isStale ? L10n.glanceStale : counts.rest {
            Text(text).font(.caption).foregroundStyle(.secondary).lineLimit(2)
        }
    }
}
