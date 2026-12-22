import AppKit
import CoreImage.CIFilterBuiltins
import HerdallMacCore
import SwiftUI

struct MacPalette {
    let isDark: Bool
    let canvas: Color
    let surface: Color
    let surfaceElevated: Color
    let inset: Color
    let hairline: Color
    let hairlineStrong: Color
    let track: Color
    let textPrimary: Color
    let textSecondary: Color
    let textMuted: Color
    let running: Color
    let waiting: Color
    let error: Color
    let idle: Color
    let stale: Color
    let antigravity: Color
    let claude: Color
    let grok: Color

    var pillTintOpacity: Double { isDark ? 0.14 : 0.10 }

    /// Verified WCAG AA (>= 4.83:1 on all surface/elevated pairs) Instrument dark palette.
    static let dark = MacPalette(
        isDark: true,
        canvas: Color(hex: 0x0A0B0E),
        surface: Color(hex: 0x12141A),
        surfaceElevated: Color(hex: 0x1A1D26),
        inset: Color(hex: 0x0E1015),
        hairline: Color.white.opacity(0.08),
        hairlineStrong: Color.white.opacity(0.14),
        track: Color.white.opacity(0.11),
        textPrimary: Color(hex: 0xF4F5F7),
        textSecondary: Color(hex: 0xA5AEBC),
        textMuted: Color(hex: 0x848E9F),
        running: Color(hex: 0x34D399),
        waiting: Color(hex: 0xFBBF24),
        error: Color(hex: 0xF87171),
        idle: Color(hex: 0x8E95A5),
        stale: Color(hex: 0x747E90),
        antigravity: Color(hex: 0x38BDF8),
        claude: Color(hex: 0xE89274),
        grok: Color(hex: 0xB59BFA)
    )

    /// Verified WCAG AA (>= 4.72:1 on canvas, surface, inset, and 10% tinted pills) Instrument light palette.
    static let light = MacPalette(
        isDark: false,
        canvas: Color(hex: 0xF5F5F3),
        surface: Color(hex: 0xFFFFFF),
        surfaceElevated: Color(hex: 0xECECE8),
        inset: Color(hex: 0xF0F0EC),
        hairline: Color(hex: 0x111318, alpha: 0.08),
        hairlineStrong: Color(hex: 0x111318, alpha: 0.15),
        track: Color(hex: 0x111318, alpha: 0.10),
        textPrimary: Color(hex: 0x111318),
        textSecondary: Color(hex: 0x4A5160),
        textMuted: Color(hex: 0x5A6272),
        running: Color(hex: 0x046C4E),
        waiting: Color(hex: 0x9A4108),
        error: Color(hex: 0xB91C1C),
        idle: Color(hex: 0x5A6272),
        stale: Color(hex: 0x666F80),
        antigravity: Color(hex: 0x0369A1),
        claude: Color(hex: 0xB44B27),
        grok: Color(hex: 0x6D28D9)
    )

    static func forScheme(_ scheme: ColorScheme) -> MacPalette {
        scheme == .dark ? .dark : .light
    }

    func statusColor(_ status: SessionStatus) -> Color {
        switch status {
        case .running: return running
        case .waitingInput: return waiting
        case .error: return error
        case .idle: return idle
        case .stale, .ended: return stale
        }
    }

    func agentColor(_ agent: AgentKind) -> Color {
        switch agent {
        case .antigravity, .gemini: return antigravity
        case .claude: return claude
        case .grok, .opencode: return grok
        case .codex, .windsurf, .custom: return running
        case .cline: return waiting
        }
    }

    func sessionAccent(_ session: SessionSnapshot) -> Color {
        if let raw = session.run?.accent?.lowercased() {
            switch raw {
            case "emerald", "green": return running
            case "cyan", "sky", "blue": return antigravity
            case "violet", "purple": return grok
            case "amber", "orange": return waiting
            case "coral", "red", "rose": return claude
            default: break
            }
        }
        return agentColor(session.agent)
    }

    func contextTone(usedPct: Int) -> Color {
        if usedPct >= 90 { return error }
        if usedPct >= 75 { return waiting }
        return antigravity
    }

    func quotaTone(remainingPct: Int) -> Color {
        if remainingPct <= 10 { return error }
        if remainingPct <= 25 { return waiting }
        return running
    }
}

extension Color {
    init(hex: UInt32, alpha: Double = 1.0) {
        let r = Double((hex >> 16) & 0xFF) / 255.0
        let g = Double((hex >> 8) & 0xFF) / 255.0
        let b = Double(hex & 0xFF) / 255.0
        self.init(.sRGB, red: r, green: g, blue: b, opacity: alpha)
    }
}

enum MacFormatting {
    static func relativeAge(timestampMs: Int64, nowMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)) -> String {
        guard timestampMs > 0 else { return "—" }
        let deltaSec = max(0, (nowMs - timestampMs) / 1000)
        if deltaSec < 5 { return "now" }
        if deltaSec < 60 { return "\(deltaSec)s" }
        let mins = deltaSec / 60
        if mins < 60 { return "\(mins)m" }
        let hrs = mins / 60
        if hrs < 24 { return "\(hrs)h" }
        return "\(hrs / 24)d"
    }

    static func dialClock(sinceMs: Int64, nowMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)) -> String {
        guard sinceMs > 0 else { return "00:00" }
        let deltaSec = max(0, (nowMs - sinceMs) / 1000)
        if deltaSec < 3600 {
            let mins = deltaSec / 60
            let secs = deltaSec % 60
            return String(format: "%02lld:%02lld", mins, secs)
        }
        let hrs = deltaSec / 3600
        if hrs < 24 {
            let mins = (deltaSec % 3600) / 60
            return "\(hrs)h \(mins)m"
        }
        return "\(hrs / 24)d \(hrs % 24)h"
    }

    static func durationMs(_ ms: Int64) -> String {
        if ms < 1000 { return "\(ms)ms" }
        let sec = Double(ms) / 1000.0
        if sec < 60.0 { return String(format: "%.1fs", sec) }
        let mins = Int(sec) / 60
        let rem = Int(sec) % 60
        return "\(mins)m \(rem)s"
    }

    static func clockTime(timestampMs: Int64) -> String {
        guard timestampMs > 0 else { return "--:--:--" }
        let date = Date(timeIntervalSince1970: Double(timestampMs) / 1000.0)
        return clockFormatter.string(from: date)
    }

    static func countdown(untilMs: Int64, nowMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)) -> String {
        let remSec = max(0, (untilMs - nowMs) / 1000)
        let mins = remSec / 60
        let secs = remSec % 60
        return String(format: "%02lld:%02lld", mins, secs)
    }

    private static let clockFormatter: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "HH:mm:ss"
        return f
    }()
}

// MARK: - Tactile Motion & Accessibility Primitives

struct MacInstrumentPressStyle: ButtonStyle {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed && !reduceMotion ? 0.96 : 1.0)
            .opacity(configuration.isPressed && reduceMotion ? 0.78 : 1.0)
            .animation(.easeOut(duration: 0.15), value: configuration.isPressed)
    }
}

struct MacPulsingDot: View {
    let color: Color
    let active: Bool
    var size: CGFloat = 7.5

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var dimmed = false

    var body: some View {
        let shouldPulse = active && !reduceMotion
        Circle()
            .fill(color)
            .frame(width: size, height: size)
            .opacity(shouldPulse && dimmed ? 0.42 : 1.0)
            .animation(
                shouldPulse ? .easeInOut(duration: 1.1).repeatForever(autoreverses: true) : .default,
                value: dimmed
            )
            .onAppear { dimmed = shouldPulse }
            .onChange(of: shouldPulse) { _, next in dimmed = next }
            .accessibilityHidden(true)
    }
}

struct MacAgentTileMark: View {
    let agent: AgentKind
    var surface: AgentSurface? = nil
    var harnessName: String? = nil
    var fallbackTag: String? = nil
    let tint: Color
    var boxSize: CGFloat = 34
    var iconSize: CGFloat = 18
    var cornerRadius: CGFloat = 10

    var body: some View {
        let glyph = AgentBrandGlyph.resolve(
            agentRaw: agent.rawValue,
            surfaceRaw: surface?.rawValue,
            harnessName: harnessName
        )
        ZStack {
            if let glyph {
                AgentBrandIconView(glyph: glyph, tint: tint, size: iconSize)
            } else {
                Text(fallbackTag ?? agent.shortTag)
                    .font(.system(size: max(10, boxSize * 0.35), weight: .bold, design: .monospaced))
                    .foregroundStyle(tint)
            }
        }
        .frame(width: boxSize, height: boxSize)
        .background(tint.opacity(0.14), in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                .strokeBorder(tint.opacity(0.28), lineWidth: 1)
        )
        .accessibilityHidden(true)
    }
}

struct MacAgentInlineGlyph: View {
    let session: SessionSnapshot
    let tint: Color
    var size: CGFloat = 13

    var body: some View {
        if let glyph = AgentBrandGlyph.resolve(
            agentRaw: session.agent.rawValue,
            surfaceRaw: session.surface.rawValue,
            harnessName: session.harnessDisplayName
        ) {
            AgentBrandIconView(glyph: glyph, tint: tint, size: size)
        } else {
            Text(session.harnessBadge)
                .font(.system(size: max(10, size - 2), weight: .bold, design: .monospaced))
                .foregroundStyle(tint)
        }
    }
}

struct MacInstrumentStatusIcon: View {
    let status: SessionStatus
    let isCompleted: Bool
    let color: Color
    var size: CGFloat = 11

    var body: some View {
        Group {
            if isCompleted {
                Image(systemName: "checkmark")
                    .font(.system(size: size, weight: .bold))
                    .foregroundStyle(color)
            } else {
                switch status {
                case .waitingInput:
                    Image(systemName: "hand.raised.fill")
                        .font(.system(size: size, weight: .semibold))
                        .foregroundStyle(color)
                case .error:
                    Image(systemName: "exclamationmark.triangle.fill")
                        .font(.system(size: size, weight: .semibold))
                        .foregroundStyle(color)
                case .stale:
                    Image(systemName: "clock.badge.exclamationmark")
                        .font(.system(size: size, weight: .semibold))
                        .foregroundStyle(color)
                case .running:
                    MacPulsingDot(color: color, active: true, size: max(7, size - 3))
                case .idle, .ended:
                    Circle()
                        .fill(color)
                        .frame(width: max(6, size - 4), height: max(6, size - 4))
                }
            }
        }
        .accessibilityHidden(true)
    }
}

struct MacRelativeAgeText: View {
    let timestampMs: Int64

    var body: some View {
        TimelineView(.periodic(from: .now, by: 15)) { ctx in
            let nowMs = Int64(ctx.date.timeIntervalSince1970 * 1000)
            Text(MacFormatting.relativeAge(timestampMs: timestampMs, nowMs: nowMs))
                .monospacedDigit()
        }
    }
}

struct MacLiveClockText: View {
    let sinceMs: Int64

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { ctx in
            let nowMs = Int64(ctx.date.timeIntervalSince1970 * 1000)
            Text(MacFormatting.dialClock(sinceMs: sinceMs, nowMs: nowMs))
                .monospacedDigit()
                .contentTransition(.numericText())
        }
    }
}

// MARK: - Segmented Stage Bar & Heartbeat Sparkline

struct MacInstrumentStageBar: View {
    let stages: [InstrumentStage]
    let statusColor: Color
    let palette: MacPalette

    var body: some View {
        VStack(spacing: 8) {
            HStack(spacing: 5) {
                ForEach(Array(stages.enumerated()), id: \.offset) { _, stage in
                    RoundedRectangle(cornerRadius: 3, style: .continuous)
                        .fill(barColor(stage.state))
                        .frame(height: 5.5)
                        .animation(.spring(duration: 0.3, bounce: 0), value: stage.state)
                }
            }

            HStack(spacing: 5) {
                ForEach(Array(stages.enumerated()), id: \.offset) { _, stage in
                    HStack(spacing: 3.5) {
                        if stage.state == "done" {
                            Image(systemName: "checkmark")
                                .font(.system(size: 9, weight: .bold))
                                .foregroundStyle(palette.running)
                        } else if stage.state == "error" {
                            Image(systemName: "exclamationmark.triangle.fill")
                                .font(.system(size: 9, weight: .bold))
                                .foregroundStyle(palette.error)
                        }
                        Text(stage.label)
                            .font(.system(size: 11.5, weight: stage.state == "active" || stage.state == "error" ? .semibold : .medium))
                            .foregroundStyle(labelColor(stage.state))
                            .lineLimit(1)
                            .minimumScaleFactor(0.85)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
        }
    }

    private func barColor(_ state: String) -> Color {
        switch state {
        case "done": return palette.running
        case "error": return palette.error
        case "active": return statusColor
        default: return palette.track
        }
    }

    private func labelColor(_ state: String) -> Color {
        switch state {
        case "active": return palette.textPrimary
        case "error": return palette.error
        case "done": return palette.textSecondary
        default: return palette.textMuted
        }
    }
}

struct MacStageSubtitleRow: View {
    let session: SessionSnapshot
    let palette: MacPalette
    var showGlyph: Bool = true
    var glyphSize: CGFloat = 13
    var fontSize: CGFloat = 12

    private var accessibilitySummary: String {
        var parts = [session.stageSubtitleAgent]
        if let branch = session.stageSubtitleBranch {
            if let node = session.run?.currentNode?.trimmingCharacters(in: .whitespacesAndNewlines),
               !node.isEmpty, node == branch
            {
                parts.append("node \(branch)")
            } else if let git = session.gitBranch?.trimmingCharacters(in: .whitespacesAndNewlines),
                      !git.isEmpty, git == branch
            {
                parts.append("branch \(branch)")
            } else {
                parts.append(branch)
            }
        }
        if let model = session.stageSubtitleModel {
            parts.append("model \(model)")
        }
        return parts.joined(separator: ", ")
    }

    var body: some View {
        HStack(spacing: 5) {
            if showGlyph {
                MacAgentInlineGlyph(
                    session: session,
                    tint: palette.sessionAccent(session),
                    size: glyphSize
                )
            }

            Text(session.stageSubtitleAgent)
                .font(.system(size: fontSize, weight: .medium))
                .foregroundStyle(palette.textMuted)
                .lineLimit(1)
                .layoutPriority(3)

            if let branch = session.stageSubtitleBranch {
                Text("·")
                    .font(.system(size: fontSize, weight: .medium))
                    .foregroundStyle(palette.textMuted)
                    .fixedSize(horizontal: true, vertical: false)
                    .layoutPriority(2)
                    .accessibilityHidden(true)
                Text(branch)
                    .font(.system(size: fontSize, weight: .medium))
                    .foregroundStyle(palette.textMuted)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .layoutPriority(1)
            }

            if let model = session.stageSubtitleModel {
                Text("·")
                    .font(.system(size: fontSize, weight: .medium))
                    .foregroundStyle(palette.textMuted)
                    .fixedSize(horizontal: true, vertical: false)
                    .layoutPriority(2)
                    .accessibilityHidden(true)
                Text(model)
                    .font(.system(size: max(11, fontSize - 0.5), weight: .medium, design: .monospaced))
                    .monospacedDigit()
                    .foregroundStyle(palette.textMuted)
                    .lineLimit(1)
                    .layoutPriority(2)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(accessibilitySummary)
    }
}

struct MacRhythmSparkBar: View {
    let rhythm: [PulseOutcome]
    let lastBeatMs: Int64
    let palette: MacPalette
    var maxSlots: Int = 14
    var showAge: Bool = true

    var body: some View {
        let recent = Array(rhythm.suffix(maxSlots))
        let pad = max(0, maxSlots - recent.count)

        HStack(spacing: 8) {
            HStack(alignment: .bottom, spacing: 3) {
                ForEach(0..<pad, id: \.self) { _ in
                    RoundedRectangle(cornerRadius: 2, style: .continuous)
                        .fill(palette.track)
                        .frame(width: 4, height: 6)
                }
                ForEach(Array(recent.enumerated()), id: \.offset) { idx, outcome in
                    let isNewest = idx == recent.count - 1
                    let barH: CGFloat = isNewest ? 16 : (outcome == .warn || outcome == .error ? 13 : 10)
                    RoundedRectangle(cornerRadius: 2, style: .continuous)
                        .fill(barColor(outcome))
                        .frame(width: 4, height: barH)
                }
            }
            .frame(height: 16, alignment: .bottom)

            if showAge && lastBeatMs > 0 {
                MacRelativeAgeText(timestampMs: lastBeatMs)
                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                    .foregroundStyle(palette.textMuted)
            }
        }
    }

    private func barColor(_ o: PulseOutcome) -> Color {
        switch o {
        case .ok: return palette.running
        case .warn: return palette.waiting
        case .error: return palette.error
        }
    }
}

// MARK: - Top Account Quota Strip & Per-Session Context Bar

struct MacInstrumentQuotaStrip: View {
    let quotas: [AgentQuota]
    let palette: MacPalette

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            let nowMs = Int64(ctx.date.timeIntervalSince1970 * 1000)
            let visible = quotas.compactMap { q -> AgentQuota? in
                let active = q.visibleWindows(nowMs: nowMs)
                return active.isEmpty ? nil : AgentQuota(agent: q.agent, windows: active, updatedAtMs: q.updatedAtMs)
            }
            if !visible.isEmpty {
                VStack(spacing: 0) {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 14) {
                            ForEach(Array(visible.enumerated()), id: \.element.id) { idx, quota in
                                if idx > 0 {
                                    Rectangle()
                                        .fill(palette.hairlineStrong)
                                        .frame(width: 1, height: 12)
                                }
                                HStack(spacing: 6) {
                                    if let glyph = AgentBrandGlyph.resolve(agentRaw: quota.agent.rawValue) {
                                        AgentBrandIconView(glyph: glyph, tint: palette.agentColor(quota.agent), size: 12)
                                            .accessibilityHidden(true)
                                    } else {
                                        Text(quota.agent.shortTag)
                                            .font(.system(size: 10, weight: .bold, design: .monospaced))
                                            .foregroundStyle(palette.agentColor(quota.agent))
                                    }

                                    ForEach(Array(quota.windows.enumerated()), id: \.offset) { wIdx, win in
                                        if wIdx > 0 {
                                            Text("·")
                                                .font(.system(size: 11, weight: .medium))
                                                .foregroundStyle(palette.textMuted)
                                        }
                                        HStack(spacing: 3) {
                                            Text(win.displayLabel)
                                                .font(.system(size: 10.5, weight: .medium, design: .monospaced))
                                                .foregroundStyle(palette.textMuted)
                                            Text("\(win.remainingPct)%")
                                                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                                .monospacedDigit()
                                                .foregroundStyle(palette.quotaTone(remainingPct: win.remainingPct))
                                            if let cd = win.formattedResetCountdown(nowMs: nowMs) {
                                                Text("(\(cd))")
                                                    .font(.system(size: 10.5, weight: .regular, design: .monospaced))
                                                    .monospacedDigit()
                                                    .foregroundStyle(palette.textMuted)
                                            }
                                        }
                                    }
                                }
                                .accessibilityElement(children: .combine)
                                .accessibilityLabel(quota.accessibilityDescription(nowMs: nowMs))
                            }
                        }
                        .padding(.horizontal, 16)
                        .frame(height: 30)
                    }
                    .background(palette.inset)

                    Rectangle()
                        .fill(palette.hairline)
                        .frame(height: 1)
                }
            }
        }
    }
}

struct MacInstrumentRunwayBar: View {
    let session: SessionSnapshot
    let quotas: [AgentQuota]
    let installedAgents: [AgentSetupStatus]
    let palette: MacPalette
    var handoffNudgeEnabled: Bool = true
    var handoffThresholdPct: Int = 25
    var onRequestHandoff: ((AgentKind?) -> Void)? = nil

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var showFleetDrawer = false

