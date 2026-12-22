import HerdallShared
import SwiftUI

/// Phase 2 list-first Decision Inbox home tab (F02, F04, C1, C6).
/// Streams the single active host cleanly in 3 stable priority tiers:
/// Tier 1: Waiting decisions (with strictly in-app LOW-risk inline Allow/Deny)
/// Tier 2: Errors & proactive handoff alerts (fixes F02 ERROR drop bug)
/// Tier 3: Unseen completed outcomes (`seenOutcomes` persistence)
struct DecisionInboxView: View {
    let onSelectSession: (String) -> Void
    let onSwitchToSessions: () -> Void

    @Environment(HerdallAppModel.self) private var model
    @Environment(\.colorScheme) private var colorScheme
    @State private var showRecentExpanded = false
    @State private var showClearErrorsConfirm = false

    var body: some View {
        let palette = HerdallPalette.forScheme(colorScheme)
        let mission = model.missionState

        TimelineView(.periodic(from: .now, by: 1)) { ctx in
            let nowMs = Int64(ctx.date.timeIntervalSince1970 * 1000)
            let seenMap = model.seenOutcomesKotlinMap
            let inboxItems = mission.inboxItems(seenOutcomes: seenMap, nowMs: nowMs)
            let waitingItems = inboxItems.filter { $0.tier == .waitingDecision }
            let errorItems = inboxItems.filter { $0.tier == .errorOrHandoff }
            let outcomeItems = inboxItems.filter { $0.tier == .unseenOutcome }
            let running = mission.runningSessions
            let recent = mission.recentCompletedSessions(seenOutcomes: seenMap)
            let activeRunCount = running.count + waitingItems.count
            let hostTitle = model.pairedHost?.hostName ?? mission.host.name

            ScrollView(.vertical, showsIndicators: false) {
                VStack(alignment: .leading, spacing: 16) {
                    if model.pairedHosts.count > 1 {
                        InboxHostSwitcherStrip(
                            hosts: model.pairedHosts,
                            activeHostId: model.activeHostId,
                            palette: palette,
                            onSelectHost: { model.switchHost($0) }
                        )
                    }

                    if let digest = model.catchUpDigest {
                        CatchUpDigestBanner(
                            digest: digest,
                            palette: palette,
                            onDismiss: { model.dismissCatchUpDigest() }
                        )
                    }

                    if let power = mission.host.power,
                       power.awakeGuardActive || (!power.onAc && activeRunCount > 0)
                    {
                        HostPowerStatusStrip(
                            hostName: hostTitle.isEmpty ? "Mac" : hostTitle,
                            power: power,
                            hasActiveRuns: activeRunCount > 0,
                            palette: palette
                        )
                    }

                    if inboxItems.isEmpty && (!running.isEmpty || !recent.isEmpty) {
                        inboxClearBanner(runningCount: running.count, palette: palette)
                    }

                    // Tier 1: Needs Your Decision
                    if !waitingItems.isEmpty {
                        VStack(alignment: .leading, spacing: 8) {
                            tierHeader(title: L10n.inboxTierWaiting, count: waitingItems.count, palette: palette)
                            ForEach(waitingItems, id: \.session.sessionKey) { item in
                                let gate = item.session.waiting?.gate
                                let isBusy = gate.map { model.gateBusyIds.contains($0.gateId) } ?? false
                                let canDefer = gate != nil
                                    && gate?.remoteAllowed == true
                                    && !isBusy
                                    && (model.hostCapabilities.canApprove || model.isDemoMode)
                                SwipeToDeferContainer(
                                    enabled: canDefer,
                                    deferLabel: HerdallModelsKt.deferActionLabel(hostPlatform: nil),
                                    palette: palette,
                                    onDefer: {
                                        if let gate {
                                            model.decideGate(gate, decision: .deferLocal)
                                        }
                                    }
                                ) {
                                    InboxWaitingCard(
                                        item: item,
                                        nowMs: nowMs,
                                        palette: palette,
                                        allowInlineLowRisk: item.inlineLowRiskEligible
                                            && model.showApprovalCards
                                            && (model.hostCapabilities.canApprove || model.isDemoMode),
                                        isBusy: isBusy,
                                        onOpen: { onSelectSession(item.session.sessionKey) },
                                        onInlineDecide: { gate, decision in
                                            model.decideGate(gate, decision: decision)
                                        }
                                    )
                                }
                            }
                        }
                    }

                    // Tier 2: Errors & Handoff Alerts (F02 fix)
                    if !errorItems.isEmpty {
                        VStack(alignment: .leading, spacing: 8) {
                            HStack {
                                tierHeader(title: L10n.inboxTierErrors, count: errorItems.count, palette: palette)
                                Spacer(minLength: 8)
                                if !mission.dismissibleErrorSessions.isEmpty {
                                    Button(L10n.actionClearAllErrors) {
                                        showClearErrorsConfirm = true
                                    }
                                    .herdallText(.label, weight: .semibold)
                                    .foregroundStyle(palette.error)
                                    .frame(minHeight: 32)
                                }
                            }
                            ForEach(errorItems, id: \.session.sessionKey) { item in
                                InboxErrorCard(
                                    session: item.session,
                                    showHandoff: model.showHandoffPrompts && !item.session.isCustomRun,
                                    palette: palette,
                                    onOpen: { onSelectSession(item.session.sessionKey) },
                                    onHandoff: {
                                        model.openHandoff(sessionKey: item.session.sessionKey, targetAgent: nil)
                                    }
                                )
                            }
                        }
                    }

                    // Tier 3: Unseen Completed Outcomes
                    if !outcomeItems.isEmpty {
                        VStack(alignment: .leading, spacing: 8) {
                            tierHeader(title: L10n.inboxTierOutcomes, count: outcomeItems.count, palette: palette)
                            ForEach(outcomeItems, id: \.session.sessionKey) { item in
                                InboxOutcomeRow(
                                    session: item.session,
                                    palette: palette,
                                    onOpen: {
                                        model.markOutcomeSeen(item.session)
                                        onSelectSession(item.session.sessionKey)
                                    }
                                )
                            }
                        }
                    }

                    // Running Now
                    if !running.isEmpty {
                        VStack(alignment: .leading, spacing: 8) {
                            tierHeader(title: L10n.inboxTierRunning, count: running.count, palette: palette)
                            ForEach(running, id: \.sessionKey) { session in
                                InboxRunningRow(
                                    session: session,
                                    palette: palette,
                                    onOpen: { onSelectSession(session.sessionKey) }
                                )
                            }
                        }
                    }

                    // Recent Completed (collapsible)
                    if !recent.isEmpty {
                        let expanded = showRecentExpanded || (inboxItems.isEmpty && running.isEmpty)
                        VStack(alignment: .leading, spacing: 8) {
                            Button {
                                HerdallHaptics.tick()
                                withAnimation(.easeOut(duration: 0.18)) {
                                    showRecentExpanded.toggle()
                                }
                            } label: {
                                HStack {
                                    tierHeader(title: L10n.inboxTierRecent, count: recent.count, palette: palette)
                                    Spacer(minLength: 8)
                                    Image(systemName: expanded ? "chevron.up" : "chevron.down")
                                        .herdallText(.label, weight: .semibold)
                                        .foregroundStyle(palette.textMuted)
                                        .accessibilityHidden(true)
                                }
                                .frame(minHeight: 36)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)

                            if expanded {
                                ForEach(recent, id: \.sessionKey) { session in
                                    InboxRunningRow(
                                        session: session,
                                        palette: palette,
                                        onOpen: { onSelectSession(session.sessionKey) }
                                    )
                                }
                            }
                        }
                    }
                }
                .padding(.horizontal, 16)
                .padding(.top, 12)
                .padding(.bottom, 24)
            }
            .background(palette.canvas.ignoresSafeArea())
            .alert(L10n.actionClearAllErrors, isPresented: $showClearErrorsConfirm) {
                Button(L10n.actionClearAllErrors, role: .destructive) {
                    model.dismissAllErrors()
                }
                Button(L10n.commonCancel, role: .cancel) {}
            }
        }
    }

