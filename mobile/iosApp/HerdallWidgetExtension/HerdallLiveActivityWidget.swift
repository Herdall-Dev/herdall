import ActivityKit
import AppIntents
import SwiftUI
import WidgetKit

struct HerdallLiveActivityWidget: Widget {
    var body: some WidgetConfiguration {
        makeHerdallActivityConfiguration()
    }
}

@available(iOS 18.0, *)
struct HerdallLiveActivityWidgetV18: Widget {
    var body: some WidgetConfiguration {
        makeHerdallActivityConfiguration()
            .supplementalActivityFamilies([.small])
    }
}

private func makeHerdallActivityConfiguration() -> some WidgetConfiguration {
    ActivityConfiguration(for: HerdallActivityAttributes.self) { context in
        let resolvedHostName = context.state.hostName?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty == false
            ? (context.state.hostName ?? context.attributes.hostName)
            : context.attributes.hostName
        Group {
            if #available(iOS 18.0, *) {
                AdaptiveLockScreenBannerV18(
                    hostName: resolvedHostName,
                    state: context.state,
                    isStale: context.isStale
                )
            } else {
                LockScreenMissionBanner(
                    hostName: resolvedHostName,
                    state: context.state,
                    isStale: context.isStale
                )
            }
        }
        .liveActivityTypeCap()
        .widgetURL(URL(string: context.state.deepLinkUri))
        .activityBackgroundTint(WidgetColors.canvas)
        .activitySystemActionForegroundColor(WidgetColors.textPrimary)
    } dynamicIsland: { context in
        let state = context.state
        let accent = WidgetColors.accent(for: state, isStale: context.isStale)
        let startDate = state.startedAtMs > 0
            ? Date(timeIntervalSince1970: Double(state.startedAtMs) / 1000.0)
            : nil

        return DynamicIsland {
            DynamicIslandExpandedRegion(.leading) {
                HStack(spacing: 6) {
                    Circle()
                        .fill(accent)
                        .frame(width: 8, height: 8)
                    WidgetAgentBadge(
                        shortTag: state.headlineAgent,
                        harnessName: state.harnessName,
                        boxSize: 20,
                        iconSize: 12,
                        cornerRadius: 5
                    )
                    Text(state.harnessName)
                        .herdallFont(11, weight: .medium)
                        .foregroundStyle(WidgetColors.textSecondary)
                        .lineLimit(1)
                }
                .liveActivityTypeCap()
            }

            DynamicIslandExpandedRegion(.trailing) {
                HStack(spacing: 6) {
                    if context.isStale {
                        Text(L10n.lockRefresh)
                            .herdallFont(11, weight: .bold, design: .monospaced)
                            .foregroundStyle(WidgetColors.textMuted)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(WidgetColors.track, in: Capsule())
                    } else if state.phase == "completed" {
                        HStack(spacing: 3) {
                            Image(systemName: "checkmark.circle.fill")
                            Text(formatStaticElapsed(startMs: state.startedAtMs, endMs: state.updatedAtMs))
                        }
                        .herdallFont(11, weight: .bold, design: .rounded)
                        .monospacedDigit()
                        .foregroundStyle(WidgetColors.running)
                    } else {
                        if state.waitingCount > 0 {
                            countChip(icon: "hand.raised.fill", count: state.waitingCount, tint: WidgetColors.waiting)
                        }
                        if state.errorCount > 0 {
                            countChip(icon: "exclamationmark.triangle.fill", count: state.errorCount, tint: WidgetColors.error)
                        }
                        if let startDate {
                            LiveTimerText(startDate: startDate, size: 12)
                        } else if state.runningCount > 0 {
                            countChip(icon: "sparkles", count: state.runningCount, tint: WidgetColors.running)
                        }
                    }
                }
                .liveActivityTypeCap()
            }

            DynamicIslandExpandedRegion(.bottom) {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(state.headlineProject)
                            .herdallFont(14, weight: .semibold)
                            .foregroundStyle(WidgetColors.textPrimary)
                            .lineLimit(1)
                        Spacer(minLength: 4)
                        if let metric = state.heroMetric, !metric.isEmpty {
                            Text(metric)
                                .herdallFont(13, weight: .bold, design: .rounded)
                                .monospacedDigit()
                                .foregroundStyle(accent)
                                .lineLimit(1)
                        } else {
                            let resolvedHost = state.hostName?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty == false
                                ? (state.hostName ?? context.attributes.hostName)
                                : context.attributes.hostName
                            Text(resolvedHost)
                                .herdallFont(10, design: .monospaced)
                                .foregroundStyle(WidgetColors.textMuted)
                                .lineLimit(1)
                        }
                    }

                    headlineDetailRow(state: state, accent: accent)

                    LiveProgressTrack(
                        steps: state.steps,
                        progressFraction: state.progressFraction,
                        accent: accent,
                        showLabels: false
                    )

                    if #available(iOS 17.0, *), state.isAttention && !context.isStale {
                        let resolvedHost = state.hostName?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty == false
                            ? (state.hostName ?? context.attributes.hostName)
                            : context.attributes.hostName
                        safeTriageActionRow(state: state, hostName: resolvedHost)
                    }
                }
                .liveActivityTypeCap()
            }
        } compactLeading: {
            HStack(spacing: 4) {
                Circle()
                    .fill(accent)
                    .frame(width: 7, height: 7)
                if let glyph = AgentBrandGlyph.fromShortTag(state.headlineAgent, harnessName: state.harnessName) {
                    AgentBrandIconView(
                        glyph: glyph,
                        tint: WidgetColors.agentTint(state.headlineAgent),
                        size: 13
                    )
                } else {
                    Text(state.headlineAgent)
                        .herdallFont(11, weight: .bold, design: .monospaced)
                        .foregroundStyle(WidgetColors.textPrimary)
                }
            }
            .liveActivityTypeCap()
        } compactTrailing: {
            HStack(spacing: 3) {
                Image(systemName: compactIconName(state, isStale: context.isStale))
                    .herdallFont(10, weight: .bold)
                Text(context.isStale ? L10n.lockRefresh : state.compactChipText)
                    .herdallFont(11, weight: .bold, design: .rounded)
                    .monospacedDigit()
                    .lineLimit(1)
            }
            .foregroundStyle(accent)
            .liveActivityTypeCap()
        } minimal: {
            ZStack {
                Circle()
                    .fill(accent.opacity(0.22))
                Image(systemName: compactIconName(state, isStale: context.isStale))
                    .herdallFont(10, weight: .bold)
                    .foregroundStyle(accent)
            }
            .liveActivityTypeCap()
        }
        .widgetURL(URL(string: state.deepLinkUri))
        .keylineTint(accent)
    }
}