    static func hasVisibleContent(
        session: SessionSnapshot,
        quotas: [AgentQuota],
        nowMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)
    ) -> Bool {
        if session.usage?.hasDisplayableData == true { return true }
        if session.isQuotaLimitError { return true }
        if session.proactiveHandoffSignal(quotas: quotas, nowMs: nowMs) != nil { return true }
        if session.quotaObserved,
           let matched = quotas.first(where: { $0.agent == session.agent }),
           matched.bindingWindow(nowMs: nowMs) != nil
        {
            return true
        }
        return false
    }

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            let nowMs = Int64(ctx.date.timeIntervalSince1970 * 1000)
            let visibleQuotas = quotas.compactMap { q -> AgentQuota? in
                let active = q.visibleWindows(nowMs: nowMs)
                return active.isEmpty ? nil : AgentQuota(agent: q.agent, windows: active, updatedAtMs: q.updatedAtMs)
            }
            let matchedQuota = session.quotaObserved
                ? visibleQuotas.first(where: { $0.agent == session.agent })
                : nil
            let bindingWin = matchedQuota?.bindingWindow(nowMs: nowMs)
            let showContext = session.usage?.hasDisplayableData == true
            let showLimitHit = bindingWin == nil && session.isQuotaLimitError
            let handoffSignal = handoffNudgeEnabled
                ? session.proactiveHandoffSignal(quotas: visibleQuotas, nowMs: nowMs, thresholdPct: handoffThresholdPct)
                : nil

            if showContext || bindingWin != nil || showLimitHit || (onRequestHandoff != nil && handoffSignal != nil) {
                VStack(alignment: .leading, spacing: 8) {
                    if let usage = session.usage, showContext {
                        contextRail(usage: usage)
                    }

                    if let quota = matchedQuota, let win = bindingWin {
                        quotaRail(quota: quota, window: win, nowMs: nowMs, allQuotas: visibleQuotas)
                    } else if showLimitHit {
                        limitHitRail(allQuotas: visibleQuotas)
                    }

                    if handoffNudgeEnabled,
                       let onRequestHandoff,
                       let signal = handoffSignal
                    {
                        lowRunwayHandoffNudge(
                            signal: signal,
                            allQuotas: visibleQuotas,
                            nowMs: nowMs,
                            onRequestHandoff: onRequestHandoff
                        )
                    }

                    if showFleetDrawer && (!visibleQuotas.isEmpty || !backupInstalledAgents(excludingQuotas: visibleQuotas).isEmpty) {
                        fleetDrawer(allQuotas: visibleQuotas, nowMs: nowMs)
                            .transition(reduceMotion ? .opacity : .opacity.combined(with: .move(edge: .top)))
                    }
                }
            }
        }
        .onChange(of: session.sessionKey) { _, _ in
            showFleetDrawer = false
        }
    }

    private func contextRail(usage: SessionUsage) -> some View {
        let pct = usage.contextUsedPct.map { max(0, min(100, $0)) }
        let tone = pct.map { palette.contextTone(usedPct: $0) } ?? palette.textSecondary

        return VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text("CONTEXT")
                    .font(.system(size: 10.5, weight: .semibold))
                    .tracking(0.7)
                    .foregroundStyle(palette.textMuted)

                Spacer(minLength: 8)

                HStack(spacing: 5) {
                    if let pct {
                        Text("\(pct)% used")
                            .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                            .monospacedDigit()
                            .foregroundStyle(tone)
                    }
                    if let tokens = usage.formattedTokensSummary {
                        if pct != nil {
                            Text("·").foregroundStyle(palette.textMuted)
                        }
                        Text(tokens)
                            .font(.system(size: 11, weight: .medium, design: .monospaced))
                            .monospacedDigit()
                            .foregroundStyle(palette.textSecondary)
                    }
                    if let cost = usage.formattedCost {
                        if pct != nil || usage.formattedTokensSummary != nil {
                            Text("·").foregroundStyle(palette.textMuted)
                        }
                        Text(cost)
                            .font(.system(size: 11, weight: .medium, design: .monospaced))
                            .monospacedDigit()
                            .foregroundStyle(palette.textMuted)
                    }
                }
                .lineLimit(1)
            }

            if let pct {
                GeometryReader { geo in
                    let frac = CGFloat(pct) / 100.0
                    ZStack(alignment: .leading) {
                        RoundedRectangle(cornerRadius: 1.5, style: .continuous)
                            .fill(palette.track)
                        RoundedRectangle(cornerRadius: 1.5, style: .continuous)
                            .fill(tone)
                            .frame(width: max(pct > 0 ? 3 : 0, geo.size.width * frac))
                            .animation(reduceMotion ? nil : .easeOut(duration: 0.25), value: pct)
                    }
                }
                .frame(height: 3)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel(contextA11y(usage: usage))
    }

    private func quotaRail(
        quota: AgentQuota,
        window: QuotaWindow,
        nowMs: Int64,
        allQuotas: [AgentQuota]
    ) -> some View {
        let pct = max(0, min(100, window.remainingPct))
        let stale = quota.isStale(nowMs: nowMs)
        let tone = stale ? palette.textSecondary : palette.quotaTone(remainingPct: pct)
        let glyphPrefix: String = {
            if stale { return "" }
            if pct <= 10 { return "▲ " }
            if pct <= 25 { return "! " }
            return ""
        }()
        let trailingMeta: String? = {
            if let age = quota.staleAgeLabel(nowMs: nowMs) {
                return age
            }
            if let cd = window.formattedResetCountdown(nowMs: nowMs) {
                return "↻ \(cd)"
            }
            return nil
        }()
        let canExpand = !allQuotas.isEmpty

        return Button {
            guard canExpand else { return }
            withAnimation(reduceMotion ? nil : .spring(duration: 0.25, bounce: 0)) {
                showFleetDrawer.toggle()
            }
        } label: {
            VStack(alignment: .leading, spacing: 4) {
                HStack(alignment: .center, spacing: 5) {
                    if let glyph = AgentBrandGlyph.resolve(agentRaw: quota.agent.rawValue) {
                        AgentBrandIconView(glyph: glyph, tint: palette.agentColor(quota.agent), size: 11)
                            .accessibilityHidden(true)
                    }
                    Text("\(quota.agent.displayName.uppercased()) \(window.displayLabel.uppercased())")
                        .font(.system(size: 10.5, weight: .semibold))
                        .tracking(0.6)
                        .foregroundStyle(palette.textMuted)
                        .lineLimit(1)

                    if canExpand {
                        Image(systemName: "chevron.down")
                            .font(.system(size: 8.5, weight: .bold))
                            .foregroundStyle(palette.textMuted)
                            .rotationEffect(.degrees(showFleetDrawer ? 180 : 0))
                            .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: showFleetDrawer)
                    }

                    Spacer(minLength: 8)

                    HStack(spacing: 5) {
                        Text("\(glyphPrefix)\(pct)% left")
                            .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                            .monospacedDigit()
                            .foregroundStyle(tone)

                        if let trailingMeta {
                            Text("·").foregroundStyle(palette.textMuted)
                            Text(trailingMeta)
                                .font(.system(size: 11, weight: .medium, design: .monospaced))
                                .monospacedDigit()
                                .foregroundStyle(palette.textMuted)
                        }
                    }
                    .lineLimit(1)
                }

                // Fuel rail drains Right-to-Left (trailing alignment) in clear contrast to Context (L->R).
                GeometryReader { geo in
                    let frac = CGFloat(pct) / 100.0
                    ZStack(alignment: .trailing) {
                        RoundedRectangle(cornerRadius: 1.5, style: .continuous)
                            .fill(palette.track)
                        RoundedRectangle(cornerRadius: 1.5, style: .continuous)
                            .fill(stale ? palette.textMuted.opacity(0.45) : tone)
                            .frame(width: max(pct > 0 ? 3 : 0, geo.size.width * frac))
                            .animation(reduceMotion ? nil : .easeOut(duration: 0.25), value: pct)
                    }
                }
                .frame(height: 3)
            }
            .padding(.vertical, 2)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(showFleetDrawer ? "Hide fleet quotas" : "Show fleet quotas")
        .accessibilityLabel("\(quota.accessibilityDescription(nowMs: nowMs)). \(showFleetDrawer ? "Hide" : "Show") fleet quotas")
    }

    private func limitHitRail(allQuotas: [AgentQuota]) -> some View {
        let canExpand = !allQuotas.isEmpty

        return Button {
            guard canExpand else { return }
            withAnimation(reduceMotion ? nil : .spring(duration: 0.25, bounce: 0)) {
                showFleetDrawer.toggle()
            }
        } label: {
            VStack(alignment: .leading, spacing: 4) {
                HStack(alignment: .center, spacing: 5) {
                    if let glyph = AgentBrandGlyph.resolve(
                        agentRaw: session.agent.rawValue,
                        surfaceRaw: session.surface.rawValue,
                        harnessName: session.stageSubtitleAgent
                    ) {
                        AgentBrandIconView(glyph: glyph, tint: palette.agentColor(session.agent), size: 11)
                            .accessibilityHidden(true)
                    }
                    Text(session.stageSubtitleAgent.uppercased())
                        .font(.system(size: 10.5, weight: .semibold))
                        .tracking(0.6)
                        .foregroundStyle(palette.textMuted)
                        .lineLimit(1)

                    if canExpand {
                        Image(systemName: "chevron.down")
                            .font(.system(size: 8.5, weight: .bold))
                            .foregroundStyle(palette.textMuted)
                            .rotationEffect(.degrees(showFleetDrawer ? 180 : 0))
                            .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: showFleetDrawer)
                    }

                    Spacer(minLength: 8)

                    Text("▲ Limit reached · HTTP 429")
                        .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                        .foregroundStyle(palette.error)
                        .lineLimit(1)
                }

                RoundedRectangle(cornerRadius: 1.5, style: .continuous)
                    .fill(palette.error.opacity(palette.pillTintOpacity))
                    .overlay(
                        RoundedRectangle(cornerRadius: 1.5, style: .continuous)
                            .strokeBorder(palette.error.opacity(0.6), lineWidth: 1)
                    )
                    .frame(height: 3)
            }
            .padding(.vertical, 2)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(session.agent.displayName) quota limit reached, HTTP 429")
    }

    private func backupInstalledAgents(excludingQuotas: [AgentQuota]) -> [AgentSetupStatus] {
        let quotaAgents = Set(excludingQuotas.map(\.agent))
        return installedAgents.filter {
            ($0.detected || $0.hooksInstalled)
                && $0.agent != session.agent
                && $0.agent != .custom
                && !quotaAgents.contains($0.agent)
        }
    }

    private func recommendedBackupSummary(allQuotas: [AgentQuota], nowMs: Int64) -> (AgentKind?, String) {
        let usable = allQuotas
            .filter { $0.agent != session.agent && $0.agent != .custom }
            .compactMap { q -> (AgentKind, Int)? in
                guard let w = q.bindingWindow(nowMs: nowMs), w.remainingPct > 25 else { return nil }
                return (q.agent, w.remainingPct)
            }
            .sorted { $0.1 > $1.1 }
        if let top = usable.first {
            return (top.0, "Hand off to \(top.0.displayName) (\(top.1)% left)")
        }
        if let inst = backupInstalledAgents(excludingQuotas: allQuotas).first {
            return (inst.agent, "Hand off to \(inst.displayName)")
        }
        return (nil, "Hand off to another agent")
    }

    private func lowRunwayHandoffNudge(
        signal: ProactiveHandoffSignal,
        allQuotas: [AgentQuota],
        nowMs: Int64,
        onRequestHandoff: @escaping (AgentKind?) -> Void
    ) -> some View {
        let (target, label) = recommendedBackupSummary(allQuotas: allQuotas, nowMs: nowMs)
        let tone = signal.isCritical ? palette.error : palette.waiting
        let prefix: String = {
            switch signal {
            case .quotaExhausted: return "Limit hit"
            case .fixLoop: return "Fix loop"
            case .toolStall: return "Tool stalled"
            case .lowRunway: return "Low runway"
            case .contextRot: return "Context heavy"
            }
        }()

        return Button {
            onRequestHandoff(target)
        } label: {
            HStack(spacing: 6) {
                Image(systemName: "arrow.triangle.swap")
                    .font(.system(size: 10.5, weight: .bold))
                    .foregroundStyle(tone)
                Text("\(prefix) · \(label)")
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundStyle(tone)
                    .lineLimit(1)
                Spacer(minLength: 4)
                Image(systemName: "chevron.right")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(tone)
            }
            .padding(.horizontal, 9)
            .frame(minHeight: 30)
            .background(tone.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 7, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .strokeBorder(tone.opacity(0.32), lineWidth: 1)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(MacInstrumentPressStyle())
        .accessibilityLabel("\(prefix), \(label)")
    }

    private func fleetDrawer(allQuotas: [AgentQuota], nowMs: Int64) -> some View {
        let sorted = allQuotas.sorted { a, b in
            if (a.agent == session.agent) != (b.agent == session.agent) {
                return a.agent == session.agent
            }
            return a.agent.displayName < b.agent.displayName
        }
        let otherInstalled = backupInstalledAgents(excludingQuotas: allQuotas)

        return VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("FLEET RUNWAY")
                    .font(.system(size: 10, weight: .semibold))
                    .tracking(0.7)
                    .foregroundStyle(palette.textMuted)
                Spacer()
                Text("\(sorted.count + otherInstalled.count) ready")
                    .font(.system(size: 10, weight: .medium, design: .monospaced))
                    .monospacedDigit()
                    .foregroundStyle(palette.textMuted)
            }

            ForEach(sorted) { q in
                let stale = q.isStale(nowMs: nowMs)
                let isActive = q.agent == session.agent
                let age = q.staleAgeLabel(nowMs: nowMs)
                HStack(spacing: 6) {
                    // Agent and readings share a row while they fit; with three windows (5h, 7d, spend)
                    // the readings move under the agent, then onto one line each (same rule as iOS).
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 6) {
                            fleetAgentLabel(q, isActive: isActive)
                            Spacer(minLength: 6)
                            fleetReadings(q.windows, stale: stale, age: age, nowMs: nowMs, stacked: false)
                        }
                        VStack(alignment: .leading, spacing: 3) {
                            fleetAgentLabel(q, isActive: isActive)
                            fleetReadings(q.windows, stale: stale, age: age, nowMs: nowMs, stacked: false)
                        }
                        VStack(alignment: .leading, spacing: 3) {
                            fleetAgentLabel(q, isActive: isActive)
                            fleetReadings(q.windows, stale: stale, age: age, nowMs: nowMs, stacked: true)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)

                    if !isActive, let onRequestHandoff {
                        Button {
                            onRequestHandoff(q.agent)
                        } label: {
                            Image(systemName: "arrow.triangle.swap")
                                .font(.system(size: 10, weight: .semibold))
                                .foregroundStyle(palette.antigravity)
                                .frame(width: 22, height: 22)
                                .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                        }
                        .buttonStyle(MacInstrumentPressStyle())
                        .help("Hand off to \(q.agent.displayName)")
                        .accessibilityLabel("Hand off to \(q.agent.displayName)")
                    }
                }
                .accessibilityElement(children: .combine)
                .accessibilityLabel(q.accessibilityDescription(nowMs: nowMs))
            }

            if !otherInstalled.isEmpty, let onRequestHandoff {
                ForEach(otherInstalled.prefix(3)) { st in
                    HStack(spacing: 6) {
                        if let glyph = AgentBrandGlyph.resolve(agentRaw: st.agent.rawValue) {
                            AgentBrandIconView(glyph: glyph, tint: palette.agentColor(st.agent), size: 11)
                                .accessibilityHidden(true)
                        }
                        Text(st.displayName)
                            .font(.system(size: 11.5, weight: .medium))
                            .foregroundStyle(palette.textSecondary)
                            .lineLimit(1)

                        Spacer(minLength: 6)

                        Text("Installed")
                            .font(.system(size: 10, weight: .medium, design: .monospaced))
                            .foregroundStyle(palette.textMuted)

                        Button {
                            onRequestHandoff(st.agent)
                        } label: {
                            Image(systemName: "arrow.triangle.swap")
                                .font(.system(size: 10, weight: .semibold))
                                .foregroundStyle(palette.antigravity)
                                .frame(width: 22, height: 22)
                                .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                        }
                        .buttonStyle(MacInstrumentPressStyle())
                        .help("Hand off to \(st.displayName)")
                        .accessibilityLabel("Hand off to \(st.displayName)")
                    }
                }
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(palette.hairline, lineWidth: 1)
        )
    }

    private func fleetAgentLabel(_ q: AgentQuota, isActive: Bool) -> some View {
        HStack(spacing: 6) {
            if let glyph = AgentBrandGlyph.resolve(agentRaw: q.agent.rawValue) {
                AgentBrandIconView(glyph: glyph, tint: palette.agentColor(q.agent), size: 11)
                    .accessibilityHidden(true)
            }
            Text(q.agent.displayName)
                .font(.system(size: 11.5, weight: isActive ? .semibold : .medium))
                .foregroundStyle(palette.textPrimary)
                .lineLimit(1)

            if isActive {
                Text("ACTIVE")
                    .font(.system(size: 9, weight: .bold, design: .monospaced))
                    .foregroundStyle(palette.antigravity)
                    .padding(.horizontal, 4)
                    .padding(.vertical, 1)
                    .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 3, style: .continuous))
            }
        }
    }

    private func fleetReadings(_ windows: [QuotaWindow], stale: Bool, age: String?, nowMs: Int64, stacked: Bool) -> some View {
        MacQuotaWindowReadings(
            windows: windows,
            stale: stale,
            nowMs: nowMs,
            palette: palette,
            staleAgeLabel: age,
            labelSize: 10,
            pctSize: 10.5,
            pctWeight: .semibold,
            readingSpacing: 2.5,
            rowSpacing: 5,
            stacked: stacked
        )
    }

    private func contextA11y(usage: SessionUsage) -> String {
        var parts: [String] = []
        if let pct = usage.contextUsedPct {
            parts.append("Context \(max(0, min(100, pct))) percent used")
        }
        if let tokens = usage.formattedTokensSummary {
            parts.append(tokens)
        }
        if let cost = usage.formattedCost {
            parts.append("cost \(cost)")
        }
        return parts.joined(separator: ", ")
    }
}