    private func tierHeader(title: String, count: Int, palette: HerdallPalette) -> some View {
        HStack(spacing: 6) {
            Text(title.uppercased())
                .herdallText(.label, weight: .bold)
                .tracking(0.6)
                .foregroundStyle(palette.textMuted)
            Text("\(count)")
                .herdallText(.counter, weight: .bold)
                .monospacedDigit()
                .foregroundStyle(palette.textPrimary)
                .padding(.horizontal, 7)
                .padding(.vertical, 2)
                .background(palette.surfaceElevated, in: Capsule())
        }
    }

    private func inboxClearBanner(runningCount: Int, palette: HerdallPalette) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Image(systemName: "checkmark.circle.fill")
                    .herdallText(.subheadline, weight: .semibold)
                    .foregroundStyle(palette.running)
                    .accessibilityHidden(true)
                Text(L10n.inboxClearTitle)
                    .herdallText(.subheadline, weight: .bold)
                    .foregroundStyle(palette.textPrimary)
            }
            Text(L10n.inboxClearSubtitle)
                .herdallText(.bodySmall)
                .foregroundStyle(palette.textSecondary)

            if runningCount > 0 {
                Button {
                    HerdallHaptics.tick()
                    onSwitchToSessions()
                } label: {
                    Text(L10n.inboxClearCta)
                        .herdallText(.bodySmall, weight: .semibold)
                        .foregroundStyle(palette.antigravity)
                        .padding(.horizontal, 12)
                        .frame(minHeight: 40)
                        .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                }
                .buttonStyle(InstrumentPressStyle())
                .padding(.top, 2)
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(palette.surface, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .strokeBorder(palette.running.opacity(0.32), lineWidth: 1)
        )
    }
}