/// "Decide on {host}" for VoiceOver; the widget does not link HerdallShared, so this mirrors
/// `deferActionAccessibilityLabel` (placeholder or blank names fall back to "your computer").
private func deferAccessibilityLabel(hostName: String?) -> String {
    let trimmed = hostName?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
    let placeholders: Set<String> = ["herdall host", "this mac"]
    let name = trimmed.isEmpty || placeholders.contains(trimmed.lowercased()) ? "your computer" : trimmed
    return "Decide on \(name)"
}

/// `hostName` is the resolved host (`state.hostName ?? attributes.hostName`): APNs content-state
/// updates carry no host name, so `state.hostName` alone is nil after a remote push.
@available(iOS 17.0, *)
@ViewBuilder
private func safeTriageActionRow(state: HerdallActivityAttributes.ContentState, hostName: String) -> some View {
    // SACRED RED LINE: ONLY Decide on computer (Defer) and Mute — NEVER 1-tap Allow from Lock Screen/Dynamic Island!
    HStack(spacing: 8) {
        if let gid = state.gateId, !gid.isEmpty,
           let dig = state.payloadDigest, !dig.isEmpty
        {
            Button(intent: DeferGateLiveIntent(gateId: gid, payloadDigest: dig, hostId: state.hostId)) {
                HStack(spacing: 4) {
                    Image(systemName: "laptopcomputer")
                        .herdallFont(10.5, weight: .semibold)
                        .accessibilityHidden(true)
                    Text(L10n.lockDecideOnComputer)
                        .herdallFont(11, weight: .semibold)
                        .lineLimit(2)
                        .minimumScaleFactor(0.9)
                }
                .foregroundStyle(WidgetColors.textPrimary)
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(WidgetColors.track, in: Capsule())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(deferAccessibilityLabel(hostName: hostName))
        }

        Button(intent: MuteSessionLiveIntent(sessionKey: state.sessionKey, hostId: state.hostId)) {
            HStack(spacing: 4) {
                Image(systemName: "bell.slash")
                    .herdallFont(10.5, weight: .semibold)
                Text(L10n.lockMute)
                    .herdallFont(11, weight: .semibold)
            }
            .foregroundStyle(WidgetColors.textSecondary)
            .padding(.horizontal, 10)
            .padding(.vertical, 5)
            .background(WidgetColors.track.opacity(0.85), in: Capsule())
        }
        .buttonStyle(.plain)

        Spacer(minLength: 0)
    }
    .padding(.top, 2)
}

@available(iOS 18.0, *)
private struct AdaptiveLockScreenBannerV18: View {
    @Environment(\.activityFamily) private var activityFamily
    let hostName: String
    let state: HerdallActivityAttributes.ContentState
    let isStale: Bool

    var body: some View {
        switch activityFamily {
        case .small:
            CompactWatchBanner(state: state, isStale: isStale)
        default:
            LockScreenMissionBanner(hostName: hostName, state: state, isStale: isStale)
        }
    }
}

private struct CompactWatchBanner: View {
    let state: HerdallActivityAttributes.ContentState
    let isStale: Bool

    var body: some View {
        let accent = WidgetColors.accent(for: state, isStale: isStale)
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Circle()
                    .fill(accent)
                    .frame(width: 7, height: 7)
                if let glyph = AgentBrandGlyph.fromShortTag(state.headlineAgent, harnessName: state.harnessName) {
                    AgentBrandIconView(
                        glyph: glyph,
                        tint: WidgetColors.agentTint(state.headlineAgent),
                        size: 12
                    )
                } else {
                    Text(state.headlineAgent)
                        .herdallFont(10, weight: .bold, design: .monospaced)
                        .foregroundStyle(WidgetColors.agentTint(state.headlineAgent))
                }
                Text(state.headlineProject)
                    .herdallFont(12, weight: .semibold)
                    .foregroundStyle(WidgetColors.textPrimary)
                    .lineLimit(1)
                Spacer(minLength: 4)
                Text(isStale ? L10n.lockRefresh : (state.heroMetric ?? state.compactChipText))
                    .herdallFont(11, weight: .bold, design: .rounded)
                    .monospacedDigit()
                    .foregroundStyle(accent)
                    .lineLimit(1)
            }

            LiveProgressTrack(
                steps: state.steps,
                progressFraction: state.progressFraction,
                accent: accent,
                showLabels: false
            )
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
    }
}