// MARK: - Idle Daily Flight Log (replaces blank All Quiet screen once history exists)

struct MacIdleFlightLogView: View {
    let flightLog: DailyFlightLog
    let quotas: [AgentQuota]
    var activeRunCount: Int = 0
    let palette: MacPalette
    var onBackToActiveRuns: (() -> Void)? = nil

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            let nowMs = Int64(ctx.date.timeIntervalSince1970 * 1000)
            let visibleQuotas = quotas.compactMap { q -> AgentQuota? in
                let active = q.visibleWindows(nowMs: nowMs)
                return active.isEmpty ? nil : AgentQuota(agent: q.agent, windows: active, updatedAtMs: q.updatedAtMs)
            }
            let days = flightLog.last7Days
            let maxMissions = max(1, days.map(\.missions).max() ?? 1)

            ScrollView(.vertical, showsIndicators: false) {
                VStack(alignment: .leading, spacing: 0) {
                    VStack(alignment: .leading, spacing: 0) {
                        HStack(spacing: 8) {
                            HStack(spacing: 6) {
                                Image(systemName: activeRunCount > 0 ? "chart.bar.xaxis" : "checkmark")
                                    .font(.system(size: 10.5, weight: .bold))
                                    .foregroundStyle(activeRunCount > 0 ? palette.antigravity : palette.running)
                                Text(activeRunCount > 0 ? "FLIGHT LOG · \(activeRunCount) ACTIVE" : "CONNECTED · ALL QUIET")
                                    .font(.system(size: 11, weight: .semibold))
                                    .tracking(0.7)
                                    .foregroundStyle(activeRunCount > 0 ? palette.antigravity : palette.running)
                            }
                            .padding(.horizontal, 9)
                            .padding(.vertical, 4)
                            .background(
                                (activeRunCount > 0 ? palette.antigravity : palette.running).opacity(palette.pillTintOpacity),
                                in: RoundedRectangle(cornerRadius: 6, style: .continuous)
                            )

                            Spacer(minLength: 6)

                            if let onBackToActiveRuns {
                                Button(action: onBackToActiveRuns) {
                                    Text("Live stage")
                                        .font(.system(size: 11, weight: .semibold))
                                        .foregroundStyle(palette.antigravity)
                                        .padding(.horizontal, 8)
                                        .padding(.vertical, 4)
                                        .background(palette.antigravity.opacity(0.12), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                                }
                                .buttonStyle(MacInstrumentPressStyle())
                            }
                        }

                        HStack(alignment: .firstTextBaseline, spacing: 10) {
                            Text(heroHeadline)
                                .font(.system(size: 36, weight: .bold))
                                .monospacedDigit()
                                .tracking(-1.0)
                                .foregroundStyle(palette.textPrimary)
                                .lineLimit(1)
                                .minimumScaleFactor(0.8)

                            Spacer(minLength: 6)

                            if flightLog.todayMissions > 0 && flightLog.todayActiveMs >= 60_000 {
                                Text(flightLog.todayMissions == 1 ? "1 mission today" : "\(flightLog.todayMissions) missions today")
                                    .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                    .monospacedDigit()
                                    .foregroundStyle(palette.textSecondary)
                                    .padding(.horizontal, 7)
                                    .padding(.vertical, 3)
                                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                                            .strokeBorder(palette.hairline, lineWidth: 1)
                                    )
                            }
                        }
                        .padding(.top, 14)

                        Text(flightLog.statsSubtitle ?? "Agents are standing by — telemetry updates live when a session starts.")
                            .font(.system(size: 13))
                            .foregroundStyle(palette.textSecondary)
                            .lineSpacing(3)
                            .padding(.top, 5)
                    }
                    .padding(.horizontal, 18)
                    .padding(.top, 20)
                    .padding(.bottom, 16)

                    if !days.isEmpty {
                        Rectangle().fill(palette.hairline).frame(height: 1)

                        VStack(alignment: .leading, spacing: 10) {
                            HStack {
                                Text("LAST 7 DAYS")
                                    .font(.system(size: 10.5, weight: .semibold))
                                    .tracking(0.8)
                                    .foregroundStyle(palette.textMuted)
                                Spacer()
                                let weekTotal = days.reduce(0) { $0 + $1.missions }
                                Text("\(weekTotal) \(weekTotal == 1 ? "mission" : "missions")")
                                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                                    .monospacedDigit()
                                    .foregroundStyle(palette.textSecondary)
                            }

                            HStack(alignment: .bottom, spacing: 8) {
                                ForEach(Array(days.enumerated()), id: \.offset) { idx, day in
                                    let isToday = idx == days.count - 1
                                    let barHeight: CGFloat = day.missions > 0
                                        ? max(7, 30 * (CGFloat(day.missions) / CGFloat(maxMissions)))
                                        : 4
                                    let barFill: Color = {
                                        if day.missions == 0 { return palette.track }
                                        return isToday ? palette.running : palette.antigravity.opacity(0.68)
                                    }()

                                    VStack(spacing: 5) {
                                        if day.missions > 0 {
                                            Text("\(day.missions)")
                                                .font(.system(size: 10, weight: .semibold, design: .monospaced))
                                                .monospacedDigit()
                                                .foregroundStyle(isToday ? palette.running : palette.textMuted)
                                        } else {
                                            Text(" ")
                                                .font(.system(size: 10, design: .monospaced))
                                        }

                                        RoundedRectangle(cornerRadius: 3, style: .continuous)
                                            .fill(barFill)
                                            .frame(maxWidth: .infinity)
                                            .frame(height: barHeight)

                                        Text(String(day.dayLabel.prefix(1)).uppercased())
                                            .font(.system(size: 10.5, weight: isToday ? .bold : .medium, design: .monospaced))
                                            .foregroundStyle(isToday ? palette.textPrimary : palette.textMuted)

                                        Circle()
                                            .fill(isToday ? palette.running : Color.clear)
                                            .frame(width: 4, height: 4)
                                    }
                                    .frame(maxWidth: .infinity)
                                    .accessibilityElement(children: .ignore)
                                    .accessibilityLabel("\(day.dayLabel): \(day.missions) \(day.missions == 1 ? "mission" : "missions")")
                                }
                            }
                        }
                        .padding(.horizontal, 18)
                        .padding(.vertical, 14)
                    }

                    if !visibleQuotas.isEmpty {
                        Rectangle().fill(palette.hairline).frame(height: 1)

                        VStack(alignment: .leading, spacing: 8) {
                            Text("FLEET QUOTAS")
                                .font(.system(size: 10.5, weight: .semibold))
                                .tracking(0.8)
                                .foregroundStyle(palette.textMuted)

                            ForEach(visibleQuotas) { q in
                                let stale = q.isStale(nowMs: nowMs)
                                let age = q.staleAgeLabel(nowMs: nowMs)
                                // Agent and readings share a row while they fit; with three windows
                                // (5h, 7d, spend) they move under the agent, then stack (same rule as iOS).
                                ViewThatFits(in: .horizontal) {
                                    HStack(spacing: 8) {
                                        flightLogAgentLabel(q)
                                        Spacer(minLength: 6)
                                        flightLogReadings(q.windows, stale: stale, age: age, nowMs: nowMs, stacked: false)
                                    }
                                    VStack(alignment: .leading, spacing: 4) {
                                        flightLogAgentLabel(q)
                                        flightLogReadings(q.windows, stale: stale, age: age, nowMs: nowMs, stacked: false)
                                    }
                                    VStack(alignment: .leading, spacing: 4) {
                                        flightLogAgentLabel(q)
                                        flightLogReadings(q.windows, stale: stale, age: age, nowMs: nowMs, stacked: true)
                                    }
                                }
                                .accessibilityElement(children: .combine)
                                .accessibilityLabel(q.accessibilityDescription(nowMs: nowMs))
                            }
                        }
                        .padding(.horizontal, 18)
                        .padding(.vertical, 14)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }

    private var heroHeadline: String {
        if flightLog.todayActiveMs >= 60_000 {
            return formatFlightDuration(flightLog.todayActiveMs)
        }
        if flightLog.todayMissions > 0 {
            return flightLog.todayMissions == 1 ? "1 mission" : "\(flightLog.todayMissions) missions"
        }
        return "Quiet today"
    }

    private func flightLogAgentLabel(_ q: AgentQuota) -> some View {
        HStack(spacing: 8) {
            if let glyph = AgentBrandGlyph.resolve(agentRaw: q.agent.rawValue) {
                AgentBrandIconView(glyph: glyph, tint: palette.agentColor(q.agent), size: 13)
                    .accessibilityHidden(true)
            }
            Text(q.agent.displayName)
                .font(.system(size: 12.5, weight: .semibold))
                .foregroundStyle(palette.textPrimary)
        }
    }

    private func flightLogReadings(_ windows: [QuotaWindow], stale: Bool, age: String?, nowMs: Int64, stacked: Bool) -> some View {
        MacQuotaWindowReadings(
            windows: windows,
            stale: stale,
            nowMs: nowMs,
            palette: palette,
            staleAgeLabel: age,
            labelSize: 10.5,
            pctSize: 11.5,
            pctWeight: .bold,
            readingSpacing: 3,
            rowSpacing: 6,
            stacked: stacked
        )
    }
}

/// Quota readings ("5h 82% (2h 14m) · 7d 61% (3d) · Monthly spend 64% (12d)") on one line, or one
/// reading per line when `stacked`. Mirrors iOS `QuotaWindowReadings`; callers pick the layout with
/// `ViewThatFits` so a reading is never cut off with an ellipsis.
struct MacQuotaWindowReadings: View {
    let windows: [QuotaWindow]
    let stale: Bool
    let nowMs: Int64
    let palette: MacPalette
    var staleAgeLabel: String? = nil
    var labelSize: CGFloat = 10
    var pctSize: CGFloat = 10.5
    var pctWeight: Font.Weight = .semibold
    var readingSpacing: CGFloat = 2.5
    var rowSpacing: CGFloat = 5
    var stacked: Bool = false

    var body: some View {
        if stacked {
            VStack(alignment: .leading, spacing: 2) {
                ForEach(Array(windows.enumerated()), id: \.offset) { _, w in
                    reading(w)
                }
                if let staleAgeLabel {
                    Text(staleAgeLabel)
                        .font(.system(size: labelSize, weight: .medium, design: .monospaced))
                        .monospacedDigit()
                        .foregroundStyle(palette.textMuted)
                }
            }
        } else {
            HStack(spacing: rowSpacing) {
                ForEach(Array(windows.enumerated()), id: \.offset) { idx, w in
                    if idx > 0 {
                        Text("·").foregroundStyle(palette.textMuted)
                    }
                    reading(w)
                }
                if let staleAgeLabel {
                    Text("· \(staleAgeLabel)")
                        .font(.system(size: labelSize, weight: .medium, design: .monospaced))
                        .monospacedDigit()
                        .foregroundStyle(palette.textMuted)
                }
            }
            .lineLimit(1)
        }
    }

    private func reading(_ w: QuotaWindow) -> some View {
        HStack(spacing: readingSpacing) {
            Text(w.displayLabel)
                .font(.system(size: labelSize, weight: .medium, design: .monospaced))
                .foregroundStyle(palette.textMuted)
            Text("\(w.remainingPct)%")
                .font(.system(size: pctSize, weight: pctWeight, design: .monospaced))
                .monospacedDigit()
                .foregroundStyle(stale ? palette.textSecondary : palette.quotaTone(remainingPct: w.remainingPct))
            if !stale, let cd = w.formattedResetCountdown(nowMs: nowMs) {
                Text("(\(cd))")
                    .font(.system(size: labelSize, weight: .regular, design: .monospaced))
                    .monospacedDigit()
                    .foregroundStyle(palette.textMuted)
            }
        }
    }
}

// MARK: - Inline Subagents Roster (1:1 parity with mobile InstrumentSubagentsBlock)

private struct MacSubagentRowItem: Identifiable {
    let id: String
    let sub: ActiveSubagent
}

struct MacInstrumentSubagentsBlock: View {
    let subagents: [ActiveSubagent]
    let palette: MacPalette
    let maxVisible: Int?
    let onTapOverflow: (() -> Void)?
    var sessionKey: String = ""
    var autoCollapseInGateFocus: Bool = false

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var userExpandedInGateFocus = false

    private var hasActive: Bool {
        subagents.contains(where: \.isActive)
    }

    private var isCollapsed: Bool {
        autoCollapseInGateFocus && !userExpandedInGateFocus
    }

    var body: some View {
        Group {
            if isCollapsed {
                collapsedBar
            } else if hasActive {
                TimelineView(.periodic(from: .now, by: 1)) { ctx in
                    content(nowMs: Int64(ctx.date.timeIntervalSince1970 * 1000))
                }
            } else {
                content(nowMs: Int64(Date().timeIntervalSince1970 * 1000))
            }
        }
        .onChange(of: sessionKey) { _, _ in
            userExpandedInGateFocus = false
        }
        .onChange(of: autoCollapseInGateFocus) { _, _ in
            userExpandedInGateFocus = false
        }
    }

    private var collapsedBar: some View {
        let (badgeText, badgeColor) = headerBadge()
        let firstActive = subagents.first(where: \.isActive)?.displayLabel
        let summaryText = firstActive.map { "Subagents · \(badgeText) · \($0)" } ?? "Subagents · \(badgeText)"

        return Button {
            withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
                userExpandedInGateFocus = true
            }
        } label: {
            HStack(spacing: 8) {
                Group {
                    if subagents.contains(where: { $0.status == .waiting }) {
                        Image(systemName: "hand.raised.fill")
                            .font(.system(size: 10.5, weight: .semibold))
                            .foregroundStyle(palette.waiting)
                    } else if hasActive {
                        MacPulsingDot(color: palette.running, active: true, size: 7)
                    } else {
                        Image(systemName: "person.2.fill")
                            .font(.system(size: 10.5, weight: .semibold))
                            .foregroundStyle(badgeColor)
                    }
                }
                .frame(width: 16, height: 16, alignment: .center)

                Text(summaryText)
                    .font(.system(size: 12, weight: .medium))
                    .monospacedDigit()
                    .foregroundStyle(palette.textSecondary)
                    .lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .leading)

                Image(systemName: "chevron.down")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(palette.textMuted)
                    .accessibilityHidden(true)
            }
            .padding(.horizontal, 18)
            .frame(maxWidth: .infinity, minHeight: 34, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(summaryText), collapsed")
        .accessibilityHint("Click to expand subagents")
    }

    private func headerBadge() -> (String, Color) {
        let total = subagents.count
        let waitingCount = subagents.filter { $0.status == .waiting }.count
        let runningCount = subagents.filter(\.isActive).count
        let errorCount = subagents.filter { $0.status == .error }.count
        let doneCount = subagents.filter { $0.status == .done }.count
        let finishedCount = total - runningCount

        if waitingCount > 0 {
            return ("WAIT", palette.waiting)
        }
        if runningCount > 0 && finishedCount > 0 {
            return ("\(finishedCount)/\(total) DONE", palette.antigravity)
        }
        if runningCount > 0 {
            return ("\(runningCount) ACTIVE", palette.running)
        }
        if errorCount > 0 && doneCount == 0 {
            return ("\(errorCount) ERR", palette.error)
        }
        if errorCount > 0 {
            return ("\(doneCount)/\(total) DONE", palette.waiting)
        }
        return ("\(total) DONE", palette.textSecondary)
    }

    @ViewBuilder
    private func content(nowMs: Int64) -> some View {
        let (badgeText, badgeColor) = headerBadge()
        let visibleSubs = maxVisible.map { Array(subagents.prefix($0)) } ?? subagents
        let extraCount = max(0, subagents.count - visibleSubs.count)
        let rowItems = visibleSubs.enumerated().map { idx, sub in
            MacSubagentRowItem(id: sub.stableId(index: idx), sub: sub)
        }

        VStack(alignment: .leading, spacing: 8) {
            if autoCollapseInGateFocus {
                Button {
                    withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
                        userExpandedInGateFocus = false
                    }
                } label: {
                    HStack(alignment: .center, spacing: 8) {
                        Text("SUBAGENTS")
                            .font(.system(size: 11, weight: .semibold))
                            .tracking(0.7)
                            .foregroundStyle(palette.textMuted)

                        Spacer(minLength: 8)

                        Text(badgeText)
                            .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                            .monospacedDigit()
                            .foregroundStyle(badgeColor)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(badgeColor.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))

                        Image(systemName: "chevron.up")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundStyle(palette.textMuted)
                            .accessibilityHidden(true)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Subagents, \(badgeText), expanded")
                .accessibilityHint("Click to collapse subagents")
            } else {
                HStack(alignment: .center, spacing: 8) {
                    Text("SUBAGENTS")
                        .font(.system(size: 11, weight: .semibold))
                        .tracking(0.7)
                        .foregroundStyle(palette.textMuted)

                    Spacer(minLength: 8)

                    Text(badgeText)
                        .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                        .monospacedDigit()
                        .foregroundStyle(badgeColor)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(badgeColor.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
                }
            }

            VStack(alignment: .leading, spacing: 6) {
                ForEach(rowItems) { item in
                    subagentRow(item.sub, nowMs: nowMs)
                }
            }

            if extraCount > 0, let onTapOverflow {
                Button(action: onTapOverflow) {
                    HStack(spacing: 4) {
                        Text("View all \(subagents.count) subagents")
                            .font(.system(size: 11.5, weight: .semibold))
                            .foregroundStyle(palette.antigravity)
                        Spacer(minLength: 4)
                        Image(systemName: "chevron.right")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundStyle(palette.antigravity)
                            .accessibilityHidden(true)
                    }
                    .padding(.vertical, 6)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 12)
    }

    @ViewBuilder
    private func subagentRow(_ sub: ActiveSubagent, nowMs: Int64) -> some View {
        let durationText = sub.formattedDuration(nowMs: nowMs)
        let statusWord: String = {
            switch sub.status {
            case .running: return "running"
            case .waiting: return "waiting for input"
            case .done: return "completed"
            case .error: return "failed"
            }
        }()
        let rowA11y = [sub.displayLabel, statusWord, sub.cleanActivity, durationText.isEmpty ? nil : durationText]
            .compactMap { $0 }
            .joined(separator: ", ")

        HStack(alignment: .center, spacing: 8) {
            Group {
                switch sub.status {
                case .running:
                    MacPulsingDot(color: palette.running, active: true, size: 7)
                case .waiting:
                    Image(systemName: "hand.raised.fill")
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundStyle(palette.waiting)
                case .done:
                    Image(systemName: "checkmark")
                        .font(.system(size: 9.5, weight: .bold))
                        .foregroundStyle(palette.running.opacity(palette.isDark ? 0.85 : 0.90))
                case .error:
                    Image(systemName: "exclamationmark.triangle.fill")
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundStyle(palette.error)
                }
            }
            .frame(width: 14, alignment: .center)

            VStack(alignment: .leading, spacing: 1) {
                Text(sub.displayLabel)
                    .font(.system(size: 12.5, weight: .medium))
                    .foregroundStyle(sub.isActive ? palette.textPrimary : palette.textSecondary)
                    .lineLimit(1)
                if let act = sub.cleanActivity {
                    Text(act)
                        .font(.system(size: 11.5))
                        .foregroundStyle(sub.status == .error ? palette.error : (sub.status == .waiting ? palette.waiting : palette.textMuted))
                        .lineLimit(1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)

            if !durationText.isEmpty {
                Text(durationText)
                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                    .monospacedDigit()
                    .foregroundStyle(palette.textMuted)
                    .fixedSize(horizontal: true, vertical: false)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(rowA11y)
    }
}

// MARK: - Inline Plan Steps Checklist (Adaptive Folding, Slot 2 Hero-Only)

private struct MacStepActiveDot: View {
    let color: Color

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var pulsed = false

    var body: some View {
        let shouldPulse = !reduceMotion
        ZStack {
            Circle()
                .fill(color.opacity(shouldPulse && pulsed ? 0.14 : 0.24))
                .frame(width: 14, height: 14)
                .scaleEffect(shouldPulse ? (pulsed ? 1.12 : 0.94) : 1.0)
                .id(shouldPulse)
                .animation(
                    shouldPulse
                        ? .easeInOut(duration: 1.15).repeatForever(autoreverses: true)
                        : .linear(duration: 0.01),
                    value: pulsed
                )
            Circle()
                .fill(color)
                .frame(width: 6, height: 6)
        }
        .onAppear { pulsed = shouldPulse }
        .onDisappear { pulsed = false }
        .onChange(of: shouldPulse) { _, next in pulsed = next }
        .accessibilityHidden(true)
    }
}

struct MacInstrumentStepsBlock: View {
    let session: SessionSnapshot
    let palette: MacPalette
    let isGateFocusMode: Bool
    let hasSubagents: Bool

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var userUnfolded = false
    @State private var showAllSteps = false

    private var steps: [RunNode] { session.planSteps }
    private var completedCount: Int { session.completedStepsCount }
    private var totalCount: Int { steps.count }
    private var allDone: Bool { totalCount > 0 && completedCount == totalCount && !session.hasFailedSteps }
    private var isCompletedOrIdle: Bool { session.status == .ended || session.status == .idle }
    private var autoCollapseByDefault: Bool { isGateFocusMode || isCompletedOrIdle }
    private var isCollapsed: Bool { autoCollapseByDefault && !userUnfolded }

    private var activeAccent: Color {
        if session.hasFailedSteps { return palette.error }
        if allDone { return palette.running }
        if session.status == .waitingInput { return palette.waiting }
        return palette.sessionAccent(session)
    }

    private var chipColor: Color { activeAccent }

    var body: some View {
        Group {
            if isCollapsed {
                collapsedDisclosureBar
            } else {
                expandedContent
            }
        }
        .onChange(of: session.sessionKey) { _, _ in
            userUnfolded = false
            showAllSteps = false
        }
        .onChange(of: isGateFocusMode) { _, _ in
            userUnfolded = false
            showAllSteps = false
        }
        .onChange(of: isCompletedOrIdle) { _, _ in
            userUnfolded = false
            showAllSteps = false
        }
    }

    private var collapsedDisclosureBar: some View {
        let iconName: String = {
            if session.hasFailedSteps { return "exclamationmark.circle.fill" }
            if isCompletedOrIdle && allDone { return "checkmark.circle.fill" }
            return "checklist"
        }()
        let iconColor: Color = {
            if session.hasFailedSteps { return palette.error }
            if isCompletedOrIdle && allDone { return palette.running }
            return chipColor
        }()
        let summaryText: String = {
            if isCompletedOrIdle {
                if session.hasFailedSteps { return "\(completedCount)/\(totalCount) steps · failed" }
                if allDone { return "\(completedCount)/\(totalCount) steps completed" }
                return "\(completedCount)/\(totalCount) steps"
            }
            if let active = session.activeStepHeadline {
                return "\(completedCount)/\(totalCount) steps · \(active)"
            }
            if session.hasFailedSteps {
                return "\(completedCount)/\(totalCount) steps · failed"
            }
            return "\(completedCount)/\(totalCount) steps"
        }()

        return Button {
            withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
                userUnfolded = true
            }
        } label: {
            HStack(spacing: 8) {
                Image(systemName: iconName)
                    .font(.system(size: 12.5, weight: .semibold))
                    .foregroundStyle(iconColor)
                    .frame(width: 16, height: 16, alignment: .center)
                    .accessibilityHidden(true)

                Text(summaryText)
                    .font(.system(size: 12, weight: .medium))
                    .monospacedDigit()
                    .foregroundStyle(session.hasFailedSteps ? palette.error : palette.textSecondary)
                    .lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .leading)

                Image(systemName: "chevron.down")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(palette.textMuted)
                    .accessibilityHidden(true)
            }
            .padding(.horizontal, 18)
            .frame(maxWidth: .infinity, minHeight: 34, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(summaryText), collapsed")
        .accessibilityHint("Click to expand plan steps")
    }

    private var expandedContent: some View {
        let windowLimit = hasSubagents ? 3 : 4
        let visibleSteps = showAllSteps ? steps : session.compactPlanSteps(limit: windowLimit)
        let hasOverflow = totalCount > windowLimit

        return VStack(alignment: .leading, spacing: 8) {
            if autoCollapseByDefault {
                Button {
                    withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
                        userUnfolded = false
                    }
                } label: {
                    headerRowContent(showCollapseChevron: true)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Steps, \(completedCount) of \(totalCount), expanded")
                .accessibilityHint("Click to collapse plan steps")
            } else {
                headerRowContent(showCollapseChevron: false)
                    .accessibilityElement(children: .combine)
                    .accessibilityLabel("Steps, \(completedCount) of \(totalCount)")
            }

            integratedProgressBar

            VStack(alignment: .leading, spacing: 6) {
                ForEach(keyedSteps(visibleSteps), id: \.key) { item in
                    stepRow(item.step)
                }
            }

            if hasOverflow {
                Button {
                    withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
                        showAllSteps.toggle()
                    }
                } label: {
                    HStack(spacing: 4) {
                        Text(showAllSteps ? "Show fewer" : "Show all \(totalCount) steps")
                            .font(.system(size: 11.5, weight: .semibold))
                            .monospacedDigit()
                            .foregroundStyle(palette.antigravity)
                        Spacer(minLength: 4)
                        Image(systemName: showAllSteps ? "chevron.up" : "chevron.down")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundStyle(palette.antigravity)
                            .accessibilityHidden(true)
                    }
                    .frame(maxWidth: .infinity, minHeight: 28, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(
                    showAllSteps
                        ? "Show fewer steps, expanded, showing all \(totalCount) steps"
                        : "Show all \(totalCount) steps, collapsed, showing \(visibleSteps.count) of \(totalCount)"
                )
            }
        }
        .padding(.horizontal, 18)
        .padding(.top, 11)
        .padding(.bottom, hasOverflow ? 7 : 11)
    }

    private func headerRowContent(showCollapseChevron: Bool) -> some View {
        HStack(alignment: .center, spacing: 8) {
            Text("STEPS")
                .font(.system(size: 11, weight: .semibold))
                .tracking(0.7)
                .foregroundStyle(palette.textMuted)

            Spacer(minLength: 8)

            Text("\(completedCount)/\(totalCount)")
                .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                .monospacedDigit()
                .foregroundStyle(chipColor)
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(chipColor.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))

            if showCollapseChevron {
                Image(systemName: "chevron.up")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(palette.textMuted)
                    .accessibilityHidden(true)
            }
        }
    }

    @ViewBuilder
    private var integratedProgressBar: some View {
        if totalCount <= 12 {
            HStack(spacing: totalCount > 8 ? 2 : 3) {
                ForEach(Array(steps.enumerated()), id: \.offset) { _, step in
                    Capsule(style: .continuous)
                        .fill(segmentColor(step.state))
                        .frame(maxWidth: .infinity)
                        .frame(height: 4)
                        .animation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0), value: step.state)
                }
            }
            .accessibilityHidden(true)
        } else {
            let fraction = CGFloat(session.stepProgressFraction ?? 0.06)
            GeometryReader { geo in
                let trackWidth = max(0, geo.size.width)
                let clamped = max(0.06, min(1.0, fraction))
                let fillWidth = trackWidth > 0 ? min(trackWidth, max(8, trackWidth * clamped)) : 0
                ZStack(alignment: .leading) {
                    Capsule(style: .continuous)
                        .fill(palette.track)
                    Capsule(style: .continuous)
                        .fill(chipColor)
                        .frame(width: fillWidth)
                        .animation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0), value: fraction)
                }
                .clipShape(Capsule(style: .continuous))
            }
            .frame(height: 4)
            .accessibilityHidden(true)
        }
    }

    @ViewBuilder
    private func stepRow(_ step: RunNode) -> some View {
        let lower = step.state.lowercased()
        let isActive = lower == "active"
        let isError = lower == "error"
        let isDone = lower == "done"
        let isSkipped = lower == "skipped"

        let textColor: Color = {
            if isActive { return palette.textPrimary }
            if isError { return palette.error }
            if isDone { return palette.textSecondary }
            return palette.textMuted
        }()

        HStack(alignment: .top, spacing: 8) {
            Group {
                if isDone {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundStyle(palette.running.opacity(palette.isDark ? 0.88 : 0.92))
                } else if isSkipped {
                    Image(systemName: "minus.circle")
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(palette.textMuted)
                } else if isError {
                    Image(systemName: "exclamationmark.circle.fill")
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundStyle(palette.error)
                } else if isActive {
                    MacStepActiveDot(color: activeAccent)
                } else {
                    Circle()
                        .strokeBorder(palette.textMuted.opacity(0.65), lineWidth: 1.5)
                        .frame(width: 7.5, height: 7.5)
                }
            }
            .frame(width: 16, height: 16, alignment: .center)
            .padding(.top, 1)
            .accessibilityHidden(true)

            Text(step.label)
                .font(.system(size: isActive || isError ? 12.5 : 12, weight: isActive || isError ? .medium : .regular))
                .foregroundStyle(textColor)
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(stepStatusWord(lower)): \(step.label)")
    }

    private func segmentColor(_ state: String) -> Color {
        switch state.lowercased() {
        case "done": return palette.running
        case "skipped": return palette.running.opacity(palette.isDark ? 0.48 : 0.42)
        case "active": return activeAccent
        case "error": return palette.error
        default: return palette.track
        }
    }

    private func keyedSteps(_ list: [RunNode]) -> [(key: String, step: RunNode)] {
        var seen: [String: Int] = [:]
        return list.map { step in
            let count = (seen[step.id] ?? 0) + 1
            seen[step.id] = count
            let key = count == 1 ? step.id : "\(step.id)#\(count)"
            return (key, step)
        }
    }

    private func stepStatusWord(_ lowerState: String) -> String {
        switch lowerState {
        case "done": return "Completed"
        case "skipped": return "Skipped"
        case "error": return "Failed"
        case "active": return "In progress"
        default: return "Pending"
        }
    }
}

// MARK: - Phase 3 + 4A + 4B: Opt-In Permission Approval Card (Diff, Plan, Risk, Session Rules, Questions, Deny & Steer)

struct MacInstrumentGateCard: View {
    let gate: PendingGateInfo
    let allowLocalApproval: Bool
    let isBusy: Bool
    let errorMessage: String?
    let palette: MacPalette
    /// Raw host name (`missionState.host.name`); `hostDisplayName` turns blanks/placeholders into
    /// "your computer".
    var hostName: String? = nil
    /// True while a "More time" request for this gate is in flight.
    var isExtending: Bool = false
    /// "More time"; nil hides the button.
    var onExtend: (() -> Void)? = nil
    let onDecide: (GateDecision, String?, [String: String]?, Bool) -> Void

    @State private var showSteerDrawer = false
    @State private var steerReason = ""
    @State private var planExpanded = false
    @State private var confirmHighRisk = false
    @State private var selectedOptions: [String: Set<String>] = [:]
    @State private var customAnswers: [String: String] = [:]
    /// The decision this card sent while `isBusy`, so only that button shows a spinner.
    @State private var pendingAction: PendingGateAction? = nil
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private enum PendingGateAction {
        case allow, allowForSession, deny, deferToTerminal
    }

    /// Whether `action` is the decision in flight.
    private func isPending(_ action: PendingGateAction) -> Bool {
        isBusy && pendingAction == action
    }

    /// Sends a decision and remembers which button sent it.
    private func decide(
        _ action: PendingGateAction,
        _ decision: GateDecision,
        reason: String? = nil,
        answers: [String: String]? = nil
    ) {
        pendingAction = action
        onDecide(decision, reason, answers, action == .allowForSession)
    }

    private var headerIcon: String {
        switch gate.kind {
        case .planApproval: return "doc.text.magnifyingglass"
        case .fileEdit: return "square.and.pencil"
        case .question: return "questionmark.circle.fill"
        case .command, .generic: return "hand.raised.fill"
        }
    }

    private var headerTitle: String {
        switch gate.kind {
        case .planApproval: return "Plan approval"
        case .fileEdit:
            if let path = gate.targetPath, !path.isEmpty {
                return "Edit · \((path as NSString).lastPathComponent)"
            }
            return "Edit · \(gate.toolName)"
        case .question: return "Question · \(gate.toolName)"
        case .command, .generic: return "Approval · \(gate.toolName)"
        }
    }

    private var riskTint: Color {
        switch gate.riskLevel {
        case .low: return palette.running
        case .medium: return palette.waiting
        case .high: return palette.error
        }
    }

    private var riskIcon: String {
        switch gate.riskLevel {
        case .low: return "checkmark.shield.fill"
        case .medium: return "exclamationmark.shield.fill"
        case .high: return "exclamationmark.octagon.fill"
        }
    }

    private var isInteractiveQuestion: Bool {
        gate.kind == .question && !gate.questions.isEmpty
    }

    /// Short label for the hand-back action. The Mac app always runs on the host, so its
    /// platform is known to be macOS.
    private var deferTitle: String {
        deferActionLabel(hostPlatform: "macos")
    }

    private var deferAccessibilityLabel: String {
        deferActionAccessibilityLabel(hostName: hostName)
    }

    /// "More time" is offered only for lease-capable gates below their cap, and only when this
    /// Mac may answer gates (the loopback extend endpoint applies the same rule as decide).
    private var canOfferMoreTime: Bool {
        onExtend != nil && allowLocalApproval && gate.isExtendable
    }

    private func assembledQuestionAnswers() -> [String: String] {
        var result: [String: String] = [:]
        for q in gate.questions {
            let key = q.question
            let custom = (customAnswers[key] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            if !custom.isEmpty {
                result[key] = custom
            } else if let picked = selectedOptions[key], !picked.isEmpty {
                let ordered = q.options.map(\.label).filter { picked.contains($0) }
                let joined = ordered.isEmpty ? picked.sorted().joined(separator: ", ") : ordered.joined(separator: ", ")
                if !joined.isEmpty {
                    result[key] = joined
                }
            }
        }
        return result
    }

    private func toggleOption(question: GateQuestionItem, label: String) {
        var current = selectedOptions[question.question] ?? []
        if question.multiSelect {
            if current.contains(label) {
                current.remove(label)
            } else {
                current.insert(label)
            }
        } else {
            if current.contains(label) {
                current.removeAll()
            } else {
                current = [label]
            }
        }
        selectedOptions[question.question] = current
        if !current.isEmpty {
            customAnswers[question.question] = ""
        }
    }

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { ctx in
            let nowMs = Int64(ctx.date.timeIntervalSince1970 * 1000)
            let remSec = gate.remainingSeconds(nowMs: nowMs)
            let isUrgent = remSec <= 10
            let currentAnswers = isInteractiveQuestion ? assembledQuestionAnswers() : [:]

            VStack(alignment: .leading, spacing: 10) {
                HStack(alignment: .center, spacing: 6) {
                    Image(systemName: headerIcon)
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(palette.waiting)
                        .accessibilityHidden(true)

                    Text(headerTitle)
                        .font(.system(size: 11, weight: .bold))
                        .tracking(0.6)
                        .textCase(.uppercase)
                        .foregroundStyle(palette.waiting)
                        .lineLimit(1)

                    if let added = gate.linesAdded, let removed = gate.linesRemoved, (added > 0 || removed > 0) {
                        HStack(spacing: 4) {
                            if added > 0 {
                                Text("+\(added)")
                                    .foregroundStyle(palette.running)
                            }
                            if removed > 0 {
                                Text("-\(removed)")
                                    .foregroundStyle(palette.error)
                            }
                        }
                        .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                        .monospacedDigit()
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1.5)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 4, style: .continuous))
                    }

                    Spacer(minLength: 6)

                    // Phase 4B Risk Badge
                    HStack(spacing: 3) {
                        Image(systemName: riskIcon)
                            .font(.system(size: 9.5, weight: .bold))
                            .accessibilityHidden(true)
                        Text(gate.riskLevel.badgeLabel)
                            .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                    }
                    .foregroundStyle(riskTint)
                    .padding(.horizontal, 5.5)
                    .padding(.vertical, 2)
                    .background(riskTint.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 4, style: .continuous)
                            .strokeBorder(riskTint.opacity(0.35), lineWidth: 1)
                    )
                    .accessibilityLabel("Risk level: \(gate.riskLevel.badgeLabel)")

                    Text(gate.countdownLabel(nowMs: nowMs))
                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                        .monospacedDigit()
                        .foregroundStyle(isUrgent ? palette.error : palette.textSecondary)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                        .accessibilityLabel(gate.countdownAccessibilityLabel(nowMs: nowMs))
                }

                let nonEmptyReasons = gate.riskReasons.filter { !$0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
                if !nonEmptyReasons.isEmpty {
                    VStack(alignment: .leading, spacing: 3) {
                        ForEach(Array(nonEmptyReasons.enumerated()), id: \.offset) { _, reason in
                            Text(nonEmptyReasons.count > 1 ? "• \(reason)" : reason)
                                .font(.system(size: 11.5, weight: gate.riskLevel == .high ? .semibold : .medium))
                                .foregroundStyle(gate.riskLevel == .high ? palette.error : palette.textSecondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }

                // Body preview: Interactive Questions, Unified Diff, Plan Approval, or Command Preview
                if isInteractiveQuestion {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(gate.questions) { q in
                            VStack(alignment: .leading, spacing: 6) {
                                HStack(spacing: 5) {
                                    if let header = q.header, !header.isEmpty {
                                        Text(header)
                                            .font(.system(size: 10, weight: .bold, design: .monospaced))
                                            .textCase(.uppercase)
                                            .foregroundStyle(palette.antigravity)
                                            .padding(.horizontal, 5)
                                            .padding(.vertical, 1.5)
                                            .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
                                    }
                                    if q.multiSelect {
                                        Text("Multi-select")
                                            .font(.system(size: 9.5, weight: .semibold, design: .monospaced))
                                            .textCase(.uppercase)
                                            .foregroundStyle(palette.textMuted)
                                    }
                                }

                                Text(q.question)
                                    .font(.system(size: 12.5, weight: .semibold))
                                    .foregroundStyle(palette.textPrimary)
                                    .fixedSize(horizontal: false, vertical: true)

                                if !q.options.isEmpty {
                                    VStack(alignment: .leading, spacing: 5) {
                                        ForEach(q.options) { opt in
                                            let isSelected = selectedOptions[q.question]?.contains(opt.label) == true
                                            Button {
                                                toggleOption(question: q, label: opt.label)
                                            } label: {
                                                HStack(alignment: .top, spacing: 7) {
                                                    Image(systemName: q.multiSelect
                                                        ? (isSelected ? "checkmark.square.fill" : "square")
                                                        : (isSelected ? "largecircle.fill.circle" : "circle"))
                                                        .font(.system(size: 12, weight: .semibold))
                                                        .foregroundStyle(isSelected ? palette.running : palette.textMuted)
                                                        .padding(.top, 1)
                                                    VStack(alignment: .leading, spacing: 2) {
                                                        Text(opt.label)
                                                            .font(.system(size: 12, weight: isSelected ? .semibold : .medium))
                                                            .foregroundStyle(palette.textPrimary)
                                                            .fixedSize(horizontal: false, vertical: true)
                                                        if let desc = opt.description, !desc.isEmpty {
                                                            Text(desc)
                                                                .font(.system(size: 11))
                                                                .foregroundStyle(palette.textSecondary)
                                                                .fixedSize(horizontal: false, vertical: true)
                                                        }
                                                    }
                                                    Spacer(minLength: 0)
                                                }
                                                .padding(.horizontal, 9)
                                                .padding(.vertical, 6)
                                                .background(
                                                    isSelected ? palette.running.opacity(palette.pillTintOpacity) : palette.surface,
                                                    in: RoundedRectangle(cornerRadius: 7, style: .continuous)
                                                )
                                                .overlay(
                                                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                                                        .strokeBorder(isSelected ? palette.running.opacity(0.45) : palette.hairlineStrong, lineWidth: 1)
                                                )
                                            }
                                            .buttonStyle(.plain)
                                        }
                                    }
                                }

                                TextField("Or type a custom answer…", text: Binding(
                                    get: { customAnswers[q.question] ?? "" },
                                    set: { val in
                                        customAnswers[q.question] = val
                                        if !val.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                                            selectedOptions[q.question] = []
                                        }
                                    }
                                ))
                                .textFieldStyle(.roundedBorder)
                                .font(.system(size: 12))
                                .accessibilityLabel("Custom answer for \(q.question)")
                            }
                            .padding(9)
                            .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 8, style: .continuous)
                                    .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                            )
                        }
                    }
                } else if let diff = gate.diffPreview, !diff.isEmpty {
                    VStack(alignment: .leading, spacing: 4) {
                        if let path = gate.targetPath, !path.isEmpty {
                            Text(path)
                                .font(.system(size: 11, weight: .medium, design: .monospaced))
                                .foregroundStyle(palette.textSecondary)
                                .lineLimit(1)
                                .truncationMode(.middle)
                        }
                        MacCompactDiffView(diffText: diff, palette: palette)
                            .frame(maxHeight: 176)
                    }
                } else if let plan = gate.planPreview, !plan.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        ScrollView(.vertical, showsIndicators: true) {
                            Text(plan)
                                .font(.system(size: 12, weight: .regular))
                                .foregroundStyle(palette.textPrimary)
                                .lineSpacing(3)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .fixedSize(horizontal: false, vertical: true)
                                .textSelection(.enabled)
                        }
                        .frame(maxHeight: planExpanded ? 250 : 124)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 8)
                        .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                        )

                        if plan.count > 260 {
                            Button {
                                withAnimation(reduceMotion ? nil : .easeOut(duration: 0.18)) {
                                    planExpanded.toggle()
                                }
                            } label: {
                                Text(planExpanded ? "Show less" : "Expand full plan")
                                    .font(.system(size: 11, weight: .semibold))
                                    .foregroundStyle(palette.antigravity)
                            }
                            .buttonStyle(.plain)
                        }
                    }
                } else {
                    ScrollView(.vertical, showsIndicators: true) {
                        Text(gate.commandPreview.isEmpty ? gate.toolName : gate.commandPreview)
                            .font(.system(size: 12, weight: .regular, design: .monospaced))
                            .foregroundStyle(palette.textPrimary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                    }
                    .frame(maxHeight: 112)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 8)
                    .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                    )
                }