// MARK: - Inbox Multi-Host Switcher & Swipe-to-Defer

private struct InboxHostSwitcherStrip: View {
    let hosts: [PairedHostConfig]
    let activeHostId: String?
    let palette: HerdallPalette
    let onSelectHost: (String) -> Void

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(hosts, id: \.hostId) { host in
                    let isActive = host.hostId == activeHostId
                    Button {
                        if !isActive {
                            HerdallHaptics.tick()
                            onSelectHost(host.hostId)
                        }
                    } label: {
                        HStack(spacing: 6) {
                            Circle()
                                .fill(isActive ? palette.running : palette.textMuted.opacity(0.45))
                                .frame(width: 7, height: 7)
                                .accessibilityHidden(true)
                            Text(host.hostName)
                                .herdallText(.bodySmall, weight: isActive ? .bold : .medium)
                                .foregroundStyle(isActive ? palette.antigravity : palette.textSecondary)
                                .lineLimit(1)
                        }
                        .padding(.horizontal, 12)
                        .frame(minHeight: 44)
                        .background(
                            isActive ? palette.antigravity.opacity(palette.pillTintOpacity) : palette.surface,
                            in: Capsule()
                        )
                        .overlay(
                            Capsule().strokeBorder(
                                isActive ? palette.antigravity.opacity(0.45) : palette.hairlineStrong,
                                lineWidth: 1
                            )
                        )
                    }
                    .buttonStyle(InstrumentPressStyle())
                    .accessibilityLabel(isActive ? host.hostName : L10n.inboxSwitchHostA11y(host.hostName))
                    .accessibilityAddTraits(isActive ? .isSelected : [])
                }
            }
        }
    }
}

/// Strictly defer-only swipe wrapper (Lock-Screen / accidental-approval Red Line: NEVER Allow/Deny on swipe).
/// Always paired with a WCAG 2.2 SC 2.5.1 accessibility action for VoiceOver & Switch Control.
private struct SwipeToDeferContainer<Content: View>: View {
    let enabled: Bool
    let deferLabel: String
    let palette: HerdallPalette
    let onDefer: () -> Void
    @ViewBuilder let content: () -> Content

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var dragOffsetX: CGFloat = 0
    @State private var thresholdCrossed = false

