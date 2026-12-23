import Charts
import HerdallShared
import SwiftUI

/// What is left per agent and when it resets, then the last seven days.
struct LimitsView: View {
    @Environment(HerdallAppModel.self) private var model

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { _ in
            let limits = model.missionState.limitSummaries(nowMs: currentTimeMs())
            let log = model.missionState.flightLog
            List {
                ForEach(limits, id: \.agent.name) { limit in
                    Section {
                        ForEach(limit.windows, id: \.label) { LimitRow(window: $0) }
                    } header: {
                        ListTitle(limit.agentName)
                    } footer: {
                        let isLast = limit.agent == limits.last?.agent
                        let lines = [limit.staleText, isLast ? L10n.limitsFooter : nil].compactMap { $0 }
                        if !lines.isEmpty {
                            Text(lines.joined(separator: "\n\n")).foregroundStyle(Color.quietText)
                        }
                    }
                }
                if limits.isEmpty {
                    Section {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(L10n.limitsEmpty)
                            Text(L10n.limitsEmptyText).font(.subheadline).foregroundStyle(Color.quietText)
                        }
                    } footer: {
                        Text(L10n.limitsFooter).foregroundStyle(Color.quietText)
                    }
                }
                if log.hasHistory { WeekSection(log: log) }
            }
            .listStyle(.insetGrouped)
        }
        .navigationTitle(L10n.limitsTitle)
        .navigationBarTitleDisplayMode(.inline)
    }
}

private struct LimitRow: View {
    let window: LimitWindow

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline) {
                    Text(window.title).lineLimit(1)
                    Spacer(minLength: 12)
                    left.lineLimit(1)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(window.title)
                    left
                }
            }
            GeometryReader { geo in
                Capsule().fill(.quaternary)
                    .overlay(alignment: .leading) {
                        Capsule()
                            .fill(window.isLow ? Color.stateNeedsYou : Color.quietText)
                            .frame(width: geo.size.width * CGFloat(window.percentLeft) / 100)
                    }
            }
            .frame(height: 6)
            .accessibilityHidden(true)
            if let resets = ResetText.long(window.resetsAtMsOrZero) {
                Text(resets).font(.subheadline).foregroundStyle(Color.quietText)
            }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .combine)
    }

    private var left: some View {
        Text(window.leftLine)
            .fontWeight(.semibold)
            .monospacedDigit()
            .foregroundStyle(window.isLow ? Color.limitLow : Color.primary)
    }
}

/// "Resets today at 16:40", "Resets tomorrow at 09:00", "Resets Sunday at 09:00".
enum ResetText {
    /// "until 16:40", or "until Fri 13:00" when that is more than twelve hours away.
    static func short(_ ms: Int64) -> String? {
        let left = ms - currentTimeMs()
        guard left > 0 else { return nil }
        let date = Date(timeIntervalSince1970: Double(ms) / 1000)
        let time = date.formatted(date: .omitted, time: .shortened)
        let isSoon = left <= 12 * 3_600_000
        return L10n.limitsUntil(isSoon ? time : "\(date.formatted(.dateTime.weekday(.abbreviated))) \(time)")
    }

    static func long(_ ms: Int64) -> String? {
        guard ms > 0 else { return nil }
        let date = Date(timeIntervalSince1970: Double(ms) / 1000)
        let time = date.formatted(date: .omitted, time: .shortened)
        let calendar = Calendar.current
        if calendar.isDateInToday(date) { return L10n.limitsResetToday(time) }
        if calendar.isDateInTomorrow(date) { return L10n.limitsResetTomorrow(time) }
        let days = calendar.dateComponents([.day], from: .now, to: date).day ?? 0
        let day = days < 7
            ? date.formatted(.dateTime.weekday(.wide))
            : date.formatted(.dateTime.day().month(.wide))
        return L10n.limitsResetDay(day, time)
    }
}

/// How much got done: a bar per day and today's numbers.
private struct WeekSection: View {
    let log: DailyFlightLog

    var body: some View {
        Section {
            Chart(Array(log.last7Days.enumerated()), id: \.offset) { index, day in
                BarMark(x: .value(L10n.limitsWeek, "\(index)"), y: .value(L10n.weekFinished, Int(day.missions)))
                    .foregroundStyle(index == log.last7Days.count - 1 ? Color.accentColor : Color.quietText)
                    .cornerRadius(3)
                    .annotation(position: .top) {
                        if day.missions > 0 {
                            Text("\(day.missions)").font(.caption2).foregroundStyle(Color.quietText)
                        }
                    }
                    .accessibilityLabel(dayName(index, .wide))
                    .accessibilityValue("\(day.missions)")
            }
            .chartYAxis(.hidden)
            .chartXAxis {
                AxisMarks { mark in
                    AxisValueLabel {
                        if let raw = mark.as(String.self), let index = Int(raw) { Text(dayName(index, .abbreviated)) }
                    }
                }
            }
            .frame(height: 120)
            .padding(.vertical, 8)
            if log.todayMissions > 0 { FactRow(title: L10n.weekFinished, value: "\(log.todayMissions)") }
            if log.todayActiveMs > 0 {
                FactRow(title: L10n.weekActive, value: InboxFormat.shared.duration(ms: log.todayActiveMs))
            }
            if log.todayEdits > 0 { FactRow(title: L10n.weekEdits, value: "\(log.todayEdits)") }
            if log.todayCommands > 0 { FactRow(title: L10n.weekCommands, value: "\(log.todayCommands)") }
            if log.todayRepos > 0 { FactRow(title: L10n.weekRepos, value: "\(log.todayRepos)") }
        } header: {
            ListTitle(L10n.limitsWeek)
        }
    }

    /// The list ends today, so the name comes from the date and follows the phone's language.
    private func dayName(_ index: Int, _ width: Date.FormatStyle.Symbol.Weekday) -> String {
        let back = index - (log.last7Days.count - 1)
        let date = Calendar.current.date(byAdding: .day, value: back, to: .now) ?? .now
        return date.formatted(.dateTime.weekday(width))
    }
}