                if let errorMessage, !errorMessage.isEmpty {
                    Text(errorMessage)
                        .font(.system(size: 11.5, weight: .medium))
                        .foregroundStyle(palette.error)
                        .fixedSize(horizontal: false, vertical: true)
                }

                if remSec == 0 {
                    // The window closed on this clock but the daemon still holds the gate: explain
                    // the wait instead of leaving a row of disabled buttons.
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Image(systemName: "hourglass")
                            .font(.callout.weight(.semibold))
                            .foregroundStyle(palette.textSecondary)
                            .accessibilityHidden(true)
                        Text(gateWaitingForHostLabel(hostName: hostName))
                            .font(.callout.weight(.medium))
                            .foregroundStyle(palette.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading)
                    .accessibilityElement(children: .combine)
                } else if allowLocalApproval {
                    if isInteractiveQuestion {
                        HStack(spacing: 7) {
                            gateButton(
                                title: "Submit answer",
                                icon: "paperplane.fill",
                                tint: palette.running,
                                filled: true,
                                disabled: isBusy || remSec == 0 || currentAnswers.isEmpty,
                                spinning: isPending(.allow)
                            ) {
                                decide(.allow, .allow, answers: currentAnswers)
                            }

                            gateButton(
                                title: deferTitle,
                                icon: "terminal",
                                tint: palette.textSecondary,
                                filled: false,
                                disabled: isBusy || remSec == 0,
                                accessibilityLabel: deferAccessibilityLabel,
                                spinning: isPending(.deferToTerminal)
                            ) {
                                decide(.deferToTerminal, .deferToTerminal)
                            }
                        }
                    } else if showSteerDrawer {
                        VStack(alignment: .leading, spacing: 8) {
                            ScrollView(.horizontal, showsIndicators: false) {
                                HStack(spacing: 6) {
                                    ForEach(gate.contextualSteerChips, id: \.self) { chip in
                                        Button {
                                            steerReason = chip
                                        } label: {
                                            Text(chip)
                                                .font(.system(size: 11, weight: .medium))
                                                .foregroundStyle(steerReason == chip ? palette.error : palette.textSecondary)
                                                .padding(.horizontal, 8)
                                                .padding(.vertical, 4)
                                                .background(
                                                    steerReason == chip
                                                        ? palette.error.opacity(palette.pillTintOpacity)
                                                        : palette.surface,
                                                    in: RoundedRectangle(cornerRadius: 5, style: .continuous)
                                                )
                                                .overlay(
                                                    RoundedRectangle(cornerRadius: 5, style: .continuous)
                                                        .strokeBorder(
                                                            steerReason == chip ? palette.error.opacity(0.45) : palette.hairlineStrong,
                                                            lineWidth: 1
                                                        )
                                                )
                                        }
                                        .buttonStyle(.plain)
                                    }
                                }
                            }

                            TextField("Tell the agent what to do instead… (optional)", text: $steerReason)
                                .textFieldStyle(.roundedBorder)
                                .font(.system(size: 12))
                                .accessibilityLabel("Reason for denying and steering the agent")
                                .onSubmit {
                                    let trimmed = steerReason.trimmingCharacters(in: .whitespacesAndNewlines)
                                    decide(.deny, .deny, reason: trimmed.isEmpty ? nil : trimmed)
                                }

                            HStack(spacing: 7) {
                                gateButton(
                                    title: steerReason.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "Deny now" : "Deny & steer",
                                    icon: "arrow.uturn.backward",
                                    tint: palette.error,
                                    filled: true,
                                    disabled: isBusy || remSec == 0,
                                    spinning: isPending(.deny)
                                ) {
                                    let trimmed = steerReason.trimmingCharacters(in: .whitespacesAndNewlines)
                                    decide(.deny, .deny, reason: trimmed.isEmpty ? nil : trimmed)
                                }

                                gateButton(
                                    title: "Cancel",
                                    icon: "xmark",
                                    tint: palette.textSecondary,
                                    filled: false,
                                    disabled: isBusy
                                ) {
                                    withAnimation(reduceMotion ? nil : .easeOut(duration: 0.16)) {
                                        showSteerDrawer = false
                                    }
                                }
                            }
                        }
                        .padding(9)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(palette.error.opacity(0.28), lineWidth: 1)
                        )
                    } else if confirmHighRisk && gate.riskLevel == .high {
                        VStack(alignment: .leading, spacing: 7) {
                            Text("High-risk action — confirm before allowing execution.")
                                .font(.system(size: 11.5, weight: .semibold))
                                .foregroundStyle(palette.error)
                            HStack(spacing: 7) {
                                gateButton(
                                    title: "Confirm high-risk allow",
                                    icon: "exclamationmark.shield.fill",
                                    tint: palette.error,
                                    filled: true,
                                    disabled: isBusy || remSec == 0,
                                    spinning: isPending(.allow)
                                ) {
                                    confirmHighRisk = false
                                    decide(.allow, .allow)
                                }
                                gateButton(
                                    title: "Cancel",
                                    icon: "xmark",
                                    tint: palette.textSecondary,
                                    filled: false,
                                    disabled: isBusy
                                ) {
                                    confirmHighRisk = false
                                }
                            }
                        }
                        .padding(9)
                        .background(palette.error.opacity(palette.isDark ? 0.12 : 0.08), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(palette.error.opacity(0.38), lineWidth: 1)
                        )
                    } else {
                        VStack(alignment: .leading, spacing: 7) {
                            HStack(spacing: 7) {
                                gateButton(
                                    title: gate.kind == .planApproval ? "Approve plan" : "Allow",
                                    icon: "checkmark",
                                    tint: gate.riskLevel == .high ? palette.waiting : palette.running,
                                    filled: true,
                                    disabled: isBusy || remSec == 0,
                                    spinning: isPending(.allow)
                                ) {
                                    if gate.riskLevel == .high {
                                        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.16)) {
                                            confirmHighRisk = true
                                        }
                                    } else {
                                        decide(.allow, .allow)
                                    }
                                }

                                gateButton(
                                    title: gate.kind == .planApproval ? "Revise" : "Deny & steer",
                                    icon: "xmark",
                                    tint: palette.error,
                                    filled: true,
                                    disabled: isBusy || remSec == 0
                                ) {
                                    withAnimation(reduceMotion ? nil : .easeOut(duration: 0.18)) {
                                        showSteerDrawer = true
                                    }
                                }

                                gateButton(
                                    title: deferTitle,
                                    icon: "terminal",
                                    tint: palette.textSecondary,
                                    filled: false,
                                    disabled: isBusy || remSec == 0,
                                    accessibilityLabel: deferAccessibilityLabel,
                                    spinning: isPending(.deferToTerminal)
                                ) {
                                    decide(.deferToTerminal, .deferToTerminal)
                                }
                            }