    private let triggerThreshold: CGFloat = 84
    private let maxPull: CGFloat = 124

    var body: some View {
        ZStack(alignment: .trailing) {
            if enabled && dragOffsetX < -4 {
                HStack(spacing: 6) {
                    Spacer(minLength: 0)
                    Image(systemName: "laptopcomputer")
                        .herdallText(.bodySmall, weight: .bold)
                    Text(deferLabel)
                        .herdallText(.label, weight: .bold)
                        .lineLimit(2)
                        .multilineTextAlignment(.trailing)
                }
                .foregroundStyle(palette.waiting)
                .padding(.horizontal, 16)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(
                    palette.waiting.opacity(thresholdCrossed ? 0.22 : 0.12),
                    in: RoundedRectangle(cornerRadius: 16, style: .continuous)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 16, style: .continuous)
                        .strokeBorder(palette.waiting.opacity(thresholdCrossed ? 0.55 : 0.30), lineWidth: 1)
                )
                .accessibilityHidden(true)
            }

            content()
                .offset(x: dragOffsetX)
                .simultaneousGesture(
                    DragGesture(minimumDistance: 20)
                        .onChanged { value in
                            guard enabled else { return }
                            let dx = value.translation.width
                            let dy = value.translation.height
                            guard dx < 0, abs(dx) > abs(dy) * 1.4 else { return }
                            let clamped = max(-maxPull, dx)
                            dragOffsetX = clamped
                            let crossed = -clamped >= triggerThreshold
                            if crossed && !thresholdCrossed {
                                thresholdCrossed = true
                                HerdallHaptics.tick()
                            } else if !crossed && thresholdCrossed {
                                thresholdCrossed = false
                            }
                        }
                        .onEnded { _ in
                            guard enabled else { return }
                            let shouldDefer = -dragOffsetX >= triggerThreshold
                            withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
                                dragOffsetX = 0
                            }
                            thresholdCrossed = false
                            if shouldDefer {
                                onDefer()
                            }
                        }
                )
        }
        .accessibilityAction(named: deferLabel) {
            if enabled {
                onDefer()
            }
        }
    }
}

// MARK: - Inbox Cards

private struct InboxWaitingCard: View {
    let item: InboxItem
    let nowMs: Int64
    let palette: HerdallPalette
    let allowInlineLowRisk: Bool
    let isBusy: Bool
    let onOpen: () -> Void
    let onInlineDecide: (PendingGateInfo, GateDecision) -> Void