private struct LockScreenMissionBanner: View {
    let hostName: String
    let state: HerdallActivityAttributes.ContentState
    let isStale: Bool

    var body: some View {
        let accent = WidgetColors.accent(for: state, isStale: isStale)
        let startDate = state.startedAtMs > 0
            ? Date(timeIntervalSince1970: Double(state.startedAtMs) / 1000.0)
            : nil

        VStack(alignment: .leading, spacing: 10) {
            // Top bar: status dot + host + live timer/stale + multi-session counters
            HStack(spacing: 8) {
                Circle()
                    .fill(accent)
                    .frame(width: 8, height: 8)
                Text("HERDALL · \(hostName)")
                    .herdallFont(11, weight: .bold, design: .monospaced)
                    .foregroundStyle(WidgetColors.textSecondary)
                    .lineLimit(1)

                Spacer(minLength: 6)

                if isStale {
                    Text(L10n.lockOpenToRefresh)
                        .herdallFont(11, weight: .bold, design: .monospaced)
                        .foregroundStyle(WidgetColors.textMuted)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(WidgetColors.track, in: Capsule())
                } else {
                    HStack(spacing: 8) {
                        if state.phase == "completed" {
                            HStack(spacing: 3) {
                                Image(systemName: "checkmark.circle.fill")
                                    .herdallFont(10, weight: .bold)
                                Text(formatStaticElapsed(startMs: state.startedAtMs, endMs: state.updatedAtMs))
                                    .herdallFont(11, weight: .semibold, design: .monospaced)
                                    .monospacedDigit()
                            }
                            .foregroundStyle(WidgetColors.running)
                        } else {
                            if state.runningCount + state.waitingCount + state.errorCount > 1 {
                                if state.runningCount > 0 {
                                    countChip(icon: "sparkles", count: state.runningCount, tint: WidgetColors.running)
                                }
                                if state.waitingCount > 0 {
                                    countChip(icon: "hand.raised.fill", count: state.waitingCount, tint: WidgetColors.waiting)
                                }
                                if state.errorCount > 0 {
                                    countChip(icon: "exclamationmark.triangle.fill", count: state.errorCount, tint: WidgetColors.error)
                                }
                            }
                            if let startDate {
                                LiveTimerText(startDate: startDate, size: 11)
                            }
                        }
                    }
                }
            }

            // Multi-session prioritized queue rows when 2+ active/waiting sessions exist (Phase 4)
            if let items = state.queueItems, items.count > 1, !isStale {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(Array(items.prefix(3).enumerated()), id: \.offset) { _, row in
                        let rowContent = HStack(spacing: 8) {
                            Text(row.badgeLabel)
                                .herdallFont(11, weight: .bold)
                                .foregroundStyle(queueBadgeTint(row.badgeKind))
                                .frame(minWidth: 46, alignment: .leading)
                                .lineLimit(1)
                            Text("\(row.agentName) · \(row.summary)")
                                .herdallFont(12.5, weight: .medium)
                                .foregroundStyle(WidgetColors.textPrimary)
                                .lineLimit(1)
                            Spacer(minLength: 4)
                            if let expMs = row.expiresAtMs, expMs > 0 {
                                let targetDate = Date(timeIntervalSince1970: Double(expMs) / 1000.0)
                                Text(timerInterval: Date()...max(Date(), targetDate), countsDown: true)
                                    .herdallFont(11, weight: .semibold, design: .monospaced)
                                    .monospacedDigit()
                                    .foregroundStyle(WidgetColors.waiting)
                                    .lineLimit(1)
                            }
                        }
                        if let url = URL(string: row.deepLinkUri) {
                            Link(destination: url) { rowContent }
                        } else {
                            rowContent
                        }
                    }
                }
                .padding(.vertical, 2)

                if state.runningCount > 0 || state.waitingCount > 0 {
                    let parts = [
                        state.runningCount > 0 ? L10n.lockAgentsRunningCount(state.runningCount) : nil,
                        state.waitingCount > 0 ? L10n.lockOpenToApprove : nil,
                    ].compactMap { $0 }
                    if !parts.isEmpty {
                        Text(parts.joined(separator: " · "))
                            .herdallFont(11, weight: .medium)
                            .foregroundStyle(WidgetColors.textSecondary)
                            .lineLimit(1)
                    }
                }
            } else {
                // Single-session spotlight row: agent mark + title/detail + hero metric
                HStack(alignment: .center, spacing: 10) {
                    WidgetAgentBadge(
                        shortTag: state.headlineAgent,
                        harnessName: state.harnessName,
                        boxSize: 28,
                        iconSize: 16,
                        cornerRadius: 8
                    )

                    VStack(alignment: .leading, spacing: 2) {
                        Text(state.headlineProject)
                            .herdallFont(15, weight: .semibold)
                            .foregroundStyle(WidgetColors.textPrimary)
                            .lineLimit(1)
                        headlineDetailRow(state: state, accent: accent)
                    }

                    Spacer(minLength: 6)

                    if let metric = state.heroMetric, !metric.isEmpty {
                        Text(metric)
                            .herdallFont(16, weight: .bold, design: .rounded)
                            .monospacedDigit()
                            .foregroundStyle(accent)
                            .lineLimit(1)
                    } else if state.phase == "completed" {
                        Text("DONE")
                            .herdallFont(11, weight: .bold, design: .monospaced)
                            .foregroundStyle(WidgetColors.running)
                            .padding(.horizontal, 7)
                            .padding(.vertical, 3)
                            .background(WidgetColors.running.opacity(0.18), in: Capsule())
                    } else if state.isAttention {
                        Image(systemName: compactIconName(state, isStale: isStale))
                            .herdallFont(15, weight: .bold)
                            .foregroundStyle(accent)
                    }
                }

                // Bottom visual progress bar / segmented steps
                LiveProgressTrack(
                    steps: state.steps,
                    progressFraction: state.progressFraction,
                    accent: accent,
                    showLabels: state.steps.count <= 4
                )

                if state.isAttention && !isStale {
                    Text(L10n.lockOpenToApprove)
                        .herdallFont(11, weight: .medium)
                        .foregroundStyle(WidgetColors.textSecondary)
                }
            }

            if #available(iOS 17.0, *), state.isAttention && !isStale {
                safeTriageActionRow(state: state, hostName: hostName)
            }
        }
        .padding(14)
    }

    private func queueBadgeTint(_ kind: String) -> Color {
        switch kind {
        case "high", "error": return WidgetColors.error
        case "low", "running": return WidgetColors.running
        case "question": return WidgetColors.antigravity
        default: return WidgetColors.waiting
        }
    }
}