                            if let rule = gate.sessionRuleSuggestion, !rule.isEmpty, gate.riskLevel != .high {
                                Button {
                                    decide(.allowForSession, .allow)
                                } label: {
                                    HStack(spacing: 5) {
                                        if isPending(.allowForSession) {
                                            ProgressView()
                                                .controlSize(.mini)
                                                .accessibilityHidden(true)
                                        } else {
                                            Image(systemName: "clock.arrow.circlepath")
                                                .font(.system(size: 10.5, weight: .semibold))
                                                .accessibilityHidden(true)
                                        }
                                        Text("Allow ‘\(rule)’ for this session (30m)")
                                            .font(.system(size: 11, weight: .semibold))
                                            .lineLimit(1)
                                            .truncationMode(.middle)
                                        Spacer(minLength: 0)
                                    }
                                    .foregroundStyle(palette.antigravity)
                                    .padding(.horizontal, 9)
                                    .padding(.vertical, 6)
                                    .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                                            .strokeBorder(palette.antigravity.opacity(0.32), lineWidth: 1)
                                    )
                                }
                                .buttonStyle(MacInstrumentPressStyle())
                                .disabled(isBusy || remSec == 0)
                            }
                        }
                    }

                    if canOfferMoreTime {
                        moreTimeButton
                    }
                } else {
                    Text("Local Mac approvals are off. Answer in Terminal or enable this Mac in Settings.")
                        .font(.system(size: 11.5))
                        .foregroundStyle(palette.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 12)
            .background((gate.riskLevel == .high ? palette.error : palette.waiting).opacity(palette.isDark ? 0.07 : 0.05))
            .onChange(of: remSec == 0) { _, isWaitingForHost in
                // The action buttons the user may have focused just disappeared: say why, once
                // per transition (Android marks the same line as a polite live region).
                guard isWaitingForHost else { return }
                postMacAccessibilityAnnouncement(gateWaitingForHostLabel(hostName: hostName))
            }
            .onChange(of: gate.gateId) { _, _ in
                confirmHighRisk = false
                showSteerDrawer = false
                steerReason = ""
                selectedOptions = [:]
                customAnswers = [:]
                pendingAction = nil
            }
            .onChange(of: isBusy) { _, busy in
                if !busy { pendingAction = nil }
            }
        }
    }

    private func gateButton(
        title: String,
        icon: String,
        tint: Color,
        filled: Bool,
        disabled: Bool,
        accessibilityLabel: String? = nil,
        spinning: Bool = false,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 5) {
                if spinning {
                    ProgressView()
                        .controlSize(.mini)
                        .accessibilityHidden(true)
                } else {
                    Image(systemName: icon)
                        .font(.system(size: 11, weight: .bold))
                        .accessibilityHidden(true)
                }
                Text(title)
                    .font(.system(size: 12, weight: .semibold))
                    .lineLimit(1)
            }
            .foregroundStyle(tint)
            .frame(maxWidth: .infinity)
            .frame(minHeight: 36)
            .background(
                filled ? tint.opacity(palette.pillTintOpacity) : palette.surface,
                in: RoundedRectangle(cornerRadius: 8, style: .continuous)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .strokeBorder(filled ? tint.opacity(0.38) : palette.hairlineStrong, lineWidth: 1)
            )
            .opacity(disabled ? 0.55 : 1.0)
        }
        .buttonStyle(MacInstrumentPressStyle())
        .disabled(disabled)
        .accessibilityLabel(accessibilityLabel ?? title)
    }

    /// Secondary "More time" action for lease-capable gates. It has its own busy state
    /// (`isExtending`) so it never blocks Allow/Deny, but it waits while a decision is in flight.
    private var moreTimeButton: some View {
        // "Up to": the daemon caps the new deadline at `maxExpiresAtMs`, so the last step can be
        // shorter than a minute. Same string as the iOS hint and the Android description.
        let moreTimeHint = "Adds up to a minute before this goes back to \(hostDisplayName(hostName))."
        let disabled = isBusy || isExtending
        let busyValue: String = isExtending ? "Adding time" : ""
        return Button {
            onExtend?()
        } label: {
            HStack(spacing: 5) {
                if isExtending {
                    ProgressView()
                        .controlSize(.mini)
                        .accessibilityHidden(true)
                } else {
                    Image(systemName: "plus.circle")
                        .font(.callout.weight(.semibold))
                        .accessibilityHidden(true)
                }
                Text("More time")
                    .font(.callout.weight(.semibold))
                    .lineLimit(1)
            }
            .foregroundStyle(palette.textSecondary)
            .padding(.horizontal, 12)
            .frame(minHeight: 32)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .strokeBorder(palette.hairlineStrong, lineWidth: 1)
            )
            .opacity(disabled ? 0.55 : 1.0)
        }
        .buttonStyle(MacInstrumentPressStyle())
        .disabled(disabled)
        .help(moreTimeHint)
        .accessibilityLabel("More time")
        .accessibilityValue(busyValue)
        .accessibilityHint(moreTimeHint)
    }
}

struct MacCompactDiffView: View {
    let diffText: String
    let palette: MacPalette

    var body: some View {
        let lines = diffText.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        ScrollView([.vertical, .horizontal], showsIndicators: true) {
            VStack(alignment: .leading, spacing: 1) {
                ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                    let isAdd = line.hasPrefix("+") && !line.hasPrefix("+++")
                    let isDel = line.hasPrefix("-") && !line.hasPrefix("---")
                    let isHunk = line.hasPrefix("@@")
                    let fg: Color = isAdd
                        ? palette.running
                        : isDel ? palette.error
                        : isHunk ? palette.antigravity
                        : palette.textSecondary
                    let bg: Color = isAdd
                        ? palette.running.opacity(palette.isDark ? 0.14 : 0.10)
                        : isDel ? palette.error.opacity(palette.isDark ? 0.14 : 0.10)
                        : Color.clear

                    Text(line.isEmpty ? " " : line)
                        .font(.system(size: 11.5, weight: isHunk ? .semibold : .regular, design: .monospaced))
                        .foregroundStyle(fg)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 1)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(bg)
                }
            }
            .padding(.vertical, 6)
            .textSelection(.enabled)
        }
        .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
        )
    }
}

struct MacPassiveQuestionsCard: View {
    let questions: [GateQuestionItem]
    let palette: MacPalette

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                Image(systemName: "questionmark.circle.fill")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(palette.waiting)
                Text("AGENT QUESTION (ANSWER IN IDE / TERMINAL)")
                    .font(.system(size: 10.5, weight: .bold))
                    .tracking(0.6)
                    .foregroundStyle(palette.waiting)
            }

            ForEach(questions) { q in
                VStack(alignment: .leading, spacing: 5) {
                    Text(q.question)
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                    if !q.options.isEmpty {
                        VStack(alignment: .leading, spacing: 3) {
                            ForEach(q.options) { opt in
                                HStack(alignment: .firstTextBaseline, spacing: 6) {
                                    Text("•")
                                        .foregroundStyle(palette.waiting)
                                    Text(opt.label)
                                        .font(.system(size: 11.5, weight: .medium))
                                        .foregroundStyle(palette.textSecondary)
                                        .fixedSize(horizontal: false, vertical: true)
                                }
                            }
                        }
                    }
                }
                .padding(9)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                )
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 10)
    }
}

