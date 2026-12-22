import HerdallShared
import SwiftUI

struct RhythmSparkBar: View {
    let rhythm: [PulseOutcome]
    let lastBeatMs: Int64
    let palette: HerdallPalette
    var maxSlots: Int = 14
    var showAge: Bool = true

    var body: some View {
        let recent = Array(rhythm.suffix(maxSlots))
        let padCount = max(0, maxSlots - recent.count)

        HStack(spacing: 8) {
            HStack(alignment: .bottom, spacing: 3) {
                ForEach(0..<padCount, id: \.self) { _ in
                    RoundedRectangle(cornerRadius: 2, style: .continuous)
                        .fill(palette.track)
                        .frame(width: 4, height: 6)
                }
                ForEach(Array(recent.enumerated()), id: \.offset) { idx, outcome in
                    let isNewest = idx == recent.count - 1
                    let barH: CGFloat = isNewest ? 18 : (outcome == .warn || outcome == .error ? 14 : 11)
                    RoundedRectangle(cornerRadius: 2, style: .continuous)
                        .fill(barColor(outcome))
                        .frame(width: 4, height: barH)
                }
            }
            .frame(height: 18, alignment: .bottom)

            if showAge && lastBeatMs > 0 {
                RelativeAgeText(timestampMs: lastBeatMs)
                    .herdallText(.label, weight: .medium, design: .monospaced)
                    .foregroundStyle(palette.textMuted)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Heartbeat history, \(recent.count) recent pulses")
    }

    private func barColor(_ outcome: PulseOutcome) -> Color {
        switch outcome {
        case .ok: return palette.running
        case .warn: return palette.waiting
        case .error: return palette.error
        }
    }
}

struct RunMetricsRow: View {
    let metrics: [String: String]
    let palette: HerdallPalette

    var body: some View {
        let sorted = metrics.keys.sorted().prefix(3)
        HStack(spacing: 6) {
            ForEach(Array(sorted), id: \.self) { key in
                if let val = metrics[key] {
                    HStack(spacing: 5) {
                        Text(key)
                            .herdallText(.label, weight: .medium)
                            .foregroundStyle(palette.textMuted)
                        Text(val)
                            .herdallText(.counter, weight: .semibold, design: .monospaced)
                            .monospacedDigit()
                            .foregroundStyle(palette.textPrimary)
                    }
                    .padding(.horizontal, 9)
                    .padding(.vertical, 5)
                    .background(palette.surfaceElevated, in: RoundedRectangle(cornerRadius: 7, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 7, style: .continuous)
                            .strokeBorder(palette.hairline, lineWidth: 1)
                    )
                }
            }
        }
        // Dense instrument row: scales with text size, capped so the metric chips stay on one row.
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
    }
}

/// Compact top hairline strip displaying remaining account quotas (hidden completely when empty).
struct InstrumentQuotaStrip: View {
    let quotas: [AgentQuota]
    let palette: HerdallPalette

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            let nowMs = Int64(ctx.date.timeIntervalSince1970 * 1000)
            let visible = quotas.compactMap { q -> (AgentQuota, [QuotaWindow])? in
                let active = q.visibleWindows(nowMs: nowMs)
                return active.isEmpty ? nil : (q, active)
            }
            if !visible.isEmpty {
                VStack(spacing: 0) {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 16) {
                            ForEach(Array(visible.enumerated()), id: \.offset) { idx, pair in
                                let quota = pair.0
                                let windows = pair.1
                                if idx > 0 {
                                    Rectangle()
                                        .fill(palette.hairlineStrong)
                                        .frame(width: 1, height: 13)
                                }
                                HStack(spacing: 6) {
                                    if let glyph = AgentBrandGlyph.resolve(agentRaw: quota.agentRawName) {
                                        AgentBrandIconView(glyph: glyph, tint: palette.agentColor(quota.agent), size: 12.5)
                                            .accessibilityHidden(true)
                                    } else {
                                        Text(quota.agent.shortTag)
                                            .herdallText(.caption, weight: .bold, design: .monospaced)
                                            .foregroundStyle(palette.agentColor(quota.agent))
                                    }

                                    ForEach(Array(windows.enumerated()), id: \.offset) { wIdx, win in
                                        let remPct = Int(win.remainingPct)
                                        if wIdx > 0 {
                                            Text("·")
                                                .herdallText(.label, weight: .medium)
                                                .foregroundStyle(palette.textMuted)
                                        }
                                        HStack(spacing: 3.5) {
                                            Text(win.displayLabel)
                                                .herdallText(.caption, weight: .medium, design: .monospaced)
                                                .foregroundStyle(palette.textMuted)
                                            Text("\(remPct)%")
                                                .herdallText(.label, weight: .semibold, design: .monospaced)
                                                .monospacedDigit()
                                                .foregroundStyle(palette.quotaTone(remainingPct: remPct))
                                            if let cd = win.formattedResetCountdown(nowMs: nowMs) {
                                                Text("(\(cd))")
                                                    .herdallText(.caption, design: .monospaced)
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
                        .padding(.horizontal, 18)
                        .frame(minHeight: 34)
                    }
                    .background(palette.inset)

                    Rectangle()
                        .fill(palette.hairline)
                        .frame(height: 1)
                }
            }
        }
        // Dense instrument row: scales with text size, capped so the quota strip stays a strip.
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
    }
}

/// Unified Dual-Rail Runway inside InstrumentStageView: Context (L->R used) + Quota (R->L left) + Fleet drawer.
struct InstrumentRunwayBar: View {
    let session: SessionSnapshot
    let quotas: [AgentQuota]
    let palette: HerdallPalette
    var showHandoffNudge: Bool = true
    var onRequestHandoff: ((AgentKind?) -> Void)? = nil

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var showFleetDrawer = false

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { ctx in
            let nowMs = Int64(ctx.date.timeIntervalSince1970 * 1000)
            let visibleQuotas = quotas.compactMap { q -> (AgentQuota, [QuotaWindow])? in
                let active = q.visibleWindows(nowMs: nowMs)
                return active.isEmpty ? nil : (q, active)
            }
            let matchedQuota = session.quotaObserved
                ? visibleQuotas.first(where: { $0.0.agent == session.agent })?.0
                : nil
            let bindingWin = matchedQuota?.bindingWindow(nowMs: nowMs)
            let showContext = session.usage?.hasDisplayableData == true
            let showLimitHit = bindingWin == nil && session.isQuotaLimitError
            let handoffSignal = showHandoffNudge ? session.proactiveHandoffSignal(quotas: quotas, nowMs: nowMs, thresholdPct: 25) : nil

            if showContext || bindingWin != nil || showLimitHit || (onRequestHandoff != nil && handoffSignal != nil) {
                VStack(alignment: .leading, spacing: 12) {
                    if let usage = session.usage, showContext {
                        contextRail(usage: usage)
                    }

                    if let quota = matchedQuota, let win = bindingWin {
                        quotaRail(quota: quota, window: win, nowMs: nowMs, allQuotas: visibleQuotas)
                    } else if showLimitHit {
                        limitHitRail(allQuotas: visibleQuotas)
                    }

                    if showHandoffNudge,
                       let onRequestHandoff,
                       let signal = handoffSignal
                    {
                        let nudgeTone = signal.isCritical ? palette.error : palette.waiting
                        Button {
                            HerdallHaptics.tick()
                            onRequestHandoff(nil)
                        } label: {
                            HStack(spacing: 8) {
                                Image(systemName: "arrow.left.arrow.right")
                                    .herdallText(.label, weight: .bold)
                                    .foregroundStyle(nudgeTone)
                                Text(signal.nudgeLabel)
                                    .herdallText(.bodySmall, weight: .semibold)
                                    .foregroundStyle(palette.textPrimary)
                                    .multilineTextAlignment(.leading)
                                Spacer(minLength: 4)
                                Image(systemName: "chevron.right")
                                    .herdallText(.caption, weight: .semibold)
                                    .foregroundStyle(palette.textSecondary)
                            }
                            .padding(.horizontal, 12)
                            .frame(minHeight: 44)
                            .background(
                                nudgeTone.opacity(0.11),
                                in: RoundedRectangle(cornerRadius: 10, style: .continuous)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: 10, style: .continuous)
                                    .strokeBorder(nudgeTone.opacity(0.32), lineWidth: 1)
                            )
                        }
                        .buttonStyle(InstrumentPressStyle())
                    }

                    if showFleetDrawer && !visibleQuotas.isEmpty {
                        fleetDrawer(allQuotas: visibleQuotas, nowMs: nowMs)
                            .transition(reduceMotion ? .opacity : .opacity.combined(with: .move(edge: .top)))
                    }
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 14, style: .continuous)
                        .strokeBorder(palette.hairline, lineWidth: 1)
                )
                .padding(.horizontal, 16)
            }
        }
        .onChange(of: session.sessionKey) { _, _ in
            showFleetDrawer = false
        }
        // Dense instrument rails: scale with text size, capped so the meters keep one line each.
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
    }

    private func contextRail(usage: SessionUsage) -> some View {
        let rawPct = Int(usage.contextUsedPctOrMinusOne)
        let pct: Int? = rawPct >= 0 ? rawPct : nil
        let tone = pct.map { palette.contextTone(usedPct: $0) } ?? palette.textSecondary

        let label = Text("CONTEXT")
            .herdallText(.caption, weight: .semibold)
            .tracking(0.7)
            .foregroundStyle(palette.textMuted)

        return VStack(alignment: .leading, spacing: 5) {
            // Label and readings share a row while they fit; at large text sizes the readings move
            // under the label, then onto one line each, instead of truncating the numbers.
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    label
                    Spacer(minLength: 8)
                    contextReadings(usage: usage, pct: pct, tone: tone, stacked: false)
                }
                VStack(alignment: .leading, spacing: 3) {
                    label
                    contextReadings(usage: usage, pct: pct, tone: tone, stacked: false)
                }
                VStack(alignment: .leading, spacing: 3) {
                    label
                    contextReadings(usage: usage, pct: pct, tone: tone, stacked: true)
                }
            }

            if let pct {
                GeometryReader { geo in
                    let frac = CGFloat(usage.contextFraction)
                    ZStack(alignment: .leading) {
                        Capsule()
                            .fill(palette.track)
                        Capsule()
                            .fill(tone)
                            .frame(width: max(pct > 0 ? 4 : 0, geo.size.width * frac))
                            .animation(reduceMotion ? nil : .easeOut(duration: 0.25), value: pct)
                    }
                }
                .frame(height: 4)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel(usage.accessibilityDescription)
    }

    /// The context readings: one row with dot separators, or one reading per line when `stacked`.
    private func contextReadings(usage: SessionUsage, pct: Int?, tone: Color, stacked: Bool) -> some View {
        let layout = stacked
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2))
            : AnyLayout(HStackLayout(spacing: 5))
        return layout {
            if let pct {
                Text("\(pct)% used")
                    .herdallText(.badge, weight: .bold, design: .monospaced)
                    .monospacedDigit()
                    .foregroundStyle(tone)
            }
            if let tokens = usage.formattedTokensSummary {
                if pct != nil && !stacked {
                    Text("·").foregroundStyle(palette.textMuted)
                }
                Text(tokens)
                    .herdallText(.label, weight: .medium, design: .monospaced)
                    .monospacedDigit()
                    .foregroundStyle(palette.textSecondary)
            }
            if let cost = usage.formattedCost {
                if (pct != nil || usage.formattedTokensSummary != nil) && !stacked {
                    Text("·").foregroundStyle(palette.textMuted)
                }
                Text(cost)
                    .herdallText(.label, weight: .medium, design: .monospaced)
                    .monospacedDigit()
                    .foregroundStyle(palette.textMuted)
            }
        }
        .lineLimit(1)
    }

    /// The quota readings: one row with a dot separator, or one reading per line when `stacked`.
    private func quotaReadings(pctLabel: String, tone: Color, trailingMeta: String?, stacked: Bool) -> some View {
        let layout = stacked
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2))
            : AnyLayout(HStackLayout(spacing: 5))
        return layout {
            Text(pctLabel)
                .herdallText(.badge, weight: .bold, design: .monospaced)
                .monospacedDigit()
                .foregroundStyle(tone)

            if let trailingMeta {
                if !stacked {
                    Text("·").foregroundStyle(palette.textMuted)
                }
                Text(trailingMeta)
                    .herdallText(.label, weight: .medium, design: .monospaced)
                    .monospacedDigit()
                    .foregroundStyle(palette.textMuted)
            }
        }
        .lineLimit(1)
    }

    private func quotaRail(
        quota: AgentQuota,
        window: QuotaWindow,
        nowMs: Int64,
        allQuotas: [(AgentQuota, [QuotaWindow])]
    ) -> some View {
        let pct = max(0, min(100, Int(window.remainingPct)))
        let stale = quota.isStale(nowMs: nowMs)
        let tone = stale ? palette.textSecondary : palette.quotaTone(remainingPct: pct)
        let glyphPrefix: String = {
            if stale { return "" }
            if pct <= 10 { return "▲ " }
            if pct <= 25 { return "! " }
            return ""
        }()
        let trailingMeta: String? = {
            if let age = quota.staleAgeLabel(nowMs: nowMs) { return age }
            if let cd = window.formattedResetCountdown(nowMs: nowMs) { return "↻ \(cd)" }
            return nil
        }()
        let canExpand = !allQuotas.isEmpty
        let pctLabel = "\(glyphPrefix)\(pct)% left"

        return Button {
            guard canExpand else { return }
            HerdallHaptics.tick()
            withAnimation(reduceMotion ? nil : .spring(duration: 0.25, bounce: 0)) {
                showFleetDrawer.toggle()
            }
        } label: {
            VStack(alignment: .leading, spacing: 5) {
                // Same rule as the context rail: readings move under the label before they truncate.
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .center, spacing: 5) {
                        quotaRailLabel(quota: quota, window: window, canExpand: canExpand)
                        Spacer(minLength: 8)
                        quotaReadings(pctLabel: pctLabel, tone: tone, trailingMeta: trailingMeta, stacked: false)
                    }
                    VStack(alignment: .leading, spacing: 3) {
                        quotaRailLabel(quota: quota, window: window, canExpand: canExpand)
                        quotaReadings(pctLabel: pctLabel, tone: tone, trailingMeta: trailingMeta, stacked: false)
                    }
                    VStack(alignment: .leading, spacing: 3) {
                        quotaRailLabel(quota: quota, window: window, canExpand: canExpand)
                        quotaReadings(pctLabel: pctLabel, tone: tone, trailingMeta: trailingMeta, stacked: true)
                    }
                }

                // Fuel rail fills Left-to-Right to match Context and standard battery/quota gauges.
                GeometryReader { geo in
                    let frac = CGFloat(pct) / 100.0
                    ZStack(alignment: .leading) {
                        Capsule()
                            .fill(palette.track)
                        Capsule()
                            .fill(stale ? palette.textMuted.opacity(0.45) : tone)
                            .frame(width: max(pct > 0 ? 4 : 0, geo.size.width * frac))
                            .animation(reduceMotion ? nil : .easeOut(duration: 0.25), value: pct)
                    }
                }
                .frame(height: 4)
            }
            .padding(.vertical, 4)
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(quota.accessibilityDescription(nowMs: nowMs)). \(showFleetDrawer ? "Hide" : "Show") fleet quotas")
    }

    private func quotaRailLabel(quota: AgentQuota, window: QuotaWindow, canExpand: Bool) -> some View {
        HStack(alignment: .center, spacing: 5) {
            if let glyph = AgentBrandGlyph.resolve(agentRaw: quota.agentRawName) {
                AgentBrandIconView(glyph: glyph, tint: palette.agentColor(quota.agent), size: 11.5)
                    .accessibilityHidden(true)
            }
            Text("\(quota.agent.displayName.uppercased()) \(window.displayLabel.uppercased())")
                .herdallText(.caption, weight: .semibold)
                .tracking(0.6)
                .foregroundStyle(palette.textMuted)
                .lineLimit(1)

            if canExpand {
                Image(systemName: "chevron.down")
                    .herdallText(.caption, weight: .bold)
                    .foregroundStyle(palette.textMuted)
                    .rotationEffect(.degrees(showFleetDrawer ? 180 : 0))
                    .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: showFleetDrawer)
            }
        }
    }

    private func limitHitRail(allQuotas: [(AgentQuota, [QuotaWindow])]) -> some View {
        let canExpand = !allQuotas.isEmpty

        return Button {
            guard canExpand else { return }
            HerdallHaptics.tick()
            withAnimation(reduceMotion ? nil : .spring(duration: 0.25, bounce: 0)) {
                showFleetDrawer.toggle()
            }
        } label: {
            VStack(alignment: .leading, spacing: 5) {
                HStack(alignment: .center, spacing: 5) {
                    if let glyph = AgentBrandGlyph.resolve(
                        agentRaw: session.agent.name.lowercased(),
                        surfaceRaw: session.surface.name.lowercased(),
                        harnessName: session.stageSubtitleAgent
                    ) {
                        AgentBrandIconView(glyph: glyph, tint: palette.agentColor(session.agent), size: 11.5)
                            .accessibilityHidden(true)
                    }
                    Text(session.stageSubtitleAgent.uppercased())
                        .herdallText(.caption, weight: .semibold)
                        .tracking(0.6)
                        .foregroundStyle(palette.textMuted)
                        .lineLimit(1)

                    if canExpand {
                        Image(systemName: "chevron.down")
                            .herdallText(.caption, weight: .bold)
                            .foregroundStyle(palette.textMuted)
                            .rotationEffect(.degrees(showFleetDrawer ? 180 : 0))
                            .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: showFleetDrawer)
                    }

                    Spacer(minLength: 8)

                    Text("▲ \(L10n.quotaLimitReached)")
                        .herdallText(.badge, weight: .bold, design: .monospaced)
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
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(session.agent.displayName) \(L10n.quotaLimitReached)")
    }

    private func fleetDrawer(allQuotas: [(AgentQuota, [QuotaWindow])], nowMs: Int64) -> some View {
        let sorted = allQuotas.sorted { a, b in
            if (a.0.agent == session.agent) != (b.0.agent == session.agent) {
                return a.0.agent == session.agent
            }
            return a.0.agent.displayName < b.0.agent.displayName
        }

        return VStack(alignment: .leading, spacing: 7) {
            HStack {
                Text("FLEET RUNWAY")
                    .herdallText(.caption, weight: .semibold)
                    .tracking(0.7)
                    .foregroundStyle(palette.textMuted)
                Spacer()
                Text("\(sorted.count) observed")
                    .herdallText(.caption, weight: .medium, design: .monospaced)
                    .monospacedDigit()
                    .foregroundStyle(palette.textMuted)
            }

            ForEach(Array(sorted.enumerated()), id: \.offset) { _, pair in
                let q = pair.0
                let windows = pair.1
                let stale = q.isStale(nowMs: nowMs)
                let isActive = q.agent == session.agent
                // Agent and readings share a row while they fit; with three windows (5h, 7d, spend)
                // or large text the readings move under the agent, then onto one line each.
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 6) {
                        fleetAgentLabel(q, isActive: isActive)
                        Spacer(minLength: 6)
                        fleetReadings(windows, stale: stale, age: q.staleAgeLabel(nowMs: nowMs), nowMs: nowMs, stacked: false)
                    }
                    VStack(alignment: .leading, spacing: 3) {
                        fleetAgentLabel(q, isActive: isActive)
                        fleetReadings(windows, stale: stale, age: q.staleAgeLabel(nowMs: nowMs), nowMs: nowMs, stacked: false)
                    }
                    VStack(alignment: .leading, spacing: 3) {
                        fleetAgentLabel(q, isActive: isActive)
                        fleetReadings(windows, stale: stale, age: q.staleAgeLabel(nowMs: nowMs), nowMs: nowMs, stacked: true)
                    }
                }
                .accessibilityElement(children: .combine)
                .accessibilityLabel(q.accessibilityDescription(nowMs: nowMs))
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .background(palette.inset, in: RoundedRectangle(cornerRadius: 9, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 9, style: .continuous)
                .strokeBorder(palette.hairline, lineWidth: 1)
        )
    }

    private func fleetAgentLabel(_ q: AgentQuota, isActive: Bool) -> some View {
        HStack(spacing: 6) {
            if let glyph = AgentBrandGlyph.resolve(agentRaw: q.agentRawName) {
                AgentBrandIconView(glyph: glyph, tint: palette.agentColor(q.agent), size: 12)
                    .accessibilityHidden(true)
            }
            Text(q.agent.displayName)
                .herdallText(.bodySmall, weight: isActive ? .semibold : .medium)
                .foregroundStyle(palette.textPrimary)
                .lineLimit(1)

            if isActive {
                Text("ACTIVE")
                    .herdallText(.caption, weight: .bold, design: .monospaced)
                    .foregroundStyle(palette.antigravity)
                    .padding(.horizontal, 5)
                    .padding(.vertical, 1.5)
                    .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
            }
        }
    }

    private func fleetReadings(_ windows: [QuotaWindow], stale: Bool, age: String?, nowMs: Int64, stacked: Bool) -> some View {
        QuotaWindowReadings(
            windows: windows,
            stale: stale,
            nowMs: nowMs,
            palette: palette,
            staleAgeLabel: age,
            labelSize: 10.5,
            pctSize: 11,
            pctWeight: .semibold,
            stacked: stacked
        )
    }
}

struct InstrumentAdvisoryBanner: View {
    let advisories: [SessionAdvisory]
    let palette: HerdallPalette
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

    var body: some View {
        let ordered = sortedAdvisories
        let visible = (ordered.count > 1 && !showAll) ? Array(ordered.prefix(1)) : ordered
        let hiddenCount = max(0, ordered.count - visible.count)

        VStack(alignment: .leading, spacing: 8) {
            ForEach(visible, id: \.id) { adv in
                let isCritical = adv.severity == .critical
                let tint = isCritical ? palette.error : palette.waiting
                let badge: String = {
                    switch adv.kind {
                    case .fileCollision: return "FILE COLLISION"
                    case .repoConcurrentEdit: return "CONCURRENT EDIT"
                    case .fixLoop: return "FIX LOOP"
                    case .toolStall: return "STALLED TOOL"
                    case .contextRot: return "CONTEXT ROT"
                    default: return "ADVISORY"
                    }
                }()

                VStack(alignment: .leading, spacing: 5) {
                    HStack(spacing: 6) {
                        Image(systemName: isCritical ? "exclamationmark.triangle.fill" : "exclamationmark.circle.fill")
                            .herdallText(.label, weight: .bold)
                            .foregroundStyle(tint)
                        Text(badge)
                            .herdallText(.caption, weight: .bold)
                            .tracking(0.6)
                            .foregroundStyle(tint)
                        Spacer(minLength: 6)
                        if let sibling = adv.relatedSessions.first, let onSelectRelated {
                            Button(L10n.advisoryInspectOther) {
                                HerdallHaptics.tick()
                                onSelectRelated(sibling)
                            }
                            .herdallText(.label, weight: .semibold)
                            .foregroundStyle(tint)
                        } else if adv.kind == .contextRot, let onRequestHandoff {
                            Button(L10n.steerModeHandoff) {
                                HerdallHaptics.tick()
                                onRequestHandoff(nil)
                            }
                            .herdallText(.label, weight: .semibold)
                            .foregroundStyle(tint)
                        }
                        if (adv.kind == .fixLoop || adv.kind == .toolStall || adv.kind == .fileCollision),
                           let onRequestBrake
                        {
                            Button(L10n.advisoryPauseTurn) {
                                HerdallHaptics.warning()
                                onRequestBrake()
                            }
                            .herdallText(.label, weight: .semibold)
                            .foregroundStyle(palette.error)
                        }
                    }
                    Text(adv.title)
                        .herdallText(.bodySmall, weight: .semibold)
                        .foregroundStyle(palette.textPrimary)
                    if let det = adv.detail, !det.isEmpty {
                        Text(det)
                            .herdallText(.bodySmall)
                            .foregroundStyle(palette.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .padding(14)
                .background(tint.opacity(palette.isDark ? 0.11 : 0.08), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 14, style: .continuous)
                        .strokeBorder(tint.opacity(0.34), lineWidth: 1)
                )
            }

            if ordered.count > 1 {
                let hasCriticalHidden = ordered.dropFirst().contains { $0.severity == .critical }
                let toggleTint = hasCriticalHidden ? palette.error : palette.waiting
                Button {
                    HerdallHaptics.tick()
                    withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
                        showAll.toggle()
                    }
                } label: {
                    HStack(spacing: 6) {
                        Text(showAll ? "Hide extra advisories" : "+\(hiddenCount) more \(hiddenCount == 1 ? "advisory" : "advisories")")
                            .herdallText(.bodySmall, weight: .semibold)
                            .foregroundStyle(toggleTint)
                        Spacer(minLength: 4)
                        Image(systemName: showAll ? "chevron.up" : "chevron.down")
                            .herdallText(.caption, weight: .semibold)
                            .foregroundStyle(toggleTint)
                            .accessibilityHidden(true)
                    }
                    .padding(.horizontal, 12)
                    .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                    .background(toggleTint.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .strokeBorder(toggleTint.opacity(0.30), lineWidth: 1)
                    )
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 16)
    }
}

/// One agent's quota windows as "5h 76% (2h 14m) · 7d 58% · Monthly spend 64% (12d)" readings, in
/// the shared runway order (5h, 7d, other, spend). `stacked` puts one window per line.
struct QuotaWindowReadings: View {
    let windows: [QuotaWindow]
    let stale: Bool
    let nowMs: Int64
    let palette: HerdallPalette
    var staleAgeLabel: String? = nil
    var labelSize: CGFloat = 10.5
    var pctSize: CGFloat = 11
    var pctWeight: Font.Weight = .semibold
    var stacked: Bool = false

    var body: some View {
        if stacked {
            VStack(alignment: .leading, spacing: 2) {
                ForEach(Array(windows.enumerated()), id: \.offset) { _, w in
                    reading(w)
                }
                if let staleAgeLabel {
                    Text(staleAgeLabel)
                        .herdallFont(labelSize, weight: .medium, design: .monospaced)
                        .monospacedDigit()
                        .foregroundStyle(palette.textMuted)
                }
            }
        } else {
            HStack(spacing: 5) {
                ForEach(Array(windows.enumerated()), id: \.offset) { wIdx, w in
                    if wIdx > 0 {
                        Text("·").foregroundStyle(palette.textMuted)
                    }
                    reading(w)
                }
                if let staleAgeLabel {
                    Text("· \(staleAgeLabel)")
                        .herdallFont(labelSize, weight: .medium, design: .monospaced)
                        .monospacedDigit()
                        .foregroundStyle(palette.textMuted)
                }
            }
            .lineLimit(1)
        }
    }

    private func reading(_ w: QuotaWindow) -> some View {
        let rem = Int(w.remainingPct)
        return HStack(spacing: 3) {
            Text(w.displayLabel)
                .herdallFont(labelSize, weight: .medium, design: .monospaced)
                .foregroundStyle(palette.textMuted)
            Text("\(rem)%")
                .herdallFont(pctSize, weight: pctWeight, design: .monospaced)
                .monospacedDigit()
                .foregroundStyle(stale ? palette.textSecondary : palette.quotaTone(remainingPct: rem))
            if !stale, let cd = w.formattedResetCountdown(nowMs: nowMs) {
                Text("(\(cd))")
                    .herdallFont(labelSize, design: .monospaced)
                    .monospacedDigit()
                    .foregroundStyle(palette.textMuted)
            }
        }
    }
}