private struct LiveProgressTrack: View {
    let steps: [HerdallActivityAttributes.StepItem]
    let progressFraction: Double?
    let accent: Color
    let showLabels: Bool

    var body: some View {
        if steps.count >= 2 {
            VStack(spacing: 4) {
                HStack(spacing: 4) {
                    ForEach(Array(steps.enumerated()), id: \.offset) { _, step in
                        RoundedRectangle(cornerRadius: 3, style: .continuous)
                            .fill(stepColor(step.state))
                            .frame(height: 5)
                    }
                }
                if showLabels {
                    HStack(spacing: 4) {
                        ForEach(Array(steps.enumerated()), id: \.offset) { _, step in
                            Text(step.label)
                                .herdallFont(9, weight: step.state == "active" ? .bold : .medium, design: .monospaced)
                                .foregroundStyle(stepLabelColor(step.state))
                                .lineLimit(1)
                                .frame(maxWidth: .infinity)
                        }
                    }
                }
            }
        } else if let fraction = progressFraction {
            let clamped = max(0.04, min(1.0, fraction))
            GeometryReader { geo in
                ZStack(alignment: .leading) {
                    RoundedRectangle(cornerRadius: 3, style: .continuous)
                        .fill(WidgetColors.track)
                    RoundedRectangle(cornerRadius: 3, style: .continuous)
                        .fill(accent)
                        .frame(width: max(8, geo.size.width * clamped))
                }
            }
            .frame(height: 5)
        }
    }