struct MacPassiveApprovalCard: View {
    let waiting: WaitingState
    let palette: MacPalette

    private var headerTitle: String {
        if let badge = waiting.passiveApprovalToolBadge {
            return "APPROVAL · \(badge) (APPROVE IN IDE / TERMINAL)"
        }
        return "TOOL APPROVAL (APPROVE IN IDE / TERMINAL)"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                Image(systemName: "hand.raised.fill")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(palette.waiting)
                Text(headerTitle)
                    .font(.system(size: 10.5, weight: .bold))
                    .tracking(0.6)
                    .foregroundStyle(palette.waiting)
            }

            if let code = waiting.passiveApprovalCodePreview {
                Text(code)
                    .font(.system(size: 12, weight: .regular, design: .monospaced))
                    .foregroundStyle(palette.textPrimary)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
                    .padding(9)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                    )
            }

            if let caption = waiting.passiveApprovalCaption {
                Text(caption)
                    .font(.system(size: 11.5, weight: .medium))
                    .foregroundStyle(palette.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 10)
    }
}

struct MacCatchUpDigestBanner: View {
    let digest: CatchUpDigest
    let palette: MacPalette
    let onDismiss: () -> Void

    @State private var expanded = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Image(systemName: "clock.arrow.trianglehead.counterclockwise.rotate.90")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(palette.antigravity)
                Text("WHILE YOU WERE AWAY")
                    .font(.system(size: 10.5, weight: .bold))
                    .tracking(0.6)
                    .foregroundStyle(palette.antigravity)
                Spacer(minLength: 4)
                Button(expanded ? "Hide" : "Details") {
                    expanded.toggle()
                }
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundStyle(palette.antigravity)
                .buttonStyle(.plain)

                Button {
                    onDismiss()
                } label: {
                    Image(systemName: "xmark")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundStyle(palette.textMuted)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Dismiss catch-up summary")
            }

            HStack(spacing: 10) {
                if digest.completedTurns > 0 {
                    Text("\(digest.completedTurns) done")
                        .foregroundStyle(palette.running)
                }
                if digest.filesTouchedCount > 0 {
                    Text("\(digest.filesTouchedCount) files")
                        .foregroundStyle(palette.textSecondary)
                }
                if digest.waitingCount > 0 {
                    Text("\(digest.waitingCount) waiting")
                        .foregroundStyle(palette.waiting)
                }
                if digest.errorCount > 0 {
                    Text("\(digest.errorCount) errors")
                        .foregroundStyle(palette.error)
                }
            }
            .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
            .monospacedDigit()

            if expanded && !digest.highlights.isEmpty {
                VStack(alignment: .leading, spacing: 3) {
                    ForEach(digest.highlights, id: \.self) { item in
                        Text("• \(item)")
                            .font(.system(size: 11.5))
                            .foregroundStyle(palette.textSecondary)
                    }
                }
                .padding(.top, 2)
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(palette.antigravity.opacity(palette.isDark ? 0.10 : 0.07))
        .overlay(alignment: .bottom) {
            Rectangle().fill(palette.hairline).frame(height: 1)
        }
    }
}

struct MacSteeringPostItDrawer: View {
    let session: SessionSnapshot
    let steeringEnabled: Bool
    let isBusy: Bool
    let palette: MacPalette
    let onSendNote: (SteeringMode, String) -> Void
    let onCancelQueued: () -> Void
    let onRequestBrake: (String?) -> Void
    let onClose: () -> Void

    @State private var mode: SteeringMode = .whisper
    @State private var noteText = ""

    private let quickChips = [
        "Keep diff minimal",
        "Run tests after this edit",
        "Don't touch unrelated files",
        "Summarize findings next",
    ]

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack {
                Image(systemName: "note.text.badge.plus")
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundStyle(palette.antigravity)
                Text("AGENT POST-IT")
                    .font(.system(size: 11, weight: .bold))
                    .tracking(0.6)
                    .foregroundStyle(palette.antigravity)
                Spacer()
                Button {
                    onClose()
                } label: {
                    Image(systemName: "xmark")
                        .font(.system(size: 10.5, weight: .bold))
                        .foregroundStyle(palette.textMuted)
                }
                .buttonStyle(.plain)
            }

            if !steeringEnabled {
                Text("Agent Post-It steering is off. Enable it in Settings → Features to whisper mid-flight or queue follow-ups.")
                    .font(.system(size: 11.5))
                    .foregroundStyle(palette.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                Picker("", selection: $mode) {
                    Text("Whisper (next step)").tag(SteeringMode.whisper)
                    Text("Queue (after turn)").tag(SteeringMode.turnEnd)
                }
                .pickerStyle(.segmented)
                .labelsHidden()

                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(quickChips, id: \.self) { chip in
                            Button(chip) {
                                noteText = chip
                            }
                            .font(.system(size: 10.5, weight: .medium))
                            .foregroundStyle(palette.textSecondary)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4)
                            .background(palette.surface, in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 5, style: .continuous)
                                    .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                            )
                            .buttonStyle(.plain)
                        }
                    }
                }

                TextField(
                    mode == .whisper ? "Whisper a redirect for the next step…" : "Queue a follow-up for turn end…",
                    text: $noteText
                )
                .textFieldStyle(.roundedBorder)
                .font(.system(size: 12))
                .onSubmit {
                    let clean = noteText.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !clean.isEmpty {
                        onSendNote(mode, clean)
                        noteText = ""
                    }
                }

                HStack(spacing: 7) {
                    Button {
                        let clean = noteText.trimmingCharacters(in: .whitespacesAndNewlines)
                        guard !clean.isEmpty else { return }
                        onSendNote(mode, clean)
                        noteText = ""
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: "paperplane.fill")
                                .font(.system(size: 10.5, weight: .bold))
                            Text(mode == .whisper ? "Whisper" : "Queue")
                                .font(.system(size: 12, weight: .semibold))
                        }
                        .foregroundStyle(palette.antigravity)
                        .frame(maxWidth: .infinity)
                        .frame(minHeight: 32)
                        .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 7, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 7, style: .continuous)
                                .strokeBorder(palette.antigravity.opacity(0.36), lineWidth: 1)
                        )
                    }
                    .buttonStyle(MacInstrumentPressStyle())
                    .disabled(isBusy || noteText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)

                    if session.status == .running && !session.brakePending {
                        Button {
                            onRequestBrake(nil)
                        } label: {
                            HStack(spacing: 4) {
                                Image(systemName: "pause.circle.fill")
                                    .font(.system(size: 11, weight: .bold))
                                Text("Pause Turn")
                                    .font(.system(size: 12, weight: .semibold))
                            }
                            .foregroundStyle(palette.error)
                            .padding(.horizontal, 10)
                            .frame(minHeight: 32)
                            .background(palette.error.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 7, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 7, style: .continuous)
                                    .strokeBorder(palette.error.opacity(0.36), lineWidth: 1)
                            )
                        }
                        .buttonStyle(MacInstrumentPressStyle())
                        .disabled(isBusy)
                    }
                }

                if session.pendingSteeringCount > 0 || session.brakePending {
                    HStack {
                        Text(session.brakePending ? "Clean pause pending at next tool step" : "\(session.pendingSteeringCount) note(s) queued")
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(palette.waiting)
                        Spacer()
                        Button("Clear") {
                            onCancelQueued()
                        }
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(palette.error)
                        .buttonStyle(.plain)
                    }
                }
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(palette.inset)
        .overlay(alignment: .top) {
            Rectangle().fill(palette.hairline).frame(height: 1)
        }
    }
}

struct MacInstrumentAdvisoryBanner: View {
    let advisories: [SessionAdvisory]
    let palette: MacPalette
    var onSelectRelated: ((String) -> Void)? = nil
    var onRequestHandoff: ((AgentKind?) -> Void)? = nil
    var onRequestBrake: (() -> Void)? = nil

    @State private var showAll = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var sortedAdvisories: [SessionAdvisory] {
        advisories.sorted { severityRank($0.severity) > severityRank($1.severity) }
    }

    private func severityRank(_ s: AdvisorySeverity) -> Int {
        switch s {
        case .critical: return 3
        case .warning: return 2
        case .info: return 1
        }
    }

    private func badgeLabel(for kind: AdvisoryKind) -> String {
        switch kind {
        case .fileCollision: return "FILE COLLISION"
        case .repoConcurrentEdit: return "CONCURRENT EDIT"
        case .fixLoop: return "FIX LOOP"
        case .toolStall: return "STALLED TOOL"
        case .contextRot: return "CONTEXT ROT"
        case .unknown: return "ADVISORY"
        }
    }

