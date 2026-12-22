import HerdallShared
import SwiftUI

/// Idle Daily Flight Log shown when connected with zero active sessions and local history.
struct InstrumentIdleFlightLog: View {
    let flightLog: DailyFlightLog
    let quotas: [AgentQuota]
    var activeRunCount: Int = 0
    let palette: HerdallPalette
    var onBackToActiveRuns: (() -> Void)? = nil

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            let nowMs = Int64(ctx.date.timeIntervalSince1970 * 1000)
            let visibleQuotas = quotas.compactMap { q -> (AgentQuota, [QuotaWindow])? in
                let active = q.visibleWindows(nowMs: nowMs)
                return active.isEmpty ? nil : (q, active)
            }
            let days = flightLog.last7Days
            let maxMissions = max(1, days.map { Int($0.missions) }.max() ?? 1)
            let todayMissions = Int(flightLog.todayMissions)
            let weekTotal = Int(flightLog.weekTotalMissions)

            ScrollView(.vertical, showsIndicators: false) {
                VStack(alignment: .leading, spacing: 0) {
                    VStack(alignment: .leading, spacing: 0) {
                        HStack(spacing: 8) {
                            HStack(spacing: 6) {
                                Image(systemName: activeRunCount > 0 ? "chart.bar.xaxis" : "checkmark")
                                    .herdallText(.caption, weight: .bold)
                                    .foregroundStyle(activeRunCount > 0 ? palette.antigravity : palette.running)
                                Text(activeRunCount > 0 ? L10n.activityActiveBadge(activeRunCount) : L10n.activityAllQuiet)
                                    .herdallText(.label, weight: .semibold)
                                    .tracking(0.7)
                                    .foregroundStyle(activeRunCount > 0 ? palette.antigravity : palette.running)
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .background(
                                (activeRunCount > 0 ? palette.antigravity : palette.running).opacity(palette.pillTintOpacity),
                                in: RoundedRectangle(cornerRadius: 6, style: .continuous)
                            )

                            Spacer(minLength: 6)

                            if let onBackToActiveRuns {
                                Button(action: onBackToActiveRuns) {
                                    Text("Live stage")
                                        .herdallText(.bodySmall, weight: .semibold)
                                        .foregroundStyle(palette.antigravity)
                                        .padding(.horizontal, 10)
                                        .padding(.vertical, 5)
                                        .background(palette.antigravity.opacity(0.13), in: RoundedRectangle(cornerRadius: 7, style: .continuous))
                                }
                                .buttonStyle(InstrumentPressStyle())
                            }
                        }

                        HStack(alignment: .firstTextBaseline, spacing: 10) {
                            Text(flightLog.heroHeadline)
                                .herdallText(.title, weight: .bold)
                                .monospacedDigit()
                                .tracking(-1.2)
                                .foregroundStyle(palette.textPrimary)
                                .lineLimit(1)
                                .minimumScaleFactor(0.78)
                                // Hero numeral: already large, so it stops growing at xxxLarge.
                                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)

                            Spacer(minLength: 6)

                            if todayMissions > 0 && flightLog.todayActiveMs >= 60_000 {
                                Text(todayMissions == 1 ? "1 mission today" : "\(todayMissions) missions today")
                                    .herdallText(.label, weight: .semibold, design: .monospaced)
                                    .monospacedDigit()
                                    .foregroundStyle(palette.textSecondary)
                                    .padding(.horizontal, 8)
                                    .padding(.vertical, 4)
                                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                                            .strokeBorder(palette.hairline, lineWidth: 1)
                                    )
                            }
                        }
                        .padding(.top, 16)

                        Text(flightLog.statsSubtitle ?? "Agents are standing by — telemetry updates live when a session starts.")
                            .herdallText(.body)
                            .foregroundStyle(palette.textSecondary)
                            .lineSpacing(3.5)
                            .padding(.top, 6)
                    }
                    .padding(.horizontal, 20)
                    .padding(.top, 24)
                    .padding(.bottom, 18)

                    if !days.isEmpty {
                        Rectangle().fill(palette.hairline).frame(height: 1)

                        VStack(alignment: .leading, spacing: 12) {
                            HStack {
                                Text(L10n.activityLast7Days)
                                    .herdallText(.caption, weight: .semibold)
                                    .tracking(0.8)
                                    .foregroundStyle(palette.textMuted)
                                Spacer()
                                Text("\(weekTotal) \(weekTotal == 1 ? "mission" : "missions")")
                                    .herdallText(.label, weight: .medium, design: .monospaced)
                                    .monospacedDigit()
                                    .foregroundStyle(palette.textSecondary)
                            }

                            HStack(alignment: .bottom, spacing: 9) {
                                ForEach(Array(days.enumerated()), id: \.offset) { idx, day in
                                    let missions = Int(day.missions)
                                    let isToday = idx == days.count - 1
                                    let barH: CGFloat = missions > 0
                                        ? max(8, 36 * (CGFloat(missions) / CGFloat(maxMissions)))
                                        : 4
                                    let fill: Color = missions == 0
                                        ? palette.track
                                        : (isToday ? palette.running : palette.antigravity.opacity(0.68))

                                    VStack(spacing: 6) {
                                        Text(missions > 0 ? "\(missions)" : " ")
                                            .herdallText(.caption, weight: .semibold, design: .monospaced)
                                            .monospacedDigit()
                                            .foregroundStyle(isToday ? palette.running : palette.textMuted)

                                        RoundedRectangle(cornerRadius: 3.5, style: .continuous)
                                            .fill(fill)
                                            .frame(maxWidth: .infinity)
                                            .frame(height: barH)

                                        Text(String(day.dayLabel.prefix(1)).uppercased())
                                            .herdallText(.caption, weight: isToday ? .bold : .medium, design: .monospaced)
                                            .foregroundStyle(isToday ? palette.textPrimary : palette.textMuted)

                                        Circle()
                                            .fill(isToday ? palette.running : Color.clear)
                                            .frame(width: 4.5, height: 4.5)
                                    }
                                    .frame(maxWidth: .infinity)
                                    .accessibilityElement(children: .ignore)
                                    .accessibilityLabel("\(day.dayLabel): \(missions) \(missions == 1 ? "mission" : "missions")")
                                }
                            }
                        }
                        .padding(.horizontal, 20)
                        .padding(.vertical, 16)
                        // Dense chart: day columns scale with text size, capped so 7 columns still fit.
                        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
                    }

                    if !visibleQuotas.isEmpty {
                        Rectangle().fill(palette.hairline).frame(height: 1)

                        VStack(alignment: .leading, spacing: 10) {
                            Text(L10n.activityUsagePerAgent)
                                .herdallText(.caption, weight: .semibold)
                                .tracking(0.8)
                                .foregroundStyle(palette.textMuted)

                            ForEach(Array(visibleQuotas.enumerated()), id: \.offset) { _, pair in
                                let q = pair.0
                                let windows = pair.1
                                let stale = q.isStale(nowMs: nowMs)
                                let age = q.staleAgeLabel(nowMs: nowMs)
                                // Agent and readings share a row while they fit; with three windows
                                // (5h, 7d, spend) or large text they move under the agent, then stack.
                                ViewThatFits(in: .horizontal) {
                                    HStack(spacing: 8) {
                                        flightLogAgentLabel(q)
                                        Spacer(minLength: 6)
                                        flightLogReadings(windows, stale: stale, age: age, nowMs: nowMs, stacked: false)
                                    }
                                    VStack(alignment: .leading, spacing: 4) {
                                        flightLogAgentLabel(q)
                                        flightLogReadings(windows, stale: stale, age: age, nowMs: nowMs, stacked: false)
                                    }
                                    VStack(alignment: .leading, spacing: 4) {
                                        flightLogAgentLabel(q)
                                        flightLogReadings(windows, stale: stale, age: age, nowMs: nowMs, stacked: true)
                                    }
                                }
                                .accessibilityElement(children: .combine)
                                .accessibilityLabel(q.accessibilityDescription(nowMs: nowMs))
                            }
                        }
                        .padding(.horizontal, 20)
                        .padding(.vertical, 16)
                        // Dense quota rows: scale with text size, capped at accessibility2 like the other instrument rows.
                        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .scrollBounceBehavior(.basedOnSize)
        }
    }

    private func flightLogAgentLabel(_ q: AgentQuota) -> some View {
        HStack(spacing: 8) {
            if let glyph = AgentBrandGlyph.resolve(agentRaw: q.agentRawName) {
                AgentBrandIconView(glyph: glyph, tint: palette.agentColor(q.agent), size: 13.5)
                    .accessibilityHidden(true)
            }
            Text(q.agent.displayName)
                .herdallText(.bodySmall, weight: .semibold)
                .foregroundStyle(palette.textPrimary)
        }
    }

    private func flightLogReadings(_ windows: [QuotaWindow], stale: Bool, age: String?, nowMs: Int64, stacked: Bool) -> some View {
        QuotaWindowReadings(
            windows: windows,
            stale: stale,
            nowMs: nowMs,
            palette: palette,
            staleAgeLabel: age,
            labelSize: 11,
            pctSize: 12,
            pctWeight: .bold,
            stacked: stacked
        )
    }
}