    var body: some View {
        let session = item.session
        let gate = session.waiting?.gate
        let riskColor: Color = {
            switch gate?.riskLevel {
            case .low: return palette.running
            case .high: return palette.error
            default: return palette.waiting
            }
        }()

        VStack(alignment: .leading, spacing: 10) {
            Button(action: {
                HerdallHaptics.tick()
                onOpen()
            }) {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(alignment: .center, spacing: 8) {
                        SessionAgentInlineGlyph(session: session, tint: palette.agentColor(session.agent), size: 15)
                        Text(session.displayTitle)
                            .herdallText(.subheadline, weight: .bold)
                            .foregroundStyle(palette.textPrimary)
                            .lineLimit(1)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        if let gate {
                            Text(gate.riskLevel.badgeLabel)
                                .herdallText(.badge, weight: .bold, design: .monospaced)
                                .foregroundStyle(riskColor)
                                .padding(.horizontal, 7)
                                .padding(.vertical, 2)
                                .background(riskColor.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                                .fixedSize()
                        }
                    }

                    HStack(spacing: 6) {
                        Text(session.repoGroupTitle)
                            .herdallText(.label, weight: .medium)
                            .foregroundStyle(palette.textMuted)
                            .lineLimit(1)
                        Text("·")
                            .foregroundStyle(palette.textMuted)
                        Text(HerdallModelsKt.waitingReasonLabel(reason: session.waiting?.reason ?? .unknown))
                            .herdallText(.label, weight: .medium)
                            .foregroundStyle(palette.textSecondary)
                            .lineLimit(1)
                        if let gate, gate.expiresAtMs > 0 {
                            Spacer(minLength: 4)
                            Text(gate.countdownLabel(nowMs: nowMs))
                                .herdallText(.counter, weight: .bold)
                                .monospacedDigit()
                                .foregroundStyle(palette.waiting)
                                .fixedSize()
                        }
                    }

                    let preview = gate?.commandPreview.trimmingCharacters(in: .whitespacesAndNewlines)
                        ?? session.waiting?.messagePreview?.trimmingCharacters(in: .whitespacesAndNewlines)
                        ?? session.stageCaptionLine
                    if !preview.isEmpty {
                        Text(preview)
                            .herdallText(.code)
                            .foregroundStyle(palette.textPrimary)
                            .lineLimit(2)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 7)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            // Strictly in-app LOW-risk inline Allow/Deny (Lock Screen Red Line untouched)
            if allowInlineLowRisk, let gate {
                HStack(spacing: 8) {
                    Button {
                        HerdallHaptics.confirm()
                        onInlineDecide(gate, .allow)
                    } label: {
                        Text(L10n.actionAllow)
                            .herdallText(.body, weight: .bold)
                            .foregroundStyle(palette.onRunning)
                            .frame(maxWidth: .infinity, minHeight: 44)
                            .background(palette.running, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    }
                    .buttonStyle(InstrumentPressStyle())
                    .disabled(isBusy)

                    Button {
                        HerdallHaptics.warning()
                        onInlineDecide(gate, .deny)
                    } label: {
                        Text(L10n.actionDeny)
                            .herdallText(.body, weight: .semibold)
                            .foregroundStyle(palette.error)
                            .frame(maxWidth: .infinity, minHeight: 44)
                            .background(palette.error.opacity(0.11), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 10, style: .continuous)
                                    .strokeBorder(palette.error.opacity(0.35), lineWidth: 1)
                            )
                    }
                    .buttonStyle(InstrumentPressStyle())
                    .disabled(isBusy)
                }

                HStack(spacing: 5) {
                    Image(systemName: "lock.fill")
                        .herdallText(.caption, weight: .medium)
                        .accessibilityHidden(true)
                    Text(L10n.inboxLowRiskInAppNote)
                        .herdallText(.label)
                }
                .foregroundStyle(palette.textMuted)
            }
        }
        .padding(12)
        .background(palette.surface, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .strokeBorder(palette.waiting.opacity(0.38), lineWidth: 1)
        )
    }
}

private struct InboxErrorCard: View {
    let session: SessionSnapshot
    let showHandoff: Bool
    let palette: HerdallPalette
    let onOpen: () -> Void
    let onHandoff: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Button(action: {
                HerdallHaptics.tick()
                onOpen()
            }) {
                VStack(alignment: .leading, spacing: 5) {
                    HStack(spacing: 8) {
                        SessionAgentInlineGlyph(session: session, tint: palette.agentColor(session.agent), size: 15)
                        Text(session.displayTitle)
                            .herdallText(.subheadline, weight: .bold)
                            .foregroundStyle(palette.textPrimary)
                            .lineLimit(1)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        Text(L10n.notifVerbError.uppercased())
                            .herdallText(.badge, weight: .bold, design: .monospaced)
                            .foregroundStyle(palette.error)
                            .padding(.horizontal, 7)
                            .padding(.vertical, 2)
                            .background(palette.error.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                    }
                    Text(session.lastError?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty == false
                         ? (session.lastError ?? "")
                         : session.stageCaptionLine)
                        .herdallText(.bodySmall)
                        .foregroundStyle(palette.textSecondary)
                        .lineLimit(2)
                        .multilineTextAlignment(.leading)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            HStack(spacing: 8) {
                if showHandoff {
                    Button {
                        HerdallHaptics.tick()
                        onHandoff()
                    } label: {
                        Text(L10n.actionHandoff)
                            .herdallText(.bodySmall, weight: .bold)
                            .foregroundStyle(palette.onAccent)
                            .frame(maxWidth: .infinity, minHeight: 44)
                            .background(palette.antigravity, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    }
                    .buttonStyle(InstrumentPressStyle())
                }

                Button {
                    HerdallHaptics.tick()
                    onOpen()
                } label: {
                    Text(L10n.actionLog)
                        .herdallText(.bodySmall, weight: .semibold)
                        .foregroundStyle(palette.textPrimary)
                        .padding(.horizontal, 14)
                        .frame(minHeight: 44)
                        .background(palette.surfaceElevated, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                }
                .buttonStyle(InstrumentPressStyle())
            }
        }
        .padding(12)
        .background(palette.surface, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .strokeBorder(palette.error.opacity(0.36), lineWidth: 1)
        )
    }
}

private struct InboxOutcomeRow: View {
    let session: SessionSnapshot
    let palette: HerdallPalette
    let onOpen: () -> Void

    var body: some View {
        Button(action: {
            HerdallHaptics.tick()
            onOpen()
        }) {
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 8) {
                    SessionAgentInlineGlyph(session: session, tint: palette.agentColor(session.agent), size: 15)
                    Text(session.displayTitle)
                        .herdallText(.subheadline, weight: .bold)
                        .foregroundStyle(palette.textPrimary)
                        .lineLimit(1)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    Text("NEW")
                        .herdallText(.label, weight: .bold, design: .monospaced)
                        .foregroundStyle(palette.antigravity)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                }
                if let preview = session.lastOutcomePreview, !preview.isEmpty {
                    Text(preview)
                        .herdallText(.bodySmall)
                        .foregroundStyle(palette.textSecondary)
                        .lineLimit(2)
                        .multilineTextAlignment(.leading)
                }
                if let question = session.outcomeClosingQuestion, !question.isEmpty {
                    Text(question)
                        .herdallText(.bodySmall, weight: .semibold)
                        .foregroundStyle(palette.textPrimary)
                        .lineLimit(2)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 6)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(palette.antigravity.opacity(0.09), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                }
            }
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 16, style: .continuous)
                    .strokeBorder(palette.antigravity.opacity(0.34), lineWidth: 1)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(InstrumentPressStyle())
    }
}

private struct InboxRunningRow: View {
    let session: SessionSnapshot
    let palette: HerdallPalette
    let onOpen: () -> Void

    var body: some View {
        let tone = session.isCompletedState ? palette.running : palette.statusColor(session.status)
        Button(action: {
            HerdallHaptics.tick()
            onOpen()
        }) {
            HStack(alignment: .center, spacing: 10) {
                SessionAgentInlineGlyph(session: session, tint: palette.agentColor(session.agent), size: 15)
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 6) {
                        Text(session.displayTitle)
                            .herdallText(.subheadline, weight: .semibold)
                            .foregroundStyle(palette.textPrimary)
                            .lineLimit(1)
                        if session.pinned {
                            Image(systemName: "pin.fill")
                                .herdallText(.caption, weight: .semibold)
                                .foregroundStyle(palette.antigravity)
                                .accessibilityHidden(true)
                        }
                    }
                    Text(session.stageCaptionLine)
                        .herdallText(.bodySmall)
                        .foregroundStyle(palette.textSecondary)
                        .lineLimit(1)
                }
                .frame(maxWidth: .infinity, alignment: .leading)

                if let ctxPct = session.usage?.contextUsedPct?.intValue, ctxPct >= 75 {
                    Text("CTX \(ctxPct)%")
                        .herdallText(.label, weight: .bold, design: .monospaced)
                        .monospacedDigit()
                        .foregroundStyle(palette.waiting)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(palette.waiting.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                } else {
                    InstrumentStatusIcon(
                        status: session.status,
                        isCompleted: session.isCompletedState,
                        color: tone,
                        size: 12
                    )
                    .frame(width: 20, height: 20)
                    .geometryGroup()
                    .fixedSize()
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 10)
            .frame(minHeight: 54)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder(palette.hairline, lineWidth: 1)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(InstrumentPressStyle())
    }
}

// MARK: - Sessions Tab (Repo-Grouped + Filter Chips)

private enum SessionListFilter: CaseIterable, Identifiable {
    case all, waiting, running, completed
    var id: Self { self }

    var label: String {
        switch self {
        case .all: return L10n.sessionsFilterAll
        case .waiting: return L10n.sessionsFilterWaiting
        case .running: return L10n.sessionsFilterRunning
        case .completed: return L10n.sessionsFilterCompleted
        }
    }
}

struct SessionsTabView: View {
    let onSelectSession: (String) -> Void

    @Environment(HerdallAppModel.self) private var model
    @Environment(\.colorScheme) private var colorScheme
    @State private var filter: SessionListFilter = .all

    var body: some View {
        let palette = HerdallPalette.forScheme(colorScheme)
        let groups: [ProjectSessionGroup] = model.missionState.groupedByProject.compactMap { group in
            let matching = group.sessions.filter { matches($0) }
            return matching.isEmpty
                ? nil
                : group.doCopy(projectName: group.projectName, sessions: matching, groupKey: group.groupKey)
        }

        ScrollView(.vertical, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 14) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(SessionListFilter.allCases) { item in
                            let selected = filter == item
                            Button {
                                HerdallHaptics.tick()
                                filter = item
                            } label: {
                                Text(item.label)
                                    .herdallText(.bodySmall, weight: .semibold)
                                    .foregroundStyle(selected ? palette.antigravity : palette.textSecondary)
                                    .padding(.horizontal, 14)
                                    .frame(minHeight: 40)
                                    .background(
                                        selected ? palette.antigravity.opacity(palette.pillTintOpacity) : palette.surface,
                                        in: Capsule()
                                    )
                                    .overlay(
                                        Capsule().strokeBorder(
                                            selected ? palette.antigravity.opacity(0.45) : palette.hairlineStrong,
                                            lineWidth: 1
                                        )
                                    )
                            }
                            .buttonStyle(InstrumentPressStyle())
                        }
                    }
                    .padding(.horizontal, 16)
                }

                if groups.isEmpty {
                    VStack(alignment: .leading, spacing: 10) {
                        Text(L10n.sessionsEmptyFilterTitle)
                            .herdallText(.subheadline, weight: .semibold)
                            .foregroundStyle(palette.textPrimary)
                        if filter != .all {
                            Button(L10n.sessionsEmptyFilterCta) {
                                HerdallHaptics.tick()
                                filter = .all
                            }
                            .herdallText(.bodySmall, weight: .semibold)
                            .foregroundStyle(palette.antigravity)
                            .frame(minHeight: 44)
                        }
                    }
                    .padding(16)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                    .padding(.horizontal, 16)
                } else {
                    ForEach(groups, id: \.groupKey) { group in
                        VStack(alignment: .leading, spacing: 8) {
                            RepositorySectionHeader(group: group, palette: palette)
                                .padding(.horizontal, 16)
                            ForEach(group.sessions, id: \.sessionKey) { session in
                                InboxRunningRow(
                                    session: session,
                                    palette: palette,
                                    onOpen: { onSelectSession(session.sessionKey) }
                                )
                                .padding(.horizontal, 16)
                            }
                        }
                    }
                }
            }
            .padding(.top, 12)
            .padding(.bottom, 24)
        }
        .background(palette.canvas.ignoresSafeArea())
    }

    private func matches(_ session: SessionSnapshot) -> Bool {
        switch filter {
        case .all: return true
        case .waiting: return session.status == .waitingInput || session.status == .error
        case .running: return session.status == .running
        case .completed: return session.isCompletedState || session.status == .idle || session.status == .ended
        }
    }
}

// MARK: - Activity Tab

struct ActivityTabView: View {
    @Environment(HerdallAppModel.self) private var model
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        let palette = HerdallPalette.forScheme(colorScheme)
        let mission = model.missionState
        let activeCount = mission.runningSessions.count + mission.pendingDecisionSessions.count
        InstrumentIdleFlightLog(
            flightLog: mission.flightLog,
            quotas: mission.quotas,
            activeRunCount: activeCount,
            palette: palette
        )
        .background(palette.canvas.ignoresSafeArea())
    }
}