    private func stepColor(_ state: String) -> Color {
        switch state {
        case "done": return WidgetColors.running
        case "active": return accent
        case "error": return WidgetColors.error
        default: return WidgetColors.track
        }
    }

    private func stepLabelColor(_ state: String) -> Color {
        switch state {
        case "active": return accent
        case "error": return WidgetColors.error
        case "done": return WidgetColors.textSecondary
        default: return WidgetColors.textMuted
        }
    }
}

private func countChip(icon: String, count: Int, tint: Color) -> some View {
    HStack(spacing: 3) {
        Image(systemName: icon)
            .herdallFont(10, weight: .bold)
        Text("\(count)")
            .herdallFont(11, weight: .bold, design: .rounded)
            .monospacedDigit()
    }
    .foregroundStyle(tint)
}

@ViewBuilder
private func headlineDetailRow(state: HerdallActivityAttributes.ContentState, accent: Color) -> some View {
    if isChecklistProgressState(state) {
        HStack(spacing: 4) {
            Image(systemName: "checklist")
                .herdallFont(11, weight: .semibold)
                .foregroundStyle(state.isAttention ? accent : WidgetColors.textMuted)
            Text(state.headlineDetail)
                .herdallFont(12.5, weight: .medium)
                .foregroundStyle(state.isAttention ? accent : WidgetColors.textSecondary)
                .lineLimit(1)
        }
    } else {
        Text(state.headlineDetail)
            .herdallFont(12, design: .monospaced)
            .foregroundStyle(state.isAttention ? accent : WidgetColors.textSecondary)
            .lineLimit(1)
    }
}