    var body: some View {
        let ordered = sortedAdvisories
        let visible = (ordered.count > 1 && !showAll) ? Array(ordered.prefix(1)) : ordered
        let hiddenCount = max(0, ordered.count - visible.count)

        VStack(alignment: .leading, spacing: 7) {
            ForEach(visible) { adv in
                let isCritical = adv.severity == .critical
                let tint = isCritical ? palette.error : palette.waiting
                let badgeText = badgeLabel(for: adv.kind)
                let icon = isCritical ? "exclamationmark.triangle.fill" : "exclamationmark.circle.fill"

                VStack(alignment: .leading, spacing: 5) {
                    HStack(spacing: 6) {
                        Image(systemName: icon)
                            .font(.system(size: 11, weight: .bold))
                            .foregroundStyle(tint)
                            .accessibilityHidden(true)
                        Text(badgeText)
                            .font(.system(size: 10.5, weight: .bold))
                            .tracking(0.6)
                            .foregroundStyle(tint)
                        Spacer(minLength: 6)
                        if let sibling = adv.relatedSessions.first, let onSelectRelated {
                            Button("Inspect Other") {
                                onSelectRelated(sibling)
                            }
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(tint)
                            .buttonStyle(.plain)
                        } else if adv.kind == .contextRot, let onRequestHandoff {
                            Button("Baton Pass") {
                                onRequestHandoff(nil)
                            }
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(tint)
                            .buttonStyle(.plain)
                        }
                        if (adv.kind == .fixLoop || adv.kind == .toolStall || adv.kind == .fileCollision),
                           let onRequestBrake
                        {
                            Button("Pause Turn") {
                                onRequestBrake()
                            }
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(palette.error)
                            .buttonStyle(.plain)
                        }
                    }

                    Text(adv.title)
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                        .lineLimit(2)

                    if let detail = adv.detail, !detail.isEmpty {
                        Text(detail)
                            .font(.system(size: 11.5))
                            .foregroundStyle(palette.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 9)
                .background(tint.opacity(palette.isDark ? 0.11 : 0.08), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .strokeBorder(tint.opacity(0.32), lineWidth: 1)
                )
            }

            if ordered.count > 1 {
                let hasCriticalHidden = ordered.dropFirst().contains { $0.severity == .critical }
                let toggleTint = hasCriticalHidden ? palette.error : palette.waiting
                Button {
                    withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
                        showAll.toggle()
                    }
                } label: {
                    HStack(spacing: 5) {
                        Text(showAll ? "Hide extra advisories" : "+\(hiddenCount) more \(hiddenCount == 1 ? "advisory" : "advisories")")
                            .font(.system(size: 11.5, weight: .semibold))
                            .foregroundStyle(toggleTint)
                        Spacer(minLength: 4)
                        Image(systemName: showAll ? "chevron.up" : "chevron.down")
                            .font(.system(size: 9.5, weight: .semibold))
                            .foregroundStyle(toggleTint)
                            .accessibilityHidden(true)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                    .background(toggleTint.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 7, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 7, style: .continuous)
                            .strokeBorder(toggleTint.opacity(0.28), lineWidth: 1)
                    )
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 10)
    }
}

private enum MacOutcomeBlock {
    case heading(level: Int, text: String)
    case paragraph(text: String)
    case bullet(text: String)
    case numbered(num: String, text: String)
    case blockquote(text: String)
    case rule
    case code(language: String?, body: String)
}

private func macParseOutcomeBlocks(_ source: String) -> [MacOutcomeBlock] {
    let lines = source
        .replacingOccurrences(of: "\r\n", with: "\n")
        .split(separator: "\n", omittingEmptySubsequences: false)
        .map(String.init)
    var blocks: [MacOutcomeBlock] = []
    var idx = 0
    while idx < lines.count {
        let trimmed = lines[idx].trimmingCharacters(in: .whitespaces)
        if trimmed.isEmpty {
            idx += 1
            continue
        }
        if trimmed.hasPrefix("```") || trimmed.hasPrefix("~~~") {
            let fence = String(trimmed.prefix(3))
            let lang = String(trimmed.dropFirst(3)).trimmingCharacters(in: .whitespaces)
            var codeLines: [String] = []
            idx += 1
            while idx < lines.count {
                if lines[idx].trimmingCharacters(in: .whitespaces).hasPrefix(fence) {
                    idx += 1
                    break
                }
                codeLines.append(lines[idx])
                idx += 1
            }
            blocks.append(.code(language: lang.isEmpty ? nil : lang, body: codeLines.joined(separator: "\n")))
            continue
        }
        let compactRule = trimmed.replacingOccurrences(of: " ", with: "")
        if compactRule.count >= 3 && (compactRule.allSatisfy { $0 == "-" } || compactRule.allSatisfy { $0 == "*" } || compactRule.allSatisfy { $0 == "_" }) {
            blocks.append(.rule)
            idx += 1
            continue
        }
        var hashes = 0
        for ch in trimmed {
            if ch == "#" { hashes += 1 } else { break }
        }
        if hashes >= 1 && hashes <= 6 {
            let rest = trimmed.dropFirst(hashes)
            if rest.first == " " {
                let text = rest.trimmingCharacters(in: .whitespaces)
                if !text.isEmpty {
                    blocks.append(.heading(level: hashes, text: text))
                    idx += 1
                    continue
                }
            }
        }
        if trimmed.hasPrefix("> ") || trimmed == ">" {
            var qLines: [String] = []
            while idx < lines.count {
                let t = lines[idx].trimmingCharacters(in: .whitespaces)
                if t.hasPrefix("> ") {
                    qLines.append(String(t.dropFirst(2)))
                    idx += 1
                } else if t == ">" {
                    idx += 1
                } else {
                    break
                }
            }
            if !qLines.isEmpty {
                blocks.append(.blockquote(text: qLines.joined(separator: "\n")))
            }
            continue
        }
        if (trimmed.hasPrefix("- ") || trimmed.hasPrefix("* ") || trimmed.hasPrefix("+ ") || trimmed.hasPrefix("• ")) && trimmed.count > 2 {
            blocks.append(.bullet(text: String(trimmed.dropFirst(2)).trimmingCharacters(in: .whitespaces)))
            idx += 1
            continue
        }
        if let dot = trimmed.firstIndex(where: { $0 == "." || $0 == ")" }),
           dot > trimmed.startIndex,
           trimmed[..<dot].allSatisfy(\.isNumber)
        {
            let after = trimmed.index(after: dot)
            if after < trimmed.endIndex, trimmed[after] == " " {
                let num = String(trimmed[..<dot])
                let body = String(trimmed[trimmed.index(after: after)...]).trimmingCharacters(in: .whitespaces)
                blocks.append(.numbered(num: num, text: body))
                idx += 1
                continue
            }
        }
        var para: [String] = [trimmed]
        idx += 1
        while idx < lines.count {
            let t = lines[idx].trimmingCharacters(in: .whitespaces)
            if t.isEmpty || t.hasPrefix("```") || t.hasPrefix("~~~") || t.hasPrefix("# ") || t.hasPrefix("## ")
                || t.hasPrefix("### ") || t.hasPrefix("- ") || t.hasPrefix("* ") || t.hasPrefix("• ")
                || t.hasPrefix("> ")
            {
                break
            }
            para.append(t)
            idx += 1
        }
        let isTable = para.allSatisfy { $0.hasPrefix("|") }
        blocks.append(.paragraph(text: para.joined(separator: isTable ? "\n" : " ")))
    }
    return blocks
}

private func macSafeInlineMarkdown(_ raw: String, accentColor: Color) -> Text {
    let options = AttributedString.MarkdownParsingOptions(
        interpretedSyntax: .inlineOnlyPreservingWhitespace
    )
    guard var parsed = try? AttributedString(markdown: raw, options: options) else {
        return Text(raw)
    }
    for run in parsed.runs {
        if run.link != nil {
            parsed[run.range].link = nil
            parsed[run.range].foregroundColor = accentColor
        }
        if let intent = run.inlinePresentationIntent, intent.contains(.code) {
            parsed[run.range].font = .system(size: 11.5, design: .monospaced)
            parsed[run.range].foregroundColor = accentColor
        }
    }
    return Text(parsed)
}

private struct MacCompactMarkdownView: View {
    let markdown: String
    let palette: MacPalette

    var body: some View {
        let blocks = macParseOutcomeBlocks(markdown)
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(blocks.enumerated()), id: \.offset) { _, block in
                switch block {
                case .heading(let level, let text):
                    macSafeInlineMarkdown(text, accentColor: palette.antigravity)
                        .font(.system(size: level <= 2 ? 13 : 12.5, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                        .padding(.top, 2)
                case .paragraph(let text):
                    macSafeInlineMarkdown(text, accentColor: palette.antigravity)
                        .font(.system(size: 12))
                        .foregroundStyle(palette.textPrimary)
                        .lineSpacing(3)
                        .fixedSize(horizontal: false, vertical: true)
                case .bullet(let text):
                    HStack(alignment: .top, spacing: 6) {
                        Text("•")
                            .font(.system(size: 12, weight: .bold))
                            .foregroundStyle(palette.antigravity)
                        macSafeInlineMarkdown(text, accentColor: palette.antigravity)
                            .font(.system(size: 12))
                            .foregroundStyle(palette.textPrimary)
                            .lineSpacing(2.5)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                case .numbered(let num, let text):
                    HStack(alignment: .top, spacing: 6) {
                        Text("\(num).")
                            .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                            .foregroundStyle(palette.antigravity)
                            .monospacedDigit()
                        macSafeInlineMarkdown(text, accentColor: palette.antigravity)
                            .font(.system(size: 12))
                            .foregroundStyle(palette.textPrimary)
                            .lineSpacing(2.5)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                case .blockquote(let text):
                    HStack(alignment: .top, spacing: 7) {
                        RoundedRectangle(cornerRadius: 1.5, style: .continuous)
                            .fill(palette.antigravity.opacity(0.55))
                            .frame(width: 2.5)
                        macSafeInlineMarkdown(text, accentColor: palette.antigravity)
                            .font(.system(size: 11.5))
                            .italic()
                            .foregroundStyle(palette.textSecondary)
                            .lineSpacing(2.5)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .padding(.vertical, 4)
                    .padding(.horizontal, 7)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                case .rule:
                    Rectangle()
                        .fill(palette.hairline)
                        .frame(height: 1)
                case .code(let lang, let body):
                    VStack(alignment: .leading, spacing: 4) {
                        if let lang {
                            Text(lang.uppercased())
                                .font(.system(size: 9.5, weight: .semibold, design: .monospaced))
                                .foregroundStyle(palette.textMuted)
                        }
                        ScrollView(.horizontal, showsIndicators: false) {
                            Text(body)
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundStyle(palette.textPrimary)
                                .fixedSize(horizontal: true, vertical: true)
                        }
                    }
                    .padding(8)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .textSelection(.enabled)
        .environment(\.openURL, OpenURLAction { _ in .handled })
    }
}

struct MacInstrumentOutcomeCard: View {
    let markdown: String
    let preview: String?
    let closingQuestion: String?
    let hasRichStructure: Bool
    let palette: MacPalette

    @State private var expanded = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var cleanLead: String {
        if let p = preview?.trimmingCharacters(in: .whitespacesAndNewlines), !p.isEmpty {
            return p
        }
        return markdown.replacingOccurrences(of: "\n", with: " ").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private var isSingleParagraphQuestion: Bool {
        guard let q = closingQuestion?.trimmingCharacters(in: .whitespacesAndNewlines), !q.isEmpty else {
            return false
        }
        return cleanLead.caseInsensitiveCompare(q) == .orderedSame
    }

    private var canExpand: Bool {
        if isSingleParagraphQuestion {
            return cleanLead.count > 90
        }
        return hasRichStructure || cleanLead.count > 90 || closingQuestion != nil
    }

    private func toggleExpanded() {
        withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
            expanded.toggle()
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if !expanded && canExpand {
                Button(action: toggleExpanded) {
                    VStack(alignment: .leading, spacing: 6) {
                        headerContent
                            .padding(.vertical, 2)
                        collapsedBody
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityElement(children: .combine)
                .accessibilityValue("Collapsed")
            } else if expanded {
                Button(action: toggleExpanded) {
                    headerContent
                        .padding(.vertical, 2)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(closingQuestion != nil ? "Agent summary with question" : "Agent summary")
                .accessibilityValue("Expanded")

                ScrollView(.vertical, showsIndicators: true) {
                    MacCompactMarkdownView(markdown: markdown, palette: palette)
                }
                .frame(maxHeight: 220)
            } else {
                headerContent
                collapsedBody
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 10)
        .onChange(of: markdown) { _, _ in
            expanded = false
        }
    }

    private var headerContent: some View {
        HStack(spacing: 6) {
            Text("AGENT SUMMARY")
                .font(.system(size: 10.5, weight: .bold))
                .tracking(0.7)
                .foregroundStyle(palette.textMuted)
            if closingQuestion != nil {
                Text("QUESTION")
                    .font(.system(size: 9, weight: .bold, design: .monospaced))
                    .tracking(0.5)
                    .foregroundStyle(palette.waiting)
                    .padding(.horizontal, 5)
                    .padding(.vertical, 1.5)
                    .background(
                        palette.waiting.opacity(palette.pillTintOpacity),
                        in: RoundedRectangle(cornerRadius: 4, style: .continuous)
                    )
            }
            Spacer(minLength: 6)
            if canExpand {
                HStack(spacing: 3) {
                    Text(expanded ? "Collapse" : "Expand")
                    Image(systemName: expanded ? "chevron.up" : "chevron.down")
                        .font(.system(size: 9.5, weight: .semibold))
                        .accessibilityHidden(true)
                }
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(palette.antigravity)
            }
        }
    }

    @ViewBuilder
    private var collapsedBody: some View {
        VStack(alignment: .leading, spacing: 6) {
            if !isSingleParagraphQuestion {
                Text(cleanLead)
                    .font(.system(size: 12.5))
                    .foregroundStyle(canExpand ? palette.textSecondary : palette.textPrimary)
                    .lineSpacing(2.5)
                    .lineLimit(2)
                    .multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            if let question = closingQuestion {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text("?")
                        .font(.system(size: 11, weight: .bold, design: .monospaced))
                        .foregroundStyle(palette.waiting)
                    Text(question)
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(palette.textPrimary)
                        .lineSpacing(2.5)
                        .lineLimit(2)
                        .multilineTextAlignment(.leading)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.horizontal, 8)
                .padding(.vertical, 6)
                .background(
                    palette.waiting.opacity(0.08),
                    in: RoundedRectangle(cornerRadius: 6, style: .continuous)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 6, style: .continuous)
                        .strokeBorder(palette.waiting.opacity(0.24), lineWidth: 1)
                )
            }
        }
    }
}

// MARK: - Approval posture badge + gate-area notices (fallback, posture, auto-resume)

/// Small pill with the session's approval posture label (`SessionSnapshot.approvalPostureBadge`).
/// The text carries the state; the icon and tint only reinforce it.
struct MacApprovalPostureBadge: View {
    let label: String
    let posture: ApprovalPostureKind?
    let palette: MacPalette

    private var tint: Color {
        switch posture {
        case .ungated: return palette.waiting
        case .editsAuto, .planOnly, .gated: return palette.antigravity
        case .unknown, nil: return palette.textSecondary
        }
    }

    private var icon: String {
        switch posture {
        case .ungated: return "hand.raised.slash.fill"
        case .editsAuto: return "pencil"
        case .planOnly: return "doc.text"
        case .gated: return "hand.raised.fill"
        case .unknown, nil: return "shield"
        }
    }

    var body: some View {
        HStack(spacing: 3) {
            Image(systemName: icon)
                .font(.caption2.weight(.bold))
                .accessibilityHidden(true)
            Text(label)
                .font(.caption.weight(.bold))
                .lineLimit(1)
        }
        .foregroundStyle(tint)
        .padding(.horizontal, 5.5)
        .padding(.vertical, 2)
        .background(tint.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
        .fixedSize(horizontal: true, vertical: false)
        .help("Approval mode: \(label)")
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Approval mode: \(label)")
    }
}

/// Pull/merge request chip: "PR #1234 · Approved". A link that opens the browser when the
/// daemon sent an `https://` URL (LAN only), static text otherwise. The review state is always
/// spelled out, so the tint is never the only signal.
struct MacPullRequestChip: View {
    let pullRequest: PullRequestInfo
    let palette: MacPalette

    private var stateTint: Color {
        switch pullRequest.reviewState?.lowercased() {
        case "approved": return palette.running
        case "changes_requested": return palette.waiting
        default: return palette.textSecondary
        }
    }

    /// The VoiceOver label first, then the visible chip text with and without the review state.
    private var inputLabels: [Text] {
        let chip = pullRequest.chipText
        var labels: [String] = [pullRequest.accessibilityLabel]
        let full = pullRequest.reviewStateLabel.map { "\(chip) · \($0)" } ?? chip
        for candidate in [full, chip] where !labels.contains(candidate) {
            labels.append(candidate)
        }
        return labels.map { Text($0) }
    }

    var body: some View {
        if let url = pullRequest.openableURL {
            Button {
                NSWorkspace.shared.open(url)
            } label: {
                chipContent(isLink: true)
            }
            .buttonStyle(MacInstrumentPressStyle())
            .help("Open \(pullRequest.chipText) in your browser")
            .accessibilityLabel(pullRequest.accessibilityLabel)
            .accessibilityRemoveTraits(.isButton)
            .accessibilityAddTraits(.isLink)
            // Voice Control matches spoken names against the label, so also accept the visible
            // text ("Click PR 1234"), keeping the spoken VoiceOver label above (iOS parity).
            .accessibilityInputLabels(inputLabels)
        } else {
            chipContent(isLink: false)
                .help(pullRequest.accessibilityLabel)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(pullRequest.accessibilityLabel)
        }
    }

    private func chipContent(isLink: Bool) -> some View {
        HStack(spacing: 5) {
            Image(systemName: "arrow.triangle.pull")
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundStyle(palette.textSecondary)
                .accessibilityHidden(true)
            Text(pullRequest.chipText)
                .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                .monospacedDigit()
                .foregroundStyle(palette.textPrimary)
            if let state = pullRequest.reviewStateLabel {
                Text("·")
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(palette.textMuted)
                    .accessibilityHidden(true)
                Text(state)
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundStyle(stateTint)
            }
            if isLink {
                Image(systemName: "arrow.up.forward")
                    .font(.system(size: 9.5, weight: .semibold))
                    .foregroundStyle(palette.textMuted)
                    .accessibilityHidden(true)
            }
        }
        .lineLimit(1)
        .truncationMode(.tail)
        .padding(.horizontal, 8)
        .padding(.vertical, 4)
        .background(palette.surface, in: RoundedRectangle(cornerRadius: 7, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 7, style: .continuous)
                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
        )
        .contentShape(Rectangle())
    }
}

/// Gate-area notices for a session: why the last approval went back to the computer (10 minutes),
/// "Remote approvals are off" for an ungated session, and the usage-limit auto-resume line
/// (30 minutes). Renders nothing, not even the trailing hairline, when no notice applies.
struct MacApprovalNoticesBlock: View {
    let session: SessionSnapshot
    let hostName: String?
    let palette: MacPalette

    private struct Notice: Identifiable {
        let id: String
        let icon: String
        let text: String
        let tint: Color
    }

    /// A notice VoiceOver should hear once, when it first appears. `key` changes only when the
    /// underlying fallback or auto-resume record changes, never on the 15-second tick.
    private struct Announcement: Equatable {
        let key: String
        let text: String
    }

    private func announcements(nowMs: Int64) -> [Announcement] {
        var result: [Announcement] = []
        if let fallback = session.visibleGateFallback(nowMs: nowMs),
           let message = session.gateFallbackMessage(hostName: hostName, nowMs: nowMs) {
            result.append(Announcement(
                key: "fallback:\(fallback.gateId):\(fallback.atMs):\(fallback.reason.rawValue)",
                text: message
            ))
        }
        if let resume = session.visibleQuotaAutoResume(nowMs: nowMs),
           let line = session.quotaAutoResumeLine(nowMs: nowMs) {
            result.append(Announcement(key: "auto-resume:\(resume.atMs):\(resume.state.rawValue)", text: line))
        }
        return result
    }

    private func notices(nowMs: Int64) -> [Notice] {
        var result: [Notice] = []
        if let message = session.gateFallbackMessage(hostName: hostName, nowMs: nowMs),
           let reason = session.visibleGateFallback(nowMs: nowMs)?.reason {
            let icon: String
            let tint: Color
            switch reason {
            case .timeout:
                icon = "clock"
                tint = palette.waiting
            case .answeredOnHost:
                icon = "checkmark.circle"
                tint = palette.textSecondary
            case .shutdown, .unknown:
                icon = "arrow.clockwise"
                tint = palette.waiting
            }
            result.append(Notice(id: "fallback", icon: icon, text: message, tint: tint))
        }
        if let posture = session.approvalPostureNotice {
            result.append(Notice(id: "posture", icon: "hand.raised.slash", text: posture, tint: palette.textSecondary))
        }
        if let resume = session.quotaAutoResumeLine(nowMs: nowMs) {
            let icon: String
            switch session.visibleQuotaAutoResume(nowMs: nowMs)?.state {
            case .fired: icon = "play.circle"
            case .disabled: icon = "pause.circle"
            default: icon = "exclamationmark.circle"
            }
            result.append(Notice(id: "auto-resume", icon: icon, text: resume, tint: palette.textSecondary))
        }
        return result
    }

    var body: some View {
        // Coarse tick: the notices only need to disappear once their 10/30-minute window ends.
        TimelineView(.periodic(from: .now, by: 15)) { ctx in
            let items = notices(nowMs: Int64(ctx.date.timeIntervalSince1970 * 1000))
            if !items.isEmpty {
                VStack(alignment: .leading, spacing: 0) {
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(items) { item in
                            HStack(alignment: .firstTextBaseline, spacing: 7) {
                                Image(systemName: item.icon)
                                    .font(.callout.weight(.semibold))
                                    .foregroundStyle(item.tint)
                                    .accessibilityHidden(true)
                                Text(item.text)
                                    .font(.callout.weight(.medium))
                                    .foregroundStyle(palette.textPrimary)
                                    .fixedSize(horizontal: false, vertical: true)
                                Spacer(minLength: 0)
                            }
                            .accessibilityElement(children: .combine)
                        }
                    }
                    .padding(.horizontal, 18)
                    .padding(.vertical, 10)

                    Rectangle()
                        .fill(palette.hairline)
                        .frame(height: 1)
                }
            }
        }
        // Evaluated whenever the session changes (not on the tick), so a fallback or auto-resume
        // line is announced once when it appears. Lines already showing when the view first
        // appears are not announced.
        .onChange(of: announcements(nowMs: Int64(Date().timeIntervalSince1970 * 1000))) { old, new in
            let previous = Set(old.map(\.key))
            for item in new where !previous.contains(item.key) {
                postMacAccessibilityAnnouncement(item.text)
            }
        }
    }
}

/// Asks VoiceOver to read `text` (a status message that appeared without moving focus).
@MainActor
func postMacAccessibilityAnnouncement(_ text: String) {
    let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !trimmed.isEmpty, let app = NSApp else { return }
    let element: Any
    if let window = app.keyWindow ?? app.mainWindow {
        element = window
    } else {
        element = app
    }
    NSAccessibility.post(
        element: element,
        notification: .announcementRequested,
        userInfo: [
            .announcement: trimmed,
            .priority: NSAccessibilityPriorityLevel.medium.rawValue,
        ]
    )
}

// MARK: - Frameless Instrument Stage (1:1 parity with mobile InstrumentStageView)

struct MacInstrumentStageView: View {
    let session: SessionSnapshot
    let quotas: [AgentQuota]
    var installedAgents: [AgentSetupStatus] = []
    let activeRunCount: Int
    let palette: MacPalette
    var showRunwayPref: Bool = true
    var handoffNudgeEnabled: Bool = true
    var handoffThresholdPct: Int = 25
    var allowLocalGate: Bool = true
    var gateBusyIds: Set<String> = []
    var gateError: String? = nil
    /// Raw host name for approval copy ("Decide on …", "Waiting for …").
    var hostName: String? = nil
    var gateExtendBusyIds: Set<String> = []
    let onOpenDetails: () -> Void
    var onRequestHandoff: ((AgentKind?) -> Void)? = nil
    var onDecideGate: ((PendingGateInfo, GateDecision, String?, [String: String]?, Bool) -> Void)? = nil
    var onExtendGate: ((PendingGateInfo) -> Void)? = nil
    var onSelectRelatedSession: ((String) -> Void)? = nil
    var onRequestBrake: (() -> Void)? = nil

    var body: some View {
        let statusTone = session.isCompletedState ? palette.running : palette.statusColor(session.status)
        let facts = session.instrumentFacts
        let trail = session.instrumentTrail
        let rhythm = session.effectiveRhythm
        let showRunway = showRunwayPref && MacInstrumentRunwayBar.hasVisibleContent(session: session, quotas: quotas)
        let hasVisibleGate = (session.waiting?.gate != nil && onDecideGate != nil)
            || !(session.waiting?.questions.isEmpty ?? true)
        let isGateFocusMode = session.status == .waitingInput || hasVisibleGate

        ScrollView(.vertical, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 0) {
                // 1. Hero Readout Block
                VStack(alignment: .leading, spacing: 0) {
                    HStack(alignment: .center, spacing: 8) {
                        HStack(spacing: 6) {
                            MacInstrumentStatusIcon(
                                status: session.status,
                                isCompleted: session.isCompletedState,
                                color: statusTone,
                                size: 11
                            )
                            Text(session.stagePhaseLabel)
                                .font(.system(size: 11.5, weight: .semibold))
                                .tracking(0.7)
                                .foregroundStyle(statusTone)
                        }
                        .padding(.horizontal, 9)
                        .padding(.vertical, 4)
                        .background(statusTone.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 6, style: .continuous))

                        Spacer(minLength: 8)

                        heroKickerTrailing
                    }

                    heroReadout(statusTone: statusTone, compact: isGateFocusMode)
                        .padding(.top, isGateFocusMode ? 4 : 6)

                    HStack(alignment: .center, spacing: 7) {
                        Text(session.displayTitle)
                            .font(.system(size: 19, weight: .semibold))
                            .tracking(-0.4)
                            .foregroundStyle(palette.textPrimary)
                            .lineLimit(1)

                        if session.pinned {
                            HStack(spacing: 3) {
                                Image(systemName: "pin.fill")
                                    .font(.system(size: 9, weight: .bold))
                                Text("PIN")
                                    .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                            }
                            .foregroundStyle(palette.antigravity)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                        }

                        if session.muted {
                            Image(systemName: "bell.slash.fill")
                                .font(.system(size: 11, weight: .semibold))
                                .foregroundStyle(palette.waiting)
                                .help("Muted")
                        }

                        if session.watched {
                            HStack(spacing: 3) {
                                Image(systemName: "bell.badge.fill")
                                    .font(.system(size: 9, weight: .bold))
                                Text("WATCH")
                                    .font(.system(size: 10, weight: .bold, design: .monospaced))
                            }
                            .foregroundStyle(palette.antigravity)
                            .padding(.horizontal, 5.5)
                            .padding(.vertical, 2)
                            .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                        }

                        if session.brakePending {
                            Text("PAUSING")
                                .font(.system(size: 10, weight: .bold, design: .monospaced))
                                .foregroundStyle(palette.error)
                                .padding(.horizontal, 5.5)
                                .padding(.vertical, 2)
                                .background(palette.error.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                        } else if session.pendingSteeringCount > 0 {
                            Text("\(session.pendingSteeringCount) NOTE")
                                .font(.system(size: 10, weight: .bold, design: .monospaced))
                                .foregroundStyle(palette.waiting)
                                .padding(.horizontal, 5.5)
                                .padding(.vertical, 2)
                                .background(palette.waiting.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                        }

                        if let postureBadge = session.approvalPostureBadge {
                            MacApprovalPostureBadge(
                                label: postureBadge,
                                posture: session.approvalPosture?.posture,
                                palette: palette
                            )
                        }
                    }
                    .padding(.top, isGateFocusMode ? 6 : 8)

                    MacStageSubtitleRow(
                        session: session,
                        palette: palette,
                        glyphSize: 13,
                        fontSize: 12
                    )
                    .padding(.top, 3)

                    if let pullRequest = session.pullRequest {
                        MacPullRequestChip(pullRequest: pullRequest, palette: palette)
                            .padding(.top, 6)
                    }

                    Text(session.stageCaptionLine)
                        .font(.system(size: 13.5, weight: session.status.isAttentionRequired ? .medium : .regular))
                        .foregroundStyle(session.status.isAttentionRequired ? statusTone : palette.textSecondary)
                        .lineSpacing(3.5)
                        .lineLimit(3)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.top, isGateFocusMode ? 4 : 5)
                }
                .padding(.horizontal, 18)
                .padding(.top, isGateFocusMode ? 10 : 14)
                .padding(.bottom, isGateFocusMode ? 10 : 13)

                hairline

                // 1a. Phase 4A + 4B Cross-Agent Collision & Health Advisory Radar Banner
                if !session.advisories.isEmpty {
                    MacInstrumentAdvisoryBanner(
                        advisories: session.advisories,
                        palette: palette,
                        onSelectRelated: onSelectRelatedSession,
                        onRequestHandoff: session.agent == .custom ? nil : onRequestHandoff,
                        onRequestBrake: (session.status == .running && !session.brakePending) ? onRequestBrake : nil
                    )
                    hairline
                }

                // 1b. Phase 3 + 4A + 4B Opt-In Permission Gate Card (Diff, Plan, Risk, Rules, Questions, Deny & Steer)
                if let gate = session.waiting?.gate, let onDecideGate {
                    MacInstrumentGateCard(
                        gate: gate,
                        allowLocalApproval: allowLocalGate,
                        isBusy: gateBusyIds.contains(gate.gateId),
                        errorMessage: gateError,
                        palette: palette,
                        hostName: hostName,
                        isExtending: gateExtendBusyIds.contains(gate.gateId),
                        onExtend: onExtendGate == nil ? nil : { onExtendGate?(gate) },
                        onDecide: { decision, reason, answers, rememberForSession in
                            onDecideGate(gate, decision, reason, answers, rememberForSession)
                        }
                    )
                    hairline
                } else if let passiveQuestions = session.waiting?.questions, !passiveQuestions.isEmpty {
                    MacPassiveQuestionsCard(questions: passiveQuestions, palette: palette)
                    hairline
                } else if let waiting = session.waiting, waiting.hasPassiveApprovalDetail {
                    MacPassiveApprovalCard(waiting: waiting, palette: palette)
                    hairline
                }

                // 1c. Approval notices: fallback banner (no gate open), "Remote approvals are off"
                // for ungated sessions, and the usage-limit auto-resume line.
                MacApprovalNoticesBlock(session: session, hostName: hostName, palette: palette)

                // 2. Plan Steps Checklist (Slot 2 replacement) OR Segmented Stage Progress Bar
                if session.hasChecklistSteps {
                    MacInstrumentStepsBlock(
                        session: session,
                        palette: palette,
                        isGateFocusMode: isGateFocusMode,
                        hasSubagents: !session.activeSubagents.isEmpty
                    )
                } else {
                    MacInstrumentStageBar(
                        stages: session.instrumentStages,
                        statusColor: statusTone,
                        palette: palette
                    )
                    .padding(.horizontal, 18)
                    .padding(.vertical, 11)
                }

                // 2b. Unified Dual-Rail Runway (Session Context + Active Account Quota + Fleet Drawer)
                if showRunway {
                    hairline
                    MacInstrumentRunwayBar(
                        session: session,
                        quotas: quotas,
                        installedAgents: installedAgents,
                        palette: palette,
                        handoffNudgeEnabled: handoffNudgeEnabled,
                        handoffThresholdPct: handoffThresholdPct,
                        onRequestHandoff: onRequestHandoff
                    )
                    .padding(.horizontal, 18)
                    .padding(.vertical, 9)
                }

                hairline

                // 3. 3-Column Hairline Telemetry Grid
                HStack(spacing: 0) {
                    ForEach(Array(facts.enumerated()), id: \.offset) { idx, fact in
                        if idx > 0 {
                            Rectangle()
                                .fill(palette.hairline)
                                .frame(width: 1)
                        }
                        VStack(alignment: .leading, spacing: 3) {
                            Text(fact.label.uppercased())
                                .font(.system(size: 11, weight: .semibold))
                                .tracking(0.6)
                                .foregroundStyle(palette.textMuted)
                                .lineLimit(1)
                            Text(fact.value)
                                .font(.system(size: 14, weight: .semibold, design: .monospaced))
                                .monospacedDigit()
                                .foregroundStyle(palette.textPrimary)
                                .lineLimit(1)
                                .minimumScaleFactor(0.8)
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 9)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .accessibilityElement(children: .combine)
                        // Keep the visible heading in the spoken name ("Lines, 156 lines added, 23 removed"),
                        // like iOS `SpokenFactLabel` and Android `spokenFact`.
                        .accessibilityLabel(fact.accessibilityLabel.map { "\(fact.label), \($0)" } ?? "\(fact.label): \(fact.value)")
                    }
                }
                .fixedSize(horizontal: false, vertical: true)

                hairline

                // 3b. Optional Inline Subagents Roster
                if !session.activeSubagents.isEmpty {
                    MacInstrumentSubagentsBlock(
                        subagents: session.activeSubagents,
                        palette: palette,
                        maxVisible: session.hasChecklistSteps ? 3 : 4,
                        onTapOverflow: onOpenDetails,
                        sessionKey: session.sessionKey,
                        autoCollapseInGateFocus: isGateFocusMode
                    )
                    hairline
                }

                // 3c. Phase 4A Expandable Agent Summary Markdown Card (shown on idle/completed turns)
                if let detailMd = session.lastOutcomeDetail, !detailMd.isEmpty, session.isCompletedState || session.status == .idle {
                    MacInstrumentOutcomeCard(
                        markdown: detailMd,
                        preview: session.outcomeCollapsedLead,
                        closingQuestion: session.outcomeClosingQuestion,
                        hasRichStructure: session.outcomeHasRichStructure,
                        palette: palette
                    )
                    hairline
                }

                // 4. Inline Pulse & Recent Trail (tappable to open Inspect Log)
                Button(action: onOpenDetails) {
                    VStack(alignment: .leading, spacing: 9) {
                        HStack(alignment: .center, spacing: 6) {
                            Text(session.isCompletedState && rhythm.isEmpty ? "TRAIL" : "PULSE & TRAIL")
                                .font(.system(size: 11, weight: .semibold))
                                .tracking(0.8)
                                .foregroundStyle(palette.textMuted)

                            Spacer(minLength: 8)

                            if !rhythm.isEmpty {
                                MacRhythmSparkBar(
                                    rhythm: rhythm,
                                    lastBeatMs: session.lastEventAtMs,
                                    palette: palette,
                                    showAge: !session.isCompletedState
                                )
                            } else if !session.isCompletedState && session.lastEventAtMs > 0 {
                                HStack(spacing: 4) {
                                    Text("Updated")
                                        .font(.system(size: 11, weight: .medium))
                                        .foregroundStyle(palette.textMuted)
                                    MacRelativeAgeText(timestampMs: session.lastEventAtMs)
                                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                        .foregroundStyle(palette.textSecondary)
                                }
                            }

                            Image(systemName: "chevron.right")
                                .font(.system(size: 10.5, weight: .semibold))
                                .foregroundStyle(palette.textMuted)
                                .accessibilityHidden(true)
                        }

                        VStack(alignment: .leading, spacing: 7) {
                            ForEach(Array(trail.enumerated()), id: \.offset) { idx, item in
                                HStack(alignment: .firstTextBaseline, spacing: 10) {
                                    Text(item.tag)
                                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                        .foregroundStyle(item.isAlert ? statusTone : palette.textMuted)
                                        .frame(width: 44, alignment: .leading)

                                    Group {
                                        if let detail = item.detail, !detail.isEmpty {
                                            Text(item.title)
                                                .font(.system(size: 13, weight: idx == 0 ? .medium : .regular))
                                                .foregroundStyle(idx == 0 ? palette.textPrimary : palette.textSecondary)
                                            + Text(" · \(detail)")
                                                .font(.system(size: 12.5, weight: .regular))
                                                .foregroundStyle(palette.textMuted)
                                        } else {
                                            Text(item.title)
                                                .font(.system(size: 13, weight: idx == 0 ? .medium : .regular))
                                                .foregroundStyle(idx == 0 ? palette.textPrimary : palette.textSecondary)
                                        }
                                    }
                                    .lineLimit(2)
                                    .multilineTextAlignment(.leading)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                }
                            }
                        }
                    }
                    .padding(.horizontal, 18)
                    .padding(.vertical, 11)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityHint("Opens full telemetry log, events, and files")
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    @ViewBuilder
    private var heroKickerTrailing: some View {
        if session.dialHeroValue != nil {
            MacLiveClockText(sinceMs: session.totalElapsedAnchorMs)
                .font(.system(size: 12.5, weight: .medium, design: .monospaced))
                .foregroundStyle(palette.textSecondary)
        } else if session.isCompletedState {
            HStack(spacing: 4) {
                Text("Ended")
                    .font(.system(size: 12, weight: .medium))
                    .foregroundStyle(palette.textMuted)
                MacRelativeAgeText(timestampMs: session.lastEventAtMs)
                    .font(.system(size: 12, weight: .medium, design: .monospaced))
                    .foregroundStyle(palette.textSecondary)
            }
        } else {
            Text("\(max(1, activeRunCount)) active")
                .font(.system(size: 12, weight: .medium, design: .monospaced))
                .monospacedDigit()
                .foregroundStyle(palette.textSecondary)
        }
    }

    @ViewBuilder
    private func heroReadout(statusTone: Color, compact: Bool) -> some View {
        let primarySize: CGFloat = compact ? 36 : 46
        let secondarySize: CGFloat = compact ? 36 : 44
        if let heroVal = session.dialHeroValue {
            Text(heroVal)
                .font(.system(size: primarySize, weight: .bold))
                .monospacedDigit()
                .tracking(compact ? -1.1 : -1.5)
                .foregroundStyle(palette.textPrimary)
                .contentTransition(.numericText())
                .lineLimit(1)
                .minimumScaleFactor(0.75)
                .animation(.spring(duration: 0.3, bounce: 0), value: heroVal)
        } else if session.isCompletedState {
            Text("DONE")
                .font(.system(size: secondarySize, weight: .bold))
                .tracking(compact ? -1.1 : -1.3)
                .foregroundStyle(palette.running)
                .lineLimit(1)
        } else if session.status == .running || session.status == .waitingInput {
            MacLiveClockText(sinceMs: session.timerAnchorMs)
                .font(.system(size: primarySize, weight: .bold))
                .tracking(compact ? -1.1 : -1.5)
                .foregroundStyle(palette.textPrimary)
                .lineLimit(1)
                .minimumScaleFactor(0.75)
        } else {
            MacRelativeAgeText(timestampMs: session.timerAnchorMs)
                .font(.system(size: secondarySize, weight: .bold))
                .tracking(compact ? -1.1 : -1.3)
                .foregroundStyle(session.status == .error ? statusTone : palette.textPrimary)
                .lineLimit(1)
        }
    }

    private var hairline: some View {
        Rectangle()
            .fill(palette.hairline)
            .frame(height: 1)
    }
}

// MARK: - Pinned Bottom Action Strip & Precision Session Switcher

struct MacInstrumentActionStrip: View {
    let session: SessionSnapshot
    let palette: MacPalette
    let onFocusApp: () -> Void
    let onPin: () -> Void
    let onMute: () -> Void
    var onWatchToggle: (() -> Void)? = nil
    var onTogglePostIt: (() -> Void)? = nil
    var postItOpen: Bool = false
    let onDismiss: () -> Void
    var onRequestHandoff: (() -> Void)? = nil
    let onOpenDetails: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            Rectangle()
                .fill(palette.hairline)
                .frame(height: 1)

            HStack(spacing: 6) {
                actionIconButton(
                    icon: session.pinned ? "pin.fill" : "pin",
                    active: session.pinned,
                    tint: palette.antigravity,
                    help: session.pinned ? "Unpin session" : "Pin session",
                    action: onPin
                )

                actionIconButton(
                    icon: session.muted ? "bell.slash.fill" : "bell.slash",
                    active: session.muted,
                    tint: palette.waiting,
                    help: session.muted ? "Unmute alerts" : "Mute alerts",
                    action: onMute
                )

                if let onWatchToggle, session.status.isActive {
                    actionIconButton(
                        icon: session.watched ? "bell.badge.fill" : "bell",
                        active: session.watched,
                        tint: palette.antigravity,
                        help: session.watched ? "Watching this turn — tap to disarm" : "Watch this turn (1-shot alert on finish)",
                        action: onWatchToggle
                    )
                }

                if let onTogglePostIt, session.status.isActive {
                    actionIconButton(
                        icon: "note.text.badge.plus",
                        active: postItOpen || session.pendingSteeringCount > 0 || session.brakePending,
                        tint: palette.antigravity,
                        help: "Agent Post-It / Pause Turn",
                        action: onTogglePostIt
                    )
                }

                if !session.isCustomRun {
                    actionIconButton(
                        icon: "arrow.up.forward.app",
                        active: false,
                        tint: palette.textSecondary,
                        help: "Focus \(session.agent.displayName)",
                        action: onFocusApp
                    )
                }

                if let onRequestHandoff {
                    actionIconButton(
                        icon: "arrow.left.arrow.right",
                        active: false,
                        tint: palette.antigravity,
                        help: "Baton Pass Handoff",
                        action: onRequestHandoff
                    )
                }

                if session.canDismiss {
                    actionIconButton(
                        icon: "xmark",
                        active: false,
                        tint: palette.error,
                        tintOverride: palette.error,
                        help: "Clear finished session",
                        action: onDismiss
                    )
                }

                Spacer(minLength: 6)

                Button(action: onOpenDetails) {
                    HStack(spacing: 5) {
                        Text("Inspect log")
                            .font(.system(size: 12.5, weight: .semibold))
                            .foregroundStyle(palette.textPrimary)
                        Image(systemName: "chevron.right")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(palette.textSecondary)
                    }
                    .padding(.horizontal, 12)
                    .frame(height: 32)
                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                    )
                    .contentShape(Rectangle())
                }
                .buttonStyle(MacInstrumentPressStyle())
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 8)
            .background(palette.canvas)
        }
    }

    private func actionIconButton(
        icon: String,
        active: Bool,
        tint: Color,
        tintOverride: Color? = nil,
        help: String,
        action: @escaping () -> Void
    ) -> some View {
        let fg = tintOverride ?? (active ? tint : palette.textSecondary)
        let bg: Color = {
            if active { return tint.opacity(0.15) }
            if let override = tintOverride { return override.opacity(0.13) }
            return palette.surface
        }()
        let border: Color = {
            if active { return tint.opacity(0.42) }
            if let override = tintOverride { return override.opacity(0.32) }
            return palette.hairline
        }()

        return Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: 12.5, weight: .semibold))
                .foregroundStyle(fg)
                .frame(width: 32, height: 32)
                .background(bg, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .strokeBorder(border, lineWidth: 1)
                )
                .contentShape(Rectangle())
        }
        .buttonStyle(MacInstrumentPressStyle())
        .help(help)
        .accessibilityLabel(help)
    }
}

struct MacInstrumentSessionSwitcher: View {
    let sessions: [SessionSnapshot]
    let selectedKey: String?
    let palette: MacPalette
    let onSelect: (String) -> Void

    var body: some View {
        VStack(spacing: 0) {
            Rectangle()
                .fill(palette.hairline)
                .frame(height: 1)

            ScrollViewReader { proxy in
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(sessions, id: \.sessionKey) { session in
                            let isSelected = session.sessionKey == selectedKey
                            let label = session.smartDockLabel(in: sessions)
                            let statusTone = session.isCompletedState
                                ? palette.running
                                : palette.statusColor(session.status)

                            Button {
                                onSelect(session.sessionKey)
                            } label: {
                                VStack(alignment: .leading, spacing: 3) {
                                    HStack(spacing: 5) {
                                        MacInstrumentStatusIcon(
                                            status: session.status,
                                            isCompleted: session.isCompletedState,
                                            color: statusTone,
                                            size: 9
                                        )
                                        MacAgentInlineGlyph(
                                            session: session,
                                            tint: palette.sessionAccent(session),
                                            size: 12
                                        )
                                        Spacer(minLength: 4)
                                        Text(session.instrumentCompactStat)
                                            .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                            .monospacedDigit()
                                            .foregroundStyle(
                                                session.status.isAttentionRequired ? statusTone : palette.textMuted
                                            )
                                    }

                                    Text(label)
                                        .font(.system(size: 12, weight: isSelected ? .semibold : .medium))
                                        .foregroundStyle(isSelected ? palette.textPrimary : palette.textSecondary)
                                        .lineLimit(1)
                                }
                                .padding(.horizontal, 9)
                                .padding(.vertical, 7)
                                .frame(minWidth: 106, maxWidth: 144, alignment: .leading)
                                .background(
                                    isSelected ? palette.surface : Color.clear,
                                    in: RoundedRectangle(cornerRadius: 9, style: .continuous)
                                )
                                .overlay(
                                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                                        .strokeBorder(
                                            isSelected ? palette.hairlineStrong : Color.clear,
                                            lineWidth: 1
                                        )
                                )
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(MacInstrumentPressStyle())
                            .id(session.sessionKey)
                            .help("\(label) · \(session.stagePhaseLabel)")
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 7)
                }
                .onChange(of: selectedKey) { _, nextKey in
                    guard let nextKey else { return }
                    withAnimation(.spring(duration: 0.28, bounce: 0)) {
                        proxy.scrollTo(nextKey, anchor: .center)
                    }
                }
            }
            .background(palette.inset)
        }
    }
}

// MARK: - Crisp Native CoreImage QR Code

struct NativeQRCodeView: View {
    let payload: String
    var size: CGFloat = 196

    var body: some View {
        if let image = generateQR(from: payload) {
            Image(nsImage: image)
                .interpolation(.none)
                .resizable()
                .scaledToFit()
                .frame(width: size, height: size)
                .padding(12)
                .background(Color.white, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 14, style: .continuous)
                        .strokeBorder(Color.black.opacity(0.08), lineWidth: 1)
                )
        } else {
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .fill(Color.white.opacity(0.08))
                .frame(width: size + 24, height: size + 24)
                .overlay(Text("QR unavailable").font(.caption))
        }
    }

    private func generateQR(from string: String) -> NSImage? {
        let context = CIContext()
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(string.utf8)
        filter.correctionLevel = "M"
        guard let outputImage = filter.outputImage else { return nil }
        let scaled = outputImage.transformed(by: CGAffineTransform(scaleX: 10, y: 10))
        guard let cgImage = context.createCGImage(scaled, from: scaled.extent) else { return nil }
        return NSImage(cgImage: cgImage, size: NSSize(width: scaled.extent.width, height: scaled.extent.height))
    }
}
