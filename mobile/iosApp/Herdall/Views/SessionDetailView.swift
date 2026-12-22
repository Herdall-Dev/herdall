import HerdallShared
import SwiftUI
import UIKit

private enum InspectorTab: String, CaseIterable, Identifiable {
    case trail = "Trail"
    case events = "Events"
    case files = "Files"

    var id: String { rawValue }
}

struct SessionDetailView: View {
    let sessionKey: String
    var embeddedInWorkspace: Bool = false

    @Environment(HerdallAppModel.self) private var model
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.dismiss) private var dismiss

    @State private var selectedTab: InspectorTab = .trail
    @State private var hasInitializedTab = false
    @State private var errorsOnly = false
    @State private var previewTarget: FilePreviewTarget? = nil

    var body: some View {
        let palette = HerdallPalette.forScheme(colorScheme)
        let activeDetail = model.detailState?.session.sessionKey == sessionKey ? model.detailState : nil
        let session = activeDetail?.session ?? model.missionState.sessions[sessionKey]
        let events = activeDetail?.events ?? []
        let milestones = activeDetail?.milestones ?? []

        VStack(spacing: 0) {
            if let session {
                let statusTone = session.isCompletedState ? palette.running : palette.statusColor(session.status)

                if !embeddedInWorkspace {
                    // Pinned compact header (zero duplication of main Instrument screen)
                    sheetTopHeader(session: session, statusTone: statusTone, palette: palette)
                }

                // Pinned segmented inspector tabs (always reachable while scrolling logs)
                inspectorTabBar(
                    milestonesCount: milestones.count,
                    eventsCount: events.count,
                    filesCount: session.filesTouched.count,
                    palette: palette
                )

                hairline(palette)

                // Scrollable diagnostic content immediately above the fold
                ScrollView(.vertical, showsIndicators: false) {
                    VStack(alignment: .leading, spacing: 0) {
                        switch selectedTab {
                        case .trail:
                            trailTabContent(
                                session: session,
                                milestones: milestones,
                                eventsCount: events.count,
                                palette: palette
                            )
                        case .events:
                            eventsTabContent(events: events, palette: palette)
                        case .files:
                            filesTabContent(
                                files: session.filesTouched,
                                fileDeltas: session.fileDeltas,
                                palette: palette
                            )
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .scrollBounceBehavior(.basedOnSize)

                if !embeddedInWorkspace {
                    pinnedActionFooter(session: session, palette: palette)
                }
            } else {
                VStack(spacing: 12) {
                    ProgressView().tint(palette.antigravity)
                    Text(L10n.detailLoadingActivity)
                        .herdallText(.bodySmall, weight: .medium)
                        .foregroundStyle(palette.textSecondary)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .background(palette.canvas.ignoresSafeArea())
        .task {
            model.openSessionDetail(sessionKey)
        }
        .onChange(of: milestones.count) { _, newCount in
            syncDefaultTab(
                milestonesCount: newCount,
                eventsCount: events.count,
                hasSubagents: !(session?.activeSubagents.isEmpty ?? true)
            )
        }
        .onChange(of: events.count) { _, newCount in
            syncDefaultTab(
                milestonesCount: milestones.count,
                eventsCount: newCount,
                hasSubagents: !(session?.activeSubagents.isEmpty ?? true)
            )
        }
        .onChange(of: session?.activeSubagents.count ?? 0) { _, newCount in
            syncDefaultTab(
                milestonesCount: milestones.count,
                eventsCount: events.count,
                hasSubagents: newCount > 0
            )
        }
        .onDisappear {
            model.closeSessionDetail()
        }
        .navigationDestination(item: Binding(
            get: { embeddedInWorkspace ? previewTarget : nil },
            set: { if embeddedInWorkspace { previewTarget = $0 } }
        )) { target in
            FilePreviewSheet(
                sessionKey: sessionKey,
                rawPath: target.rawPath,
                embeddedInNavigationStack: true
            ) { path, mode in
                await model.fetchFilePreview(sessionKey: sessionKey, path: path, mode: mode)
            }
            .id(target.id)
        }
        .sheet(item: Binding(
            get: { embeddedInWorkspace ? nil : previewTarget },
            set: { if !embeddedInWorkspace { previewTarget = $0 } }
        )) { target in
            FilePreviewSheet(
                sessionKey: sessionKey,
                rawPath: target.rawPath
            ) { path, mode in
                await model.fetchFilePreview(sessionKey: sessionKey, path: path, mode: mode)
            }
            .id(target.id)
        }
    }

    private func syncDefaultTab(milestonesCount: Int, eventsCount: Int, hasSubagents: Bool) {
        guard !hasInitializedTab else { return }
        if milestonesCount > 0 || hasSubagents {
            selectedTab = .trail
            hasInitializedTab = true
        } else if eventsCount > 0 {
            selectedTab = .events
            hasInitializedTab = true
        }
    }

    // MARK: - Pinned Compact Header

    private func sheetTopHeader(session: SessionSnapshot, statusTone: Color, palette: HerdallPalette) -> some View {
        VStack(spacing: 0) {
            HStack(alignment: .center, spacing: 10) {
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 7) {
                        Text(session.displayTitle)
                            .herdallText(.headline, weight: .bold)
                            .tracking(-0.4)
                            .foregroundStyle(palette.textPrimary)
                            .lineLimit(1)

                        HStack(spacing: 4) {
                            InstrumentStatusIcon(
                                status: session.status,
                                isCompleted: session.isCompletedState,
                                color: statusTone,
                                size: 10
                            )
                            Text(session.stagePhaseLabel)
                                .herdallText(.caption, weight: .bold)
                                .tracking(0.6)
                                .foregroundStyle(statusTone)
                        }
                        .padding(.horizontal, 7)
                        .padding(.vertical, 3)
                        .background(statusTone.opacity(0.14), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                    }

                    // Subtitle and metrics share a row while they fit; otherwise the metrics move to
                    // their own line instead of squeezing the agent and branch to a few letters. Each
                    // reading is fixed-size, so at large text sizes the readings keep breaking onto
                    // more lines (line totals first, then one reading per line) rather than spilling
                    // past the trailing edge.
                    let readings = headerReadings(session: session)
                    let primaryReadings = readings.filter { $0 != .lines }
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 6) {
                            headerSubtitle(session: session, palette: palette)
                            headerMetrics(readings, session: session, palette: palette, leadingSeparator: true)
                        }
                        VStack(alignment: .leading, spacing: 3) {
                            headerSubtitle(session: session, palette: palette)
                            headerMetrics(readings, session: session, palette: palette, leadingSeparator: false)
                        }
                        VStack(alignment: .leading, spacing: 3) {
                            headerSubtitle(session: session, palette: palette)
                            headerMetrics(primaryReadings, session: session, palette: palette, leadingSeparator: false)
                            if readings.contains(.lines) {
                                headerMetrics([.lines], session: session, palette: palette, leadingSeparator: false)
                            }
                        }
                        VStack(alignment: .leading, spacing: 3) {
                            headerSubtitle(session: session, palette: palette)
                            ForEach(readings, id: \.self) { reading in
                                headerMetrics([reading], session: session, palette: palette, leadingSeparator: false)
                            }
                        }
                    }
                    // Dense instrument row: scales, but stops at accessibility2 like the other instrument rows.
                    .dynamicTypeSize(...DynamicTypeSize.accessibility2)
                }
                .frame(maxWidth: .infinity, alignment: .leading)

                Button {
                    HerdallHaptics.tick()
                    dismiss()
                } label: {
                    Text("Done")
                        .herdallText(.bodySmall, weight: .semibold)
                        .foregroundStyle(palette.textPrimary)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .frame(minHeight: 36)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 9, style: .continuous)
                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                        )
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())
                .accessibilityLabel("Close log inspector")
            }
            .padding(.horizontal, 20)
            .padding(.top, 22)
            .padding(.bottom, 10)

            hairline(palette)
        }
    }

    private func headerSubtitle(session: SessionSnapshot, palette: HerdallPalette) -> some View {
        StageSubtitleRow(
            session: session,
            palette: palette,
            glyphSize: 12.5,
            fontSize: 12.5
        )
    }

    /// One header reading after the subtitle. Each reading appears at most once per session.
    private enum HeaderReading: Hashable {
        case hero(String)
        case clock
        case context(String)
        case cost(String)
        case lines
    }

    /// Header readings in display order: hero metric or run clock, context, cost and line totals.
    private func headerReadings(session: SessionSnapshot) -> [HeaderReading] {
        var readings: [HeaderReading] = []
        if let hero = session.dialHeroValue {
            readings.append(.hero(hero))
        } else if session.status.isActive {
            readings.append(.clock)
        }
        if let ctxBadge = session.usage?.compactHeaderBadge {
            readings.append(.context(ctxBadge))
        }
        if let cost = session.usage?.formattedCost {
            readings.append(.cost(cost))
        }
        if session.lineTotals != nil {
            readings.append(.lines)
        }
        return readings
    }

    /// One line of header readings separated by "·" (plus a leading separator when the line
    /// follows the subtitle inline).
    private func headerMetrics(
        _ readings: [HeaderReading],
        session: SessionSnapshot,
        palette: HerdallPalette,
        leadingSeparator: Bool
    ) -> some View {
        HStack(spacing: 6) {
            ForEach(Array(readings.enumerated()), id: \.element) { index, reading in
                if leadingSeparator || index > 0 { headerSeparator(palette) }
                headerReadingView(reading, session: session, palette: palette)
                    .fixedSize(horizontal: true, vertical: false)
                    .layoutPriority(1)
            }
        }
    }

    @ViewBuilder
    private func headerReadingView(_ reading: HeaderReading, session: SessionSnapshot, palette: HerdallPalette) -> some View {
        switch reading {
        case .hero(let hero):
            Text(hero)
                .herdallText(.counter, weight: .semibold, design: .monospaced)
                .monospacedDigit()
                .foregroundStyle(palette.textSecondary)
        case .clock:
            LiveDialClockText(sinceMs: session.timerAnchorMs)
                .herdallText(.counter, weight: .semibold, design: .monospaced)
                .foregroundStyle(palette.textSecondary)
        case .context(let ctxBadge):
            let rawPct = Int(session.usage?.contextUsedPctOrMinusOne ?? -1)
            let ctxTone = rawPct >= 0 ? palette.contextTone(usedPct: rawPct) : palette.textSecondary
            Text(ctxBadge)
                .herdallText(.label, weight: .semibold, design: .monospaced)
                .monospacedDigit()
                .foregroundStyle(ctxTone)
        case .cost(let cost):
            Text(cost)
                .herdallText(.label, weight: .medium, design: .monospaced)
                .monospacedDigit()
                .foregroundStyle(palette.textMuted)
        case .lines:
            if let lineTotals = session.lineTotals {
                // "+156 −23" (U+2212, tabular digits), read as "156 lines added, 23 removed".
                Text(lineTotals.displayText)
                    .herdallText(.label, weight: .medium, design: .monospaced)
                    .monospacedDigit()
                    .foregroundStyle(palette.textMuted)
                    .accessibilityLabel(lineTotals.accessibilityLabel)
            }
        }
    }

    private func headerSeparator(_ palette: HerdallPalette) -> some View {
        Text("·")
            .foregroundStyle(palette.textMuted)
            .accessibilityHidden(true)
    }

    // MARK: - Pinned Inspector Tabs

    private func inspectorTabBar(
        milestonesCount: Int,
        eventsCount: Int,
        filesCount: Int,
        palette: HerdallPalette
    ) -> some View {
        HStack(spacing: 6) {
            tabPill(tab: .trail, title: L10n.detailSubtabSteps, count: milestonesCount, palette: palette)
            tabPill(tab: .events, title: L10n.detailSubtabEvents, count: eventsCount, palette: palette)
            tabPill(tab: .files, title: L10n.detailSubtabFiles, count: filesCount, palette: palette)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 6)
        .background(palette.inset)
        // Dense tab strip: scales, but stops at accessibility2 so three tabs still fit one row.
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
    }

    private func tabPill(
        tab: InspectorTab,
        title: String,
        count: Int,
        palette: HerdallPalette
    ) -> some View {
        let isSelected = selectedTab == tab

        return Button {
            HerdallHaptics.tick()
            withAnimation(.spring(duration: 0.25, bounce: 0)) {
                selectedTab = tab
            }
        } label: {
            HStack(spacing: 5) {
                Text(title)
                    .herdallText(.bodySmall, weight: isSelected ? .semibold : .medium)
                    .foregroundStyle(isSelected ? palette.textPrimary : palette.textSecondary)
                if count > 0 {
                    Text("\(count)")
                        .herdallText(.label, weight: .semibold, design: .monospaced)
                        .monospacedDigit()
                        .foregroundStyle(isSelected ? palette.textSecondary : palette.textMuted)
                }
            }
            .padding(.vertical, 6)
            .frame(maxWidth: .infinity)
            .frame(minHeight: 36)
            .background(
                isSelected ? palette.surface : Color.clear,
                in: RoundedRectangle(cornerRadius: 9, style: .continuous)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .strokeBorder(isSelected ? palette.hairlineStrong : Color.clear, lineWidth: 1)
            )
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(InstrumentPressStyle())
        .accessibilityLabel("\(title), \(count) items")
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }

    // MARK: - Attention Strip (Waiting / Error)

    private func attentionBannerBand(
        icon: String,
        tag: String,
        headline: String,
        detail: String?,
        sinceMs: Int64,
        tint: Color,
        palette: HerdallPalette
    ) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 6) {
                Image(systemName: icon)
                    .herdallText(.label, weight: .semibold)
                    .foregroundStyle(tint)
                Text(tag)
                    .herdallText(.label, weight: .bold)
                    .tracking(0.7)
                    .foregroundStyle(tint)
                Spacer()
                if sinceMs > 0 {
                    RelativeAgeText(timestampMs: sinceMs)
                        .herdallText(.label, weight: .semibold, design: .monospaced)
                        .foregroundStyle(tint)
                }
            }

            Text(headline)
                .herdallText(.body, weight: .semibold)
                .foregroundStyle(palette.textPrimary)
                .lineSpacing(3)
                .fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)

            if let detail, !detail.isEmpty, detail != headline {
                Text(detail)
                    .herdallText(.code, design: .monospaced)
                    .foregroundStyle(palette.textSecondary)
                    .lineSpacing(3)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(tint.opacity(0.09), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .strokeBorder(tint.opacity(0.32), lineWidth: 1)
        )
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
    }

    // MARK: - Tab 1: Trail (Context + Milestones)

    private func trailTabContent(
        session: SessionSnapshot,
        milestones: [Milestone],
        eventsCount: Int,
        palette: HerdallPalette
    ) -> some View {
        let digest = session.digest

        return VStack(alignment: .leading, spacing: 0) {
            if let waiting = session.waiting {
                attentionBannerBand(
                    icon: "hand.raised.fill",
                    tag: HerdallModelsKt.waitingReasonLabel(reason: waiting.reason).uppercased(),
                    headline: digest?.headline ?? waiting.messagePreview ?? L10n.detailActionRequiredOnComputer,
                    detail: waiting.messagePreview != digest?.headline ? waiting.messagePreview : waiting.targetSummary,
                    sinceMs: waiting.sinceMs,
                    tint: palette.waiting,
                    palette: palette
                )
            } else if session.status == .error {
                attentionBannerBand(
                    icon: "exclamationmark.triangle.fill",
                    tag: "EXECUTION ERROR",
                    headline: session.lastError ?? digest?.headline ?? "Blocked by error",
                    detail: session.lastToolSummary,
                    sinceMs: session.timerAnchorMs,
                    tint: palette.error,
                    palette: palette
                )
            }

            if !session.activeSubagents.isEmpty {
                InstrumentSubagentsBlock(
                    subagents: session.activeSubagents,
                    palette: palette,
                    maxVisible: nil,
                    onTapOverflow: nil
                )
                hairline(palette)
            }

            let rhythm = session.effectiveRhythm
            let goalText = session.sessionGoalText
            let planPath = session.activePlanPath?.trimmingCharacters(in: .whitespacesAndNewlines)
            let hasPlan = planPath.map { !$0.isEmpty } ?? false
            let planName = session.activePlanDisplayName
            let latestRequest = session.distinctLatestRequest
            let pullRequest = session.visiblePullRequest

            if goalText != nil || hasPlan || pullRequest != nil {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 8) {
                        Text("SESSION GOAL")
                            .herdallText(.label, weight: .semibold)
                            .tracking(0.8)
                            .foregroundStyle(palette.textMuted)
                        Spacer()
                        if !rhythm.isEmpty {
                            RhythmSparkBar(
                                rhythm: rhythm,
                                lastBeatMs: session.lastEventAtMs,
                                palette: palette,
                                showAge: !session.isCompletedState
                            )
                        }
                    }

                    if let goal = goalText {
                        Text(goal)
                            .herdallText(.bodySmall)
                            .foregroundStyle(palette.textPrimary)
                            .lineSpacing(3)
                            .lineLimit(4)
                            .fixedSize(horizontal: false, vertical: true)
                    }

                    if let planPath, !planPath.isEmpty, let planName {
                        Button {
                            HerdallHaptics.tick()
                            previewTarget = FilePreviewTarget(rawPath: planPath)
                        } label: {
                            HStack(spacing: 6) {
                                Image(systemName: "doc.text.fill")
                                    .herdallText(.caption, weight: .semibold)
                                    .foregroundStyle(palette.grok)
                                    .accessibilityHidden(true)
                                Text("PLAN")
                                    .herdallText(.label, weight: .bold, design: .monospaced)
                                    .tracking(0.5)
                                    .foregroundStyle(palette.grok)
                                Text("·")
                                    .herdallText(.caption, weight: .semibold)
                                    .foregroundStyle(palette.textMuted)
                                    .accessibilityHidden(true)
                                Text(planName)
                                    .herdallText(.counter, weight: .medium, design: .monospaced)
                                    .foregroundStyle(palette.textPrimary)
                                    .lineLimit(1)
                                    .truncationMode(.middle)
                                Image(systemName: "chevron.right")
                                    .herdallText(.caption, weight: .semibold)
                                    .foregroundStyle(palette.textMuted)
                                    .accessibilityHidden(true)
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                            .background(
                                palette.grok.opacity(palette.pillTintOpacity),
                                in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: 8, style: .continuous)
                                    .strokeBorder(palette.grok.opacity(0.28), lineWidth: 1)
                            )
                            .frame(minHeight: 44, alignment: .leading)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Active plan \(planName)")
                        .accessibilityHint("Double tap to preview plan file")
                    }

                    if let pullRequest {
                        PullRequestChip(pullRequest: pullRequest, palette: palette)
                    }

                    if let latest = latestRequest {
                        Rectangle()
                            .fill(palette.hairline)
                            .frame(height: 1)
                            .padding(.top, 2)
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text("LATEST")
                                .herdallText(.label, weight: .bold, design: .monospaced)
                                .tracking(0.6)
                                .foregroundStyle(palette.textMuted)
                            Text(latest)
                                .herdallText(.bodySmall)
                                .foregroundStyle(palette.textSecondary)
                                .lineLimit(2)
                                .truncationMode(.tail)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                        .padding(.top, 2)
                    }
                }
                .padding(.horizontal, 20)
                .padding(.vertical, 13)

                hairline(palette)
            } else if !rhythm.isEmpty {
                HStack {
                    Text("HEARTBEAT")
                        .herdallText(.label, weight: .semibold)
                        .tracking(0.8)
                        .foregroundStyle(palette.textMuted)
                    Spacer()
                    RhythmSparkBar(
                        rhythm: rhythm,
                        lastBeatMs: session.lastEventAtMs,
                        palette: palette,
                        showAge: !session.isCompletedState
                    )
                }
                .padding(.horizontal, 20)
                .padding(.vertical, 12)

                hairline(palette)
            }

            if milestones.isEmpty {
                emptyTabMessage(
                    title: "No milestones yet",
                    subtitle: eventsCount > 0
                        ? "Switch to Events to inspect all \(eventsCount) raw activity records."
                        : "Milestones appear here as \(session.harnessDisplayName) completes steps.",
                    palette: palette
                )
            } else {
                HStack {
                    Text("PROGRESS TRAIL")
                        .herdallText(.label, weight: .semibold)
                        .tracking(0.8)
                        .foregroundStyle(palette.textMuted)
                    Spacer()
                    Text("\(milestones.count) steps")
                        .herdallText(.label, weight: .medium, design: .monospaced)
                        .monospacedDigit()
                        .foregroundStyle(palette.textMuted)
                }
                .padding(.horizontal, 20)
                .padding(.top, 14)
                .padding(.bottom, 10)

                ForEach(Array(milestones.enumerated()), id: \.element.id) { idx, m in
                    let isLast = idx == milestones.count - 1
                    let tint = milestoneTint(m, palette: palette)

                    HStack(alignment: .top, spacing: 12) {
                        VStack(spacing: 0) {
                            milestoneGlyph(m, tint: tint)
                                .frame(width: 16, height: 16)
                                .padding(.top, 2)
                            if !isLast {
                                Rectangle()
                                    .fill(palette.hairline)
                                    .frame(width: 1)
                                    .frame(maxHeight: .infinity)
                                    .padding(.top, 4)
                            }
                        }
                        .frame(width: 16)

                        VStack(alignment: .leading, spacing: 3) {
                            HStack(alignment: .firstTextBaseline, spacing: 8) {
                                Text(m.title)
                                    .herdallText(.body, weight: .semibold)
                                    .foregroundStyle(palette.textPrimary)
                                    .lineLimit(2)
                                Spacer(minLength: 4)
                                RelativeAgeText(timestampMs: m.endedAtMs)
                                    .herdallText(.label, weight: .medium, design: .monospaced)
                                    .foregroundStyle(palette.textMuted)
                            }
                            if let detail = m.detail, !detail.isEmpty {
                                Text(detail)
                                    .herdallText(.bodySmall)
                                    .foregroundStyle(palette.textSecondary)
                                    .lineSpacing(2)
                                    .lineLimit(3)
                            }
                        }
                        .padding(.bottom, isLast ? 4 : 15)
                    }
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 20)
                }

                if eventsCount > 0 {
                    hairline(palette)
                        .padding(.top, 12)

                    Button {
                        HerdallHaptics.tick()
                        withAnimation(.spring(duration: 0.25, bounce: 0)) {
                            selectedTab = .events
                        }
                    } label: {
                        HStack {
                            Text("View \(eventsCount) raw events")
                                .herdallText(.bodySmall, weight: .semibold)
                                .foregroundStyle(palette.textPrimary)
                            Spacer()
                            Image(systemName: "chevron.right")
                                .herdallText(.bodySmall, weight: .semibold)
                                .foregroundStyle(palette.textMuted)
                        }
                        .padding(.horizontal, 20)
                        .frame(minHeight: 48)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(InstrumentPressStyle())
                }
            }
        }
        .padding(.bottom, 16)
    }

    // MARK: - Tab 2: Events (Raw Monospace Log)

    private func eventsTabContent(events: [CanonicalEvent], palette: HerdallPalette) -> some View {
        let errorCount = events.filter(\.isError).count
        let filtered = errorsOnly ? events.filter(\.isError) : events

        return VStack(alignment: .leading, spacing: 0) {
            if events.isEmpty {
                emptyTabMessage(
                    title: "No events recorded",
                    subtitle: "Live tool calls, turns, and status transitions stream here as they occur.",
                    palette: palette
                )
            } else {
                if errorCount > 0 {
                    HStack(spacing: 8) {
                        filterChip(title: "All (\(events.count))", active: !errorsOnly, tint: palette.textPrimary, palette: palette) {
                            errorsOnly = false
                        }
                        filterChip(title: "Errors (\(errorCount))", active: errorsOnly, tint: palette.error, palette: palette) {
                            errorsOnly = true
                        }
                        Spacer()
                    }
                    .padding(.horizontal, 20)
                    .padding(.vertical, 8)

                    hairline(palette)
                }

                ForEach(filtered, id: \.stableId) { ev in
                    let tagInfo = eventTagInfo(ev, palette: palette)

                    VStack(alignment: .leading, spacing: 5) {
                        HStack(spacing: 8) {
                            Text(HerdallFormatting.clockTime(timestampMs: ev.timestampMs))
                                .herdallText(.label, weight: .medium, design: .monospaced)
                                .monospacedDigit()
                                .foregroundStyle(palette.textMuted)

                            Text(tagInfo.label)
                                .herdallText(.caption, weight: .bold, design: .monospaced)
                                .foregroundStyle(tagInfo.tint)
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(tagInfo.tint.opacity(0.13), in: RoundedRectangle(cornerRadius: 4, style: .continuous))

                            Spacer(minLength: 4)

                            if let dur = ev.durationMs {
                                Text(HerdallFormatting.durationMs(dur.int64Value))
                                    .herdallText(.label, weight: .medium, design: .monospaced)
                                    .monospacedDigit()
                                    .foregroundStyle(palette.textSecondary)
                            }
                        }
                        // Dense metadata row: scales, but stops at accessibility2 so time, tag and duration share a line.
                        .dynamicTypeSize(...DynamicTypeSize.accessibility2)

                        Text(ev.summaryLine)
                            .herdallText(.code, design: .monospaced)
                            .foregroundStyle(ev.isError ? palette.error : palette.textPrimary)
                            .lineSpacing(3)
                            .lineLimit(4)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                    }
                    .padding(.horizontal, 20)
                    .padding(.vertical, 12)

                    hairline(palette)
                }
            }
        }
        .padding(.bottom, 16)
    }

    private func filterChip(
        title: String,
        active: Bool,
        tint: Color,
        palette: HerdallPalette,
        action: @escaping () -> Void
    ) -> some View {
        Button {
            HerdallHaptics.tick()
            action()
        } label: {
            Text(title)
                .herdallText(.counter, weight: .semibold, design: .monospaced)
                .monospacedDigit()
                .foregroundStyle(active ? tint : palette.textMuted)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .frame(minHeight: 32)
                .background(
                    active ? tint.opacity(0.14) : palette.surface,
                    in: RoundedRectangle(cornerRadius: 7, style: .continuous)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .strokeBorder(active ? tint.opacity(0.38) : palette.hairline, lineWidth: 1)
                )
                .frame(minHeight: 40)
                .contentShape(Rectangle())
        }
        .buttonStyle(InstrumentPressStyle())
    }

    // MARK: - Tab 3: Files

    private func filesTabContent(
        files: [String],
        fileDeltas: [String: FileLineDelta],
        palette: HerdallPalette
    ) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            if model.filePreviewMode == "off" {
                HStack(spacing: 8) {
                    Image(systemName: "eye.slash")
                        .herdallText(.bodySmall, weight: .semibold)
                        .foregroundStyle(palette.textSecondary)
                    Text("File preview is off — enable in Herdall Mac Settings")
                        .herdallText(.bodySmall, weight: .medium)
                        .foregroundStyle(palette.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, 20)
                .padding(.vertical, 10)
                .background(palette.surfaceElevated)

                hairline(palette)
            }

            if files.isEmpty {
                emptyTabMessage(
                    title: "No files modified yet",
                    subtitle: "Edited or created files touched by this run appear here.",
                    palette: palette
                )
            } else {
                ForEach(Array(files.enumerated()), id: \.offset) { _, rawPath in
                    let classified = HerdallModelsKt.classifyTouchedPath(raw: rawPath)
                    let delta = fileDeltas[rawPath]
                    let fileType = iosFileTypeVisual(fileName: classified.fileName, palette: palette)

                    Button {
                        HerdallHaptics.tick()
                        previewTarget = FilePreviewTarget(rawPath: rawPath)
                    } label: {
                        HStack(alignment: .center, spacing: 12) {
                            ZStack {
                                // fixed-size glyph: the file-type icon is centred in a fixed 28 pt tile.
                                Image(systemName: fileType.icon)
                                    .font(.system(size: 13, weight: .semibold))
                                    .foregroundStyle(fileType.tint)
                            }
                            .frame(width: 28, height: 28)
                            .background(
                                fileType.isNeutral ? palette.surfaceElevated : fileType.tint.opacity(palette.pillTintOpacity),
                                in: RoundedRectangle(cornerRadius: 7, style: .continuous)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: 7, style: .continuous)
                                    .strokeBorder(
                                        fileType.isNeutral ? palette.hairlineStrong : fileType.tint.opacity(0.28),
                                        lineWidth: 1
                                    )
                            )
                            .accessibilityHidden(true)

                            VStack(alignment: .leading, spacing: 3) {
                                Text(classified.fileName)
                                    .herdallText(.code, weight: .semibold, design: .monospaced)
                                    .foregroundStyle(palette.textPrimary)
                                    .lineLimit(1)
                                    .truncationMode(.middle)

                                if let badge = classified.badgeLabel {
                                    fileClassBadge(fileClass: classified.fileClass, label: badge, palette: palette)
                                } else if let dir = classified.directory, !dir.isEmpty {
                                    Text(dir)
                                        .herdallText(.counter, design: .monospaced)
                                        .foregroundStyle(palette.textMuted)
                                        .lineLimit(1)
                                        .truncationMode(.head)
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)

                            if let delta, (delta.added > 0 || delta.removed > 0) {
                                let pillBg: Color = {
                                    if delta.added > 0 && delta.removed == 0 {
                                        return palette.running.opacity(palette.pillTintOpacity)
                                    }
                                    if delta.removed > 0 && delta.added == 0 {
                                        return palette.error.opacity(palette.pillTintOpacity)
                                    }
                                    return palette.textMuted.opacity(palette.pillTintOpacity)
                                }()
                                HStack(spacing: 4) {
                                    if delta.added > 0 {
                                        Text("+\(delta.added)")
                                            .foregroundStyle(palette.running)
                                    }
                                    if delta.removed > 0 {
                                        Text("-\(delta.removed)")
                                            .foregroundStyle(palette.error)
                                    }
                                }
                                .herdallText(.caption, weight: .semibold, design: .monospaced)
                                .monospacedDigit()
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(pillBg, in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                            }

                            Image(systemName: "chevron.right")
                                .herdallText(.caption, weight: .semibold)
                                .foregroundStyle(palette.textMuted)
                                .accessibilityHidden(true)
                        }
                        .padding(.horizontal, 20)
                        .padding(.vertical, 10)
                        .frame(minHeight: 56)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityHint("Double tap to preview file")
                    .contextMenu {
                        Button("Copy path", systemImage: "doc.on.doc") {
                            UIPasteboard.general.string = rawPath
                        }
                    }

                    hairline(palette)
                }
            }
        }
        .padding(.bottom, 16)
    }

    @ViewBuilder
    private func fileClassBadge(fileClass: TouchedFileClass, label: String, palette: HerdallPalette) -> some View {
        switch fileClass {
        case .artifact:
            Text(label)
                .herdallText(.caption, weight: .bold, design: .monospaced)
                .tracking(0.4)
                .foregroundStyle(palette.antigravity)
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
        case .plan:
            Text(label)
                .herdallText(.caption, weight: .bold, design: .monospaced)
                .tracking(0.4)
                .foregroundStyle(palette.grok)
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(palette.grok.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
        case .memory:
            Text(label)
                .herdallText(.caption, weight: .bold, design: .monospaced)
                .tracking(0.4)
                .foregroundStyle(palette.textSecondary)
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(palette.surfaceElevated, in: RoundedRectangle(cornerRadius: 4, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 4, style: .continuous)
                        .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                )
        case .repo:
            EmptyView()
        }
    }

    private func iosFileTypeVisual(
        fileName: String,
        palette: HerdallPalette
    ) -> (icon: String, tint: Color, isNeutral: Bool) {
        let ext = (fileName as NSString).pathExtension.lowercased()
        switch ext {
        case "md", "markdown", "mdx":
            return ("doc.richtext", palette.antigravity, false)
        case "html", "htm":
            return ("globe", palette.grok, false)
        case "json", "yaml", "yml", "toml":
            return ("curlybraces", palette.textSecondary, true)
        case "rs", "swift", "kt", "kts", "ts", "tsx", "js", "jsx", "py", "go", "java",
             "c", "h", "cpp", "cc", "cs", "rb", "php", "sh", "zsh", "bash", "sql",
             "css", "scss", "xml", "gradle":
            return ("chevron.left.forwardslash.chevron.right", palette.textSecondary, true)
        default:
            return ("doc.text", palette.textMuted, true)
        }
    }

    // MARK: - Pinned Action Footer

    private func pinnedActionFooter(session: SessionSnapshot, palette: HerdallPalette) -> some View {
        VStack(spacing: 0) {
            hairline(palette)

            AdaptiveActionRow(spacing: 8) {
                footerActionButton(
                    title: session.pinned ? "Pinned" : "Pin",
                    icon: session.pinned ? "pin.fill" : "pin",
                    tint: session.pinned ? palette.antigravity : palette.textSecondary,
                    highlighted: session.pinned,
                    palette: palette
                ) {
                    HerdallHaptics.tick()
                    model.pinSession(session.sessionKey, pinned: !session.pinned)
                }

                footerActionButton(
                    title: session.muted ? "Muted" : "Mute",
                    icon: session.muted ? "bell.slash.fill" : "bell.slash",
                    tint: session.muted ? palette.waiting : palette.textSecondary,
                    highlighted: session.muted,
                    palette: palette
                ) {
                    HerdallHaptics.tick()
                    model.muteSession(session.sessionKey, muted: !session.muted)
                }

                if session.canDismiss {
                    footerActionButton(
                        title: "Clear",
                        icon: "xmark",
                        tint: palette.error,
                        highlighted: true,
                        palette: palette
                    ) {
                        HerdallHaptics.confirm()
                        model.dismissEnded(session.sessionKey)
                        dismiss()
                    }
                }
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 10)
            .background(palette.inset.ignoresSafeArea(edges: .bottom))
        }
    }

    private func footerActionButton(
        title: String,
        icon: String,
        tint: Color,
        highlighted: Bool,
        palette: HerdallPalette,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 6) {
                Image(systemName: icon)
                    .herdallText(.bodySmall, weight: .semibold)
                Text(title)
                    .herdallText(.bodySmall, weight: .semibold)
            }
            .foregroundStyle(tint)
            .padding(.vertical, 8)
            .frame(maxWidth: .infinity)
            .frame(minHeight: 40)
            .background(
                highlighted ? tint.opacity(0.14) : palette.surface,
                in: RoundedRectangle(cornerRadius: 10, style: .continuous)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .strokeBorder(highlighted ? tint.opacity(0.40) : palette.hairlineStrong, lineWidth: 1)
            )
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(InstrumentPressStyle())
    }

    // MARK: - Helpers

    private func emptyTabMessage(title: String, subtitle: String, palette: HerdallPalette) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title)
                .herdallText(.subheadline, weight: .semibold)
                .foregroundStyle(palette.textPrimary)
            Text(subtitle)
                .herdallText(.bodySmall)
                .foregroundStyle(palette.textSecondary)
                .lineSpacing(3)
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 24)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func hairline(_ palette: HerdallPalette) -> some View {
        Rectangle()
            .fill(palette.hairline)
            .frame(height: 1)
    }

    @ViewBuilder
    private func milestoneGlyph(_ m: Milestone, tint: Color) -> some View {
        if !m.ok || m.phase == .error {
            // fixed-size glyph: the milestone symbol is centred in the fixed 16 pt timeline column.
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.system(size: 11, weight: .bold))
                .foregroundStyle(tint)
        } else if m.phase == .waitingApproval || m.phase == .waitingAnswer {
            // fixed-size glyph: the milestone symbol is centred in the fixed 16 pt timeline column.
            Image(systemName: "hand.raised.fill")
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(tint)
        } else {
            // fixed-size glyph: the milestone symbol is centred in the fixed 16 pt timeline column.
            Image(systemName: "checkmark")
                .font(.system(size: 10, weight: .bold))
                .foregroundStyle(tint)
        }
    }

    private func milestoneTint(_ m: Milestone, palette: HerdallPalette) -> Color {
        if !m.ok || m.phase == .error { return palette.error }
        switch m.phase {
        case .waitingApproval, .waitingAnswer: return palette.waiting
        case .buildingTesting, .editing: return palette.running
        case .planning, .delegating: return palette.antigravity
        default: return palette.textSecondary
        }
    }

    private func eventTagInfo(_ ev: CanonicalEvent, palette: HerdallPalette) -> (label: String, tint: Color) {
        if ev.isError { return ("ERR", palette.error) }
        switch ev.kindType {
        case "tool_started": return ("TOOL", palette.antigravity)
        case "tool_finished": return ("DONE", palette.running)
        case "waiting_for_input": return ("WAIT", palette.waiting)
        case "subagent_started", "subagent_finished": return ("SUB", palette.grok)
        case "turn_started", "turn_finished": return ("TURN", palette.textSecondary)
        case "session_started": return ("INIT", palette.running)
        case "session_ended": return ("END", palette.textMuted)
        default: return (ev.kindType.prefix(5).uppercased(), palette.textSecondary)
        }
    }
}

private extension CanonicalEvent {
    var stableId: String {
        if let id {
            return "id:\(id.int64Value)"
        }
        return "seq:\(seq):\(timestampMs)"
    }
}