private func isStepFractionChip(_ text: String) -> Bool {
    let parts = text.split(separator: "/", omittingEmptySubsequences: false)
    guard parts.count == 2,
          !parts[0].isEmpty, !parts[1].isEmpty,
          parts[0].allSatisfy({ $0.isASCII && $0.isNumber }),
          parts[1].allSatisfy({ $0.isASCII && $0.isNumber }),
          let completed = Int(parts[0]),
          let total = Int(parts[1])
    else { return false }
    return total > 0 && completed <= total
}

private func isChecklistProgressState(_ state: HerdallActivityAttributes.ContentState) -> Bool {
    guard state.phase == "running",
          !state.isAttention,
          state.steps.isEmpty,
          let metric = state.heroMetric
    else { return false }
    return isStepFractionChip(metric)
}

private func compactIconName(_ state: HerdallActivityAttributes.ContentState, isStale: Bool) -> String {
    if isStale { return "clock.arrow.circlepath" }
    if state.phase == "completed" { return "checkmark.circle.fill" }
    if state.errorCount > 0 || state.phase == "error" { return "exclamationmark.triangle.fill" }
    if state.waitingCount > 0 || state.phase == "waiting" { return "hand.raised.fill" }
    if isChecklistProgressState(state) && state.heroMetric == state.compactChipText {
        return "checklist"
    }
    return "sparkles"
}

private func formatStaticElapsed(startMs: Int64, endMs: Int64) -> String {
    guard startMs > 0, endMs >= startMs else { return "Done" }
    let sec = max(0, Int((endMs - startMs) / 1000))
    if sec < 3600 {
        let m = sec / 60
        let s = sec % 60
        return String(format: "%02d:%02d", m, s)
    }
    let h = sec / 3600
    let m = (sec % 3600) / 60
    return "\(h)h \(m)m"
}

private enum WidgetColors {
    // Synced with verified WCAG AA Instrument dark tokens
    static let canvas = Color(red: 0x0A / 255.0, green: 0x0B / 255.0, blue: 0x0E / 255.0)
    static let track = Color.white.opacity(0.12)
    static let textPrimary = Color(red: 0xF4 / 255.0, green: 0xF5 / 255.0, blue: 0xF7 / 255.0)
    static let textSecondary = Color(red: 0xA5 / 255.0, green: 0xAE / 255.0, blue: 0xBC / 255.0)
    static let textMuted = Color(red: 0x84 / 255.0, green: 0x8E / 255.0, blue: 0x9F / 255.0)
    static let running = Color(red: 0x34 / 255.0, green: 0xD3 / 255.0, blue: 0x99 / 255.0)
    static let waiting = Color(red: 0xFB / 255.0, green: 0xBF / 255.0, blue: 0x24 / 255.0)
    static let error = Color(red: 0xF8 / 255.0, green: 0x71 / 255.0, blue: 0x71 / 255.0)
    static let antigravity = Color(red: 0x38 / 255.0, green: 0xBD / 255.0, blue: 0xF8 / 255.0)
    static let claude = Color(red: 0xE8 / 255.0, green: 0x92 / 255.0, blue: 0x74 / 255.0)
    static let grok = Color(red: 0xB5 / 255.0, green: 0x9B / 255.0, blue: 0xFA / 255.0)

    static func accent(for state: HerdallActivityAttributes.ContentState, isStale: Bool) -> Color {
        if isStale { return textMuted }
        if state.phase == "completed" { return running }
        if state.errorCount > 0 || state.phase == "error" { return error }
        if state.waitingCount > 0 || state.phase == "waiting" { return waiting }
        return running
    }

    static func agentTint(_ shortTag: String) -> Color {
        switch shortTag.uppercased() {
        case "AG", "GM": return antigravity
        case "CL": return claude
        case "GK", "OC": return grok
        case "CX", "WS", "RN": return running
        case "CN": return waiting
        default: return antigravity
        }
    }
}

