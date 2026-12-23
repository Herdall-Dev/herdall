import HerdallMacCore
import SwiftUI

/// Every limit of every account, and what ran today. A page in the panel, a sheet in the window.
struct LimitsView: View {
    @Environment(MacAppModel.self) private var model

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { context in
            let limits = model.missionState.limitSummaries(nowMs: context.date.ms)
            VStack(alignment: .leading, spacing: 16) {
                if limits.isEmpty {
                    Text("No limits yet. They show up once an agent reports them.")
                        .foregroundStyle(Theme.quiet)
                        .fixedSize(horizontal: false, vertical: true)
                }
                ForEach(limits) { limit in
                    VStack(alignment: .leading, spacing: 7) {
                        HStack(alignment: .firstTextBaseline) {
                            Text(limit.agentName).fontWeight(.semibold)
                            Spacer()
                            if let stale = limit.staleText {
                                Text(stale).font(.callout).foregroundStyle(Theme.quiet)
                            }
                        }
                        ForEach(limit.windows) { window in
                            VStack(alignment: .leading, spacing: 4) {
                                HStack(alignment: .firstTextBaseline) {
                                    Text(window.title)
                                    Spacer(minLength: 8)
                                    Text(window.leftLine)
                                        .foregroundStyle(window.isLow ? Theme.warningText : Theme.quiet)
                                        .monospacedDigit()
                                }
                                LimitBar(percent: window.percentLeft, isLow: window.isLow)
                                if let reset = window.resetLine(nowMs: context.date.ms) {
                                    Text(reset).font(.callout).foregroundStyle(Theme.quiet).monospacedDigit()
                                }
                            }
                            .accessibilityElement(children: .ignore)
                            .accessibilityLabel(
                                [limit.agentName, window.title, window.leftLine, window.resetLine(nowMs: context.date.ms)]
                                    .compactMap { $0 }.joined(separator: ", ")
                            )
                        }
                    }
                }
                history
            }
        }
    }

    @ViewBuilder
    private var history: some View {
        let log = model.missionState.flightLog
        if log.hasHistory {
            Divider()
            VStack(alignment: .leading, spacing: 8) {
                Text(log.todayLine ?? "Nothing ran today yet.")
                    .fixedSize(horizontal: false, vertical: true)
                if let detail = todayDetail(log) {
                    Text(detail).font(.callout).foregroundStyle(Theme.quiet)
                }
                WeekBars(days: log.last7Days)
            }
        }
    }

    private func todayDetail(_ log: DailyFlightLog) -> String? {
        guard log.todayMissions > 0, log.todayEdits + log.todayCommands > 0 else { return nil }
        let edits = log.todayEdits == 1 ? "1 edit" : "\(log.todayEdits) edits"
        let commands = log.todayCommands == 1 ? "1 command" : "\(log.todayCommands) commands"
        return "\(edits), \(commands)"
    }
}

/// How much is left. Amber when low; the number next to it says the same.
struct LimitBar: View {
    let percent: Int
    let isLow: Bool

    var body: some View {
        Capsule().fill(.quaternary)
            .overlay(alignment: .leading) {
                GeometryReader { proxy in
                    Capsule()
                        .fill(isLow ? Theme.waiting : Theme.quiet)
                        .frame(width: proxy.size.width * CGFloat(min(max(percent, 0), 100)) / 100)
                }
            }
            .frame(height: 4)
            .accessibilityHidden(true)
    }
}

private struct WeekBars: View {
    let days: [DailyFlightDay]

    var body: some View {
        let most = max(days.map(\.missions).max() ?? 0, 1)
        HStack(alignment: .bottom, spacing: 8) {
            ForEach(Array(days.enumerated()), id: \.offset) { _, day in
                VStack(spacing: 3) {
                    Text("\(day.missions)")
                        .foregroundStyle(day.missions > 0 ? .primary : Theme.quiet)
                        .monospacedDigit()
                    RoundedRectangle(cornerRadius: 2)
                        .fill(Theme.quiet.opacity(day.missions > 0 ? 0.6 : 0.2))
                        .frame(height: max(2, 30 * CGFloat(day.missions) / CGFloat(most)))
                    Text(day.dayLabel).foregroundStyle(Theme.quiet)
                }
                .font(.caption)
                .frame(maxWidth: .infinity)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("\(day.dayLabel), \(day.missions == 1 ? "1 run" : "\(day.missions) runs")")
            }
        }
    }
}
