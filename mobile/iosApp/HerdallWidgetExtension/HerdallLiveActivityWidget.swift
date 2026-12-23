import ActivityKit
import SwiftUI
import WidgetKit

struct HerdallLiveActivityWidget: Widget {
    var body: some WidgetConfiguration { activityConfiguration() }
}

/// Adds the small size for Apple Watch and CarPlay.
@available(iOS 18.0, *)
struct HerdallLiveActivityWidgetV18: Widget {
    var body: some WidgetConfiguration {
        activityConfiguration().supplementalActivityFamilies([.small])
    }
}

private func activityConfiguration() -> ActivityConfiguration<HerdallActivityAttributes> {
    ActivityConfiguration(for: HerdallActivityAttributes.self) { context in
        let glance = ActivityGlance(context)
        Group {
            if #available(iOS 18.0, *) {
                AdaptiveCard(glance: glance)
            } else {
                LockScreenCard(glance: glance)
            }
        }
        .widgetURL(glance.url)
    } dynamicIsland: { context in
        let glance = ActivityGlance(context)
        return DynamicIsland {
            // "3 need you" gets the room it needs; the rest is cut first.
            DynamicIslandExpandedRegion(.leading, priority: 1) {
                HStack(spacing: 6) {
                    GlanceMark(state: glance.state)
                    Text(glance.lead).lineLimit(1).minimumScaleFactor(0.7)
                }
                .font(.subheadline.weight(.semibold))
                .padding(.leading, 4)
                .accessibilityElement(children: .combine)
            }
            DynamicIslandExpandedRegion(.trailing) {
                if let rest = glance.rest {
                    Text(rest).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
                        .minimumScaleFactor(0.7).padding(.trailing, 4)
                }
            }
            DynamicIslandExpandedRegion(.bottom) {
                VStack(alignment: .leading, spacing: 10) {
                    GlanceRows(glance: glance)
                    GlanceAction(item: glance.first, hostName: glance.hostName, hostId: glance.hostId)
                }
                .padding(.horizontal, 4)
                .dynamicTypeSize(...DynamicTypeSize.xxLarge)
            }
        } compactLeading: {
            GlanceMark(state: glance.state).accessibilityHidden(false).accessibilityLabel(glance.lead)
        } compactTrailing: {
            if glance.number > 0 {
                Text(glance.number, format: .number)
                    .fontWeight(.semibold)
                    .monospacedDigit()
                    .foregroundStyle(glance.color)
                    .accessibilityHidden(true)
            }
        } minimal: {
            GlanceMark(state: glance.state).accessibilityHidden(false).accessibilityLabel(glance.lead)
        }
        .widgetURL(glance.url)
        .keylineTint(glance.color)
    }
}

/// One activity state, worked out for drawing.
private struct ActivityGlance {
    let state: GlanceState
    let lead: String
    /// What else goes on, or that the numbers are old.
    let rest: String?
    let number: Int
    let rows: [GlanceItem]
    let hostName: String
    let hostId: String?

    var first: GlanceItem { rows[0] }
    var url: URL? { URL(string: first.deepLinkUri) }

    var color: Color {
        switch state {
        case .needsYou: .stateNeedsYou
        case .failed: .stateFailed
        case .working, .done: .white
        }
    }

    init(_ context: ActivityViewContext<HerdallActivityAttributes>) {
        let content = context.state
        let counts = content.counts
        let all = content.rows
        let shown = counts.state == .done ? content.state : counts.state
        state = shown
        lead = counts.lead
        rest = context.isStale ? L10n.glanceStale : counts.rest
        number = counts.leadNumber
        // One kind at a time: the working ones are the number on the right.
        let same = all.filter { $0.state == shown }
        rows = same.isEmpty ? all : same
        hostName = content.hostName ?? context.attributes.hostName
        hostId = content.hostId
    }
}

/// One session with its task, or a line each when several wait.
private struct GlanceRows: View {
    let glance: ActivityGlance

    var body: some View {
        if glance.rows.count == 1 {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                GlanceText(item: glance.first)
                Spacer(minLength: 0)
                TimeLeft(expiresAtMs: glance.first.expiresAtMs).font(.subheadline)
            }
        } else {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(glance.rows.prefix(2), id: \.sessionKey) { item in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(item.line).lineLimit(1).privacySensitive()
                        Spacer(minLength: 0)
                        TimeLeft(expiresAtMs: item.expiresAtMs)
                    }
                }
            }
            .font(.subheadline)
        }
    }
}

private struct LockScreenCard: View {
    let glance: ActivityGlance

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                GlanceMark(state: glance.state)
                Text(glance.lead).lineLimit(1)
                Spacer(minLength: 8)
                if let rest = glance.rest {
                    Text(rest).font(.subheadline).fontWeight(.regular).foregroundStyle(.secondary).lineLimit(1)
                }
            }
            .font(.headline)
            .accessibilityElement(children: .combine)
            GlanceRows(glance: glance)
            GlanceAction(item: glance.first, hostName: glance.hostName, hostId: glance.hostId)
        }
        .padding(16)
        // The system cuts an activity off at 160 points.
        .dynamicTypeSize(...DynamicTypeSize.xxLarge)
    }
}

@available(iOS 18.0, *)
private struct AdaptiveCard: View {
    let glance: ActivityGlance
    @Environment(\.activityFamily) private var family

    var body: some View {
        if family == .small {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 6) {
                    GlanceMark(state: glance.state)
                    Text(glance.lead).lineLimit(1)
                }
                .font(.headline)
                Text(glance.first.line).font(.subheadline).lineLimit(2).privacySensitive()
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            .padding(12)
            .accessibilityElement(children: .combine)
        } else {
            LockScreenCard(glance: glance)
        }
    }
}