private struct WidgetAgentBadge: View {
    let shortTag: String
    let harnessName: String
    let boxSize: CGFloat
    let iconSize: CGFloat
    let cornerRadius: CGFloat

    var body: some View {
        let tint = WidgetColors.agentTint(shortTag)
        ZStack {
            if let glyph = AgentBrandGlyph.fromShortTag(shortTag, harnessName: harnessName) {
                AgentBrandIconView(glyph: glyph, tint: tint, size: iconSize)
            } else {
                Text(shortTag)
                    // fixed-size glyph: the text tag stands in for the fixed-size brand mark and must fit the fixed badge box.
                    .font(.system(size: max(9.5, boxSize * 0.4), weight: .bold, design: .monospaced))
                    .foregroundStyle(tint)
            }
        }
        .frame(width: boxSize, height: boxSize)
        .background(
            tint.opacity(0.18),
            in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
        )
        .overlay(
            RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                .strokeBorder(tint.opacity(0.32), lineWidth: 1)
        )
    }
}

/// The running timer. `Text(_:style: .timer)` takes all the width it is offered, so its frame stays
/// bounded; the bounds scale with the text so a long run such as "1:23:45" is not cut off at larger sizes.
private struct LiveTimerText: View {
    let startDate: Date
    let size: CGFloat
    @ScaledMetric private var minWidth: CGFloat
    @ScaledMetric private var maxWidth: CGFloat

    init(startDate: Date, size: CGFloat) {
        self.startDate = startDate
        self.size = size
        let style = Font.TextStyle.herdallStyle(for: size)
        _minWidth = ScaledMetric(wrappedValue: 34, relativeTo: style)
        _maxWidth = ScaledMetric(wrappedValue: 64, relativeTo: style)
    }

    var body: some View {
        Text(startDate, style: .timer)
            .herdallFont(size, weight: .semibold, design: .monospaced)
            .monospacedDigit()
            .foregroundStyle(WidgetColors.textSecondary)
            .multilineTextAlignment(.trailing)
            .frame(minWidth: minWidth, maxWidth: maxWidth, alignment: .trailing)
    }
}

// MARK: - Dynamic Type

// The widget target does not compile Herdall/Theme, so it carries a file-private copy of the app's
// `herdallFont` primitive (Herdall/Theme/HerdallTheme.swift). Keep the two in step.

/// Scales a fixed design size with Dynamic Type while keeping it pixel-identical at the default size.
private struct HerdallScaledFont: ViewModifier {
    @ScaledMetric private var size: CGFloat
    private let weight: Font.Weight
    private let design: Font.Design

    init(size: CGFloat, weight: Font.Weight, design: Font.Design, relativeTo style: Font.TextStyle) {
        _size = ScaledMetric(wrappedValue: size, relativeTo: style)
        self.weight = weight
        self.design = design
    }

    func body(content: Content) -> some View {
        content.font(.system(size: size, weight: weight, design: design))
    }
}

extension View {
    /// A design size that follows the reader's text size. Use it in place of `.font(.system(size:))`,
    /// which never scales.
    func herdallFont(
        _ size: CGFloat,
        weight: Font.Weight = .regular,
        design: Font.Design = .default,
        relativeTo style: Font.TextStyle? = nil
    ) -> some View {
        modifier(HerdallScaledFont(
            size: size,
            weight: weight,
            design: design,
            relativeTo: style ?? .herdallStyle(for: size)
        ))
    }

    /// The system gives Live Activities and Dynamic Island regions fixed bounds, so their text follows
    /// the reader's size only up to xxLarge. Apply it at the root of every presentation.
    func liveActivityTypeCap() -> some View {
        dynamicTypeSize(...DynamicTypeSize.xxLarge)
    }
}

extension Font.TextStyle {
    /// The text style each design size scales with.
    static func herdallStyle(for size: CGFloat) -> Font.TextStyle {
        switch size {
        case ..<11.25: return .caption2
        case ..<12.25: return .caption
        case ..<13.5: return .footnote
        case ..<15.5: return .subheadline
        case ..<17.5: return .body
        case ..<21: return .title3
        case ..<26: return .title2
        case ..<32: return .title
        default: return .largeTitle
        }
    }
}
