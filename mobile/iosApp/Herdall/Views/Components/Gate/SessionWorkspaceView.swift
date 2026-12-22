import HerdallShared
import SwiftUI

private enum WorkspaceTab: Hashable {
    case now
    case outcome
    case log
}

/// Phase 2 shared state-adaptive Decision & Session Detail surface (C2, F03).
/// Pushed onto `NavigationStack` from Inbox, Sessions, and Notification/Live Activity deep links.
struct SessionWorkspaceView: View {
    let sessionKey: String
    var focusGateId: String? = nil
    var deepLinkNonce: Int = 0
    let onNavigateToSession: (String) -> Void
    let onAttachScreenshot: (Data, String, String?) -> Void
    let onSessionCleared: () -> Void

    @Environment(HerdallAppModel.self) private var model
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize

    @State private var selectedTab: WorkspaceTab = .now
    @State private var steerSheetMode: SteerSheetMode? = nil
    @State private var dismissedHandledGateId: String? = nil
    @State private var previewTargetPath: String? = nil

    var body: some View {
        let palette = HerdallPalette.forScheme(colorScheme)
        let mission = model.missionState
        let session = model.detailState?.session.sessionKey == sessionKey
            ? model.detailState?.session
            : mission.sessions[sessionKey]
        let approvalHostName = HerdallModelsKt.hostDisplayName(
            pairedHostName: model.pairedHost?.hostName,
            missionHostName: mission.host.name
        )

        Group {
            if let session {
                let statusTone = session.isCompletedState ? palette.running : palette.statusColor(session.status)
                let otherPending = mission.pendingDecisionSessions.filter { $0.sessionKey != session.sessionKey }

                VStack(spacing: 0) {
                    compactHeader(session: session, statusTone: statusTone, palette: palette)
                    workspaceTabBar(palette: palette)

                    Rectangle()
                        .fill(palette.hairline)
                        .frame(height: 1)

                    Group {
                        switch selectedTab {
                        case .now:
                            nowTabContent(
                                session: session,
                                mission: mission,
                                approvalHostName: approvalHostName,
                                statusTone: statusTone,
                                palette: palette
                            )
                        case .outcome:
                            outcomeTabContent(session: session, palette: palette)
                        case .log:
                            SessionDetailView(sessionKey: sessionKey, embeddedInWorkspace: true)
                        }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)

                    if session.status == .waitingInput && selectedTab == .now {
                        if !otherPending.isEmpty {
                            stickyDecisionQueueStrip(
                                nextKey: otherPending[0].sessionKey,
                                remainingCount: otherPending.count,
                                palette: palette
                            )
                        }
                    } else {
                        SessionActionBar(
                            session: session,
                            palette: palette,
                            postItOpen: steerSheetMode != nil,
                            showHandoff: model.showHandoffPrompts && !session.isCustomRun,
                            onPrimaryAction: {
                                if session.status == .error {
                                    steerSheetMode = .handoff
                                } else if session.isCompletedState || session.status == .idle {
                                    steerSheetMode = session.supportsIdleCliResume ? .replyIdle : .afterStep
                                } else {
                                    steerSheetMode = .noteNow
                                }
                            },
                            onOpenLog: {
                                withAnimation(.easeOut(duration: 0.15)) { selectedTab = .log }
                            },
                            onPin: {
                                model.pinSession(session.sessionKey, pinned: !session.pinned)
                            },
                            onMute: {
                                model.muteSession(session.sessionKey, muted: !session.muted)
                            },
                            onWatchToggle: {
                                model.watchTurn(session.sessionKey, watched: !session.watched)
                            },
                            onRequestHandoff: (model.showHandoffPrompts && !session.isCustomRun) ? {
                                steerSheetMode = .handoff
                            } : nil,
                            onDismiss: {
                                model.dismissEnded(session.sessionKey)
                                onSessionCleared()
                            }
                        )
                    }
                }
                .background(palette.canvas.ignoresSafeArea())
                .sheet(item: $steerSheetMode) { initialMode in
                    UnifiedSteerSheet(
                        session: session,
                        initialMode: initialMode,
                        canSteer: model.hostCapabilities.steeringEnabled && model.hostCapabilities.canSteer,
                        isBusy: model.steeringBusy,
                        inboxEnabled: model.hostCapabilities.inboxEnabled,
                        inboxBusy: model.inboxBusy,
                        showHandoff: model.showHandoffPrompts && !session.isCustomRun,
                        handoffResponse: model.handoffState,
                        handoffBusy: model.handoffBusy,
                        handoffError: model.handoffError,
                        remoteHandoffEnabled: model.hostCapabilities.remoteHandoffEnabled,
                        remoteIdleReplyEnabled: model.hostCapabilities.remoteIdleReplyEnabled,
                        palette: palette,
                        onSendNote: { mode, text in
                            model.enqueueSteering(sessionKey: session.sessionKey, mode: mode, text: text)
                        },
                        onReplyIdleSession: { text in
                            model.replyIdleSession(sessionKey: session.sessionKey, text: text)
                            steerSheetMode = nil
                        },
                        onCancelQueued: {
                            model.cancelSteering(sessionKey: session.sessionKey)
                        },
                        onRequestBrake: { reason in
                            model.requestSafeBrake(sessionKey: session.sessionKey, reason: reason)
                        },
                        onUploadImageData: { data, caption in
                            steerSheetMode = nil
                            onAttachScreenshot(data, session.sessionKey, caption)
                        },
                        onRequestHandoff: { target in
                            model.fetchHandoffInline(sessionKey: session.sessionKey, targetAgent: target)
                        },
                        onLaunchPlanMode: { target in
                            model.launchRemotePlanHandoff(sessionKey: session.sessionKey, targetAgent: target)
                        },
                        onClose: {
                            steerSheetMode = nil
                        }
                    )
                    .presentationDetents([.medium, .large])
                    .presentationDragIndicator(.visible)
                    .presentationCornerRadius(24)
                }
                .onAppear {
                    model.markOutcomeSeen(session)
                }
                .onChange(of: session.lastEventAtMs) { _, _ in
                    model.markOutcomeSeen(session)
                }
                .onChange(of: deepLinkNonce) { _, _ in
                    selectedTab = .now
                    dismissedHandledGateId = nil
                }
                .navigationDestination(item: $previewTargetPath) { rawPath in
                    FilePreviewSheet(
                        sessionKey: sessionKey,
                        rawPath: rawPath,
                        embeddedInNavigationStack: true
                    ) { path, mode in
                        await model.fetchFilePreview(sessionKey: sessionKey, path: path, mode: mode)
                    }
                    .id(rawPath)
                }
            } else {
                VStack(spacing: 12) {
                    ProgressView().tint(palette.antigravity)
                    Text(L10n.emptySyncingTitle)
                        .herdallText(.bodySmall, weight: .medium)
                        .foregroundStyle(palette.textSecondary)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(palette.canvas.ignoresSafeArea())
            }
        }
        .navigationBarTitleDisplayMode(.inline)
        .task(id: sessionKey) {
            model.openSessionDetail(sessionKey)
        }
        .onDisappear {
            model.closeSessionDetail()
        }
    }

    // MARK: - Compact 2-Line Header

    private func compactHeader(session: SessionSnapshot, statusTone: Color, palette: HerdallPalette) -> some View {
        let statusPill = HStack(spacing: 4) {
            InstrumentStatusIcon(
                status: session.status,
                isCompleted: session.isCompletedState,
                color: statusTone,
                size: 10
            )
            Text(session.stagePhaseLabel)
                .herdallText(.label, weight: .bold, design: .monospaced)
                .foregroundStyle(statusTone)
        }
        .padding(.horizontal, 7)
        .padding(.vertical, 3)
        .background(statusTone.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
        .fixedSize()

        return VStack(alignment: .leading, spacing: 4) {
            if dynamicTypeSize.isAccessibilitySize {
                Text(session.displayTitle)
                    .herdallText(.headline, weight: .bold)
                    .foregroundStyle(palette.textPrimary)
                    .lineLimit(2)
                    .frame(maxWidth: .infinity, alignment: .leading)

                StageSubtitleRow(session: session, palette: palette, glyphSize: 13, fontSize: 12.5)

                HStack(spacing: 8) {
                    statusPill
                    ApprovalPosturePill(session: session, palette: palette)
                    Spacer(minLength: 0)
                }
                .dynamicTypeSize(...DynamicTypeSize.accessibility2)
                .padding(.top, 2)
            } else {
                HStack(alignment: .center, spacing: 8) {
                    Text(session.displayTitle)
                        .herdallText(.headline, weight: .bold)
                        .foregroundStyle(palette.textPrimary)
                        .lineLimit(1)
                        .frame(maxWidth: .infinity, alignment: .leading)

                    statusPill
                }

                HStack(spacing: 8) {
                    StageSubtitleRow(session: session, palette: palette, glyphSize: 13, fontSize: 12.5)
                    Spacer(minLength: 4)
                    ApprovalPosturePill(session: session, palette: palette)
                }
            }

            if let pullRequest = session.visiblePullRequest {
                PullRequestChip(pullRequest: pullRequest, palette: palette)
                    .padding(.top, 2)
            }
        }
        .padding(.horizontal, 16)
        .padding(.top, 8)
        .padding(.bottom, 10)
    }

    // MARK: - 3-Segment Tab Bar (Now / Outcome / Log)

    private func workspaceTabBar(palette: HerdallPalette) -> some View {
        HStack(spacing: 0) {
            tabButton(.now, title: L10n.detailTabNow, palette: palette)
            tabButton(.outcome, title: L10n.detailTabOutcome, palette: palette)
            tabButton(.log, title: L10n.detailTabLog, palette: palette)
        }
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
        .padding(.horizontal, 12)
        .background(palette.canvas)
    }

    private func tabButton(_ tab: WorkspaceTab, title: String, palette: HerdallPalette) -> some View {
        let isSelected = selectedTab == tab
        return Button {
            HerdallHaptics.tick()
            withAnimation(.easeOut(duration: 0.15)) {
                selectedTab = tab
            }
        } label: {
            VStack(spacing: 0) {
                Text(title)
                    .herdallText(.bodySmall, weight: isSelected ? .bold : .semibold)
                    .lineLimit(1)
                    .minimumScaleFactor(0.85)
                    .foregroundStyle(isSelected ? palette.textPrimary : palette.textMuted)
                    .frame(maxWidth: .infinity, minHeight: 42)
                Rectangle()
                    .fill(isSelected ? palette.antigravity : Color.clear)
                    .frame(height: 2.5)
                    .padding(.horizontal, 12)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(isSelected ? [.isSelected] : [])
    }

    // MARK: - State-Adaptive "Now" Content

    private func nowTabContent(
        session: SessionSnapshot,
        mission: MissionControlUiState,
        approvalHostName: String,
        statusTone: Color,
        palette: HerdallPalette
    ) -> some View {
        let nowMs = Int64(Date().timeIntervalSince1970 * 1000)
        let milestones = model.detailState?.session.sessionKey == session.sessionKey
            ? (model.detailState?.milestones ?? [])
            : []
        return ScrollView(.vertical, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 12) {
                if !session.advisories.isEmpty {
                    InstrumentAdvisoryBanner(
                        advisories: session.advisories,
                        palette: palette,
                        onSelectRelated: onNavigateToSession,
                        onRequestHandoff: session.isCustomRun ? nil : { target in
                            model.openHandoff(sessionKey: session.sessionKey, targetAgent: target)
                        },
                        onRequestBrake: (session.status == .running && !session.brakePending && model.hostCapabilities.steeringEnabled && model.hostCapabilities.canSteer) ? {
                            model.requestSafeBrake(sessionKey: session.sessionKey)
                        } : nil
                    )
                }

                SessionApprovalNoticeBand(session: session, hostName: approvalHostName, palette: palette)

                if let targetGateId = focusGateId,
                   !targetGateId.isEmpty,
                   dismissedHandledGateId != targetGateId,
                   session.waiting?.gate?.gateId != targetGateId
                {
                    HStack(alignment: .center, spacing: 10) {
                        Text(L10n.decisionAlreadyHandled)
                            .herdallText(.bodySmall)
                            .foregroundStyle(palette.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        Button(L10n.commonDismiss) {
                            HerdallHaptics.tick()
                            dismissedHandledGateId = targetGateId
                        }
                        .herdallText(.label, weight: .semibold)
                        .foregroundStyle(palette.antigravity)
                        .frame(minHeight: 44)
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 8)
                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .strokeBorder(palette.hairline, lineWidth: 1)
                    )
                    .padding(.horizontal, 16)
                }

                if session.status == .waitingInput {
                    waitingBody(session: session, approvalHostName: approvalHostName, palette: palette)
                } else if session.status == .error {
                    errorBody(session: session, milestones: milestones, palette: palette)
                } else if session.isCompletedState || session.status == .idle {
                    completedBody(session: session, mission: mission, milestones: milestones, nowMs: nowMs, palette: palette)
                } else {
                    runningBody(session: session, mission: mission, milestones: milestones, nowMs: nowMs, statusTone: statusTone, palette: palette)
                }

                let activeRules = session.visibleAllowRules(nowMs: nowMs)
                if !activeRules.isEmpty {
                    SessionAllowRulesCard(
                        sessionKey: session.sessionKey,
                        rules: activeRules,
                        nowMs: nowMs,
                        busyKeys: model.ruleRevokeBusyKeys,
                        palette: palette,
                        onRevokeRule: { pattern in
                            model.revokeSessionRule(sessionKey: session.sessionKey, pattern: pattern)
                        },
                        onRevokeAll: {
                            model.revokeSessionRule(sessionKey: session.sessionKey, pattern: nil)
                        }
                    )
                }
            }
            .padding(.top, 12)
            .padding(.bottom, 24)
        }
    }

    @ViewBuilder
    private func waitingBody(session: SessionSnapshot, approvalHostName: String, palette: HerdallPalette) -> some View {
        if model.showApprovalCards, let gate = session.waiting?.gate {
            InstrumentGateCard(
                gate: gate,
                isBusy: model.gateBusyIds.contains(gate.gateId),
                palette: palette,
                hostName: approvalHostName,
                isExtendBusy: model.gateExtendBusyIds.contains(gate.gateId),
                onExtend: { model.extendGate(gate) },
                onDecide: { decision, reason, answers, rememberForSession in
                    model.decideGate(
                        gate,
                        decision: decision,
                        reason: reason,
                        answers: answers,
                        rememberForSession: rememberForSession
                    )
                }
            )
        } else if let waiting = session.waiting, !waiting.questions.isEmpty {
            PassiveQuestionsCard(questions: waiting.questions, palette: palette)
        } else if let waiting = session.waiting, waiting.hasPassiveApprovalDetail {
            PassiveApprovalCard(waiting: waiting, palette: palette)
        } else {
            VStack(alignment: .leading, spacing: 8) {
                Text(HerdallModelsKt.waitingReasonLabel(reason: session.waiting?.reason ?? .unknown))
                    .herdallText(.subheadline, weight: .semibold)
                    .foregroundStyle(palette.waiting)
                Text(session.stageCaptionLine)
                    .herdallText(.body)
                    .foregroundStyle(palette.textSecondary)
            }
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder(palette.waiting.opacity(0.35), lineWidth: 1)
            )
            .padding(.horizontal, 16)
        }
    }

    @ViewBuilder
    private func runningBody(
        session: SessionSnapshot,
        mission: MissionControlUiState,
        milestones: [Milestone],
        nowMs: Int64,
        statusTone: Color,
        palette: HerdallPalette
    ) -> some View {
        liveActivityCard(session: session, statusTone: statusTone, palette: palette)

        sessionGoalCard(session: session, palette: palette)

        if !session.planSteps.isEmpty {
            InstrumentStepsBlock(
                session: session,
                palette: palette,
                isGateFocusMode: false,
                hasSubagents: !session.activeSubagents.isEmpty
            )
            .padding(.vertical, 6)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder(palette.hairline, lineWidth: 1)
            )
            .padding(.horizontal, 16)
        }

        if !session.activeSubagents.isEmpty {
            InstrumentSubagentsBlock(
                subagents: session.activeSubagents,
                palette: palette,
                maxVisible: 5,
                onTapOverflow: { selectedTab = .log },
                sessionKey: session.sessionKey,
                autoCollapseInGateFocus: false
            )
            .padding(.vertical, 6)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder(palette.hairline, lineWidth: 1)
            )
            .padding(.horizontal, 16)
        }

        if model.showRunway && session.hasRunwayContent(quotas: mission.quotas, nowMs: nowMs) {
            InstrumentRunwayBar(
                session: session,
                quotas: mission.quotas,
                palette: palette,
                showHandoffNudge: model.showHandoffPrompts,
                onRequestHandoff: model.showHandoffPrompts ? { target in
                    model.openHandoff(sessionKey: session.sessionKey, targetAgent: target)
                } : nil
            )
        }

        recentActivityCard(session: session, milestones: milestones, palette: palette)
        touchedFilesCard(session: session, palette: palette)
    }

    @ViewBuilder
    private func completedBody(
        session: SessionSnapshot,
        mission: MissionControlUiState,
        milestones: [Milestone],
        nowMs: Int64,
        palette: HerdallPalette
    ) -> some View {
        let outcomeMarkdown = session.lastOutcomeDetail?.trimmingCharacters(in: .whitespacesAndNewlines)
        let outcomePreview = session.lastOutcomePreview?.trimmingCharacters(in: .whitespacesAndNewlines)
        if let md = outcomeMarkdown, !md.isEmpty {
            InstrumentOutcomeCard(
                markdown: md,
                preview: outcomePreview,
                closingQuestion: session.outcomeClosingQuestion,
                hasRichStructure: session.outcomeHasRichStructure,
                palette: palette
            )
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder(palette.hairline, lineWidth: 1)
            )
            .padding(.horizontal, 16)
        } else if let prev = outcomePreview, !prev.isEmpty {
            InstrumentOutcomeCard(
                markdown: prev,
                preview: prev,
                closingQuestion: session.outcomeClosingQuestion,
                hasRichStructure: false,
                palette: palette
            )
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder(palette.hairline, lineWidth: 1)
            )
            .padding(.horizontal, 16)
        } else {
            Text(session.stageCaptionLine)
                .herdallText(.body)
                .foregroundStyle(palette.textSecondary)
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 14, style: .continuous)
                        .strokeBorder(palette.hairline, lineWidth: 1)
                )
                .padding(.horizontal, 16)
        }

        if model.showRunway && session.hasRunwayContent(quotas: mission.quotas, nowMs: nowMs) {
            InstrumentRunwayBar(
                session: session,
                quotas: mission.quotas,
                palette: palette,
                showHandoffNudge: model.showHandoffPrompts,
                onRequestHandoff: model.showHandoffPrompts ? { target in
                    model.openHandoff(sessionKey: session.sessionKey, targetAgent: target)
                } : nil
            )
        }

        recentActivityCard(session: session, milestones: milestones, palette: palette)
        touchedFilesCard(session: session, palette: palette)
    }

    @ViewBuilder
    private func errorBody(session: SessionSnapshot, milestones: [Milestone], palette: HerdallPalette) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .herdallText(.bodySmall, weight: .bold)
                    .foregroundStyle(palette.error)
                Text(L10n.notifVerbError)
                    .herdallText(.subheadline, weight: .bold)
                    .foregroundStyle(palette.error)
            }
            Text(session.lastError?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty == false
                 ? (session.lastError ?? "")
                 : session.stageCaptionLine)
                .herdallText(.body)
                .foregroundStyle(palette.textPrimary)
                .lineSpacing(3)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(palette.error.opacity(0.09), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .strokeBorder(palette.error.opacity(0.32), lineWidth: 1)
        )
        .padding(.horizontal, 16)

        if let md = session.lastOutcomeDetail?.trimmingCharacters(in: .whitespacesAndNewlines), !md.isEmpty {
            InstrumentOutcomeCard(
                markdown: md,
                preview: session.lastOutcomePreview,
                closingQuestion: session.outcomeClosingQuestion,
                hasRichStructure: session.outcomeHasRichStructure,
                palette: palette
            )
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder(palette.hairline, lineWidth: 1)
            )
            .padding(.horizontal, 16)
        } else if let prev = session.lastOutcomePreview?.trimmingCharacters(in: .whitespacesAndNewlines), !prev.isEmpty {
            InstrumentOutcomeCard(
                markdown: prev,
                preview: prev,
                closingQuestion: session.outcomeClosingQuestion,
                hasRichStructure: false,
                palette: palette
            )
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder(palette.hairline, lineWidth: 1)
            )
            .padding(.horizontal, 16)
        }

        recentActivityCard(session: session, milestones: milestones, palette: palette)
    }

    // MARK: - Live Real-Data Workspace Cards

    private func liveActivityCard(
        session: SessionSnapshot,
        statusTone: Color,
        palette: HerdallPalette
    ) -> some View {
        let caption = session.stageCaptionLine
        let activeToolSummary: String? = {
            guard let tool = session.activeTools.first else { return nil }
            let raw = (tool.targetSummary?.isEmpty == false ? tool.targetSummary : nil) ?? tool.name
            return raw.caseInsensitiveCompare(caption) == .orderedSame ? nil : raw
        }()
        let ageTs = session.statusChangedAtMs > 0 ? session.statusChangedAtMs : session.lastEventAtMs
        let stats = session.digest?.stats
        let lineTotals = session.lineTotals
        let statParts: [String] = {
            var parts: [String] = []
            if let s = stats {
                if s.edits > 0 { parts.append(L10n.workspaceStatEdits(Int(s.edits))) }
                if s.reads > 0 { parts.append(L10n.workspaceStatReads(Int(s.reads))) }
                if s.commands > 0 { parts.append(L10n.workspaceStatCmds(Int(s.commands))) }
            }
            return parts
        }()
        let hasLineTotals = (lineTotals?.added ?? 0) > 0 || (lineTotals?.removed ?? 0) > 0

        return VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .top, spacing: 8) {
                PulsingStatusDot(color: statusTone, shouldPulse: true, size: 8)
                    .padding(.top, 5)
                Text(caption)
                    .herdallText(.body, weight: .semibold)
                    .foregroundStyle(palette.textPrimary)
                    .lineSpacing(2.5)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if ageTs > 0 {
                    RelativeAgeText(timestampMs: ageTs)
                        .herdallText(.caption, weight: .medium, design: .monospaced)
                        .monospacedDigit()
                        .foregroundStyle(palette.textMuted)
                        .fixedSize()
                }
            }

            if let activeToolSummary {
                Text(activeToolSummary)
                    .herdallText(.code)
                    .foregroundStyle(palette.textSecondary)
                    .lineLimit(2)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 7)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
            }

            if !statParts.isEmpty || hasLineTotals {
                HStack(spacing: 8) {
                    if !statParts.isEmpty {
                        Text(statParts.joined(separator: " · "))
                            .herdallText(.caption, weight: .medium, design: .monospaced)
                            .monospacedDigit()
                            .foregroundStyle(palette.textMuted)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 4)
                    if let lt = lineTotals, hasLineTotals {
                        HStack(spacing: 5) {
                            if lt.added > 0 {
                                Text("+\(lt.added)")
                                    .herdallText(.caption, weight: .semibold, design: .monospaced)
                                    .monospacedDigit()
                                    .foregroundStyle(palette.running)
                            }
                            if lt.removed > 0 {
                                Text("-\(lt.removed)")
                                    .herdallText(.caption, weight: .semibold, design: .monospaced)
                                    .monospacedDigit()
                                    .foregroundStyle(palette.error)
                            }
                        }
                        .fixedSize()
                    }
                }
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

    @ViewBuilder
    private func sessionGoalCard(session: SessionSnapshot, palette: HerdallPalette) -> some View {
        let goalText = session.sessionGoalText?.trimmingCharacters(in: .whitespacesAndNewlines)
        let distinctGoal: String? = {
            guard let g = goalText, !g.isEmpty else { return nil }
            return g.caseInsensitiveCompare(session.displayTitle) == .orderedSame ? nil : g
        }()
        let latestReq = session.distinctLatestRequest
        let planPath = session.activePlanPath?.trimmingCharacters(in: .whitespacesAndNewlines)
        let hasPlan = planPath?.isEmpty == false

        if distinctGoal != nil || latestReq != nil || hasPlan {
            VStack(alignment: .leading, spacing: 8) {
                if let distinctGoal {
                    Text(L10n.workspaceSessionGoal)
                        .herdallText(.caption, weight: .semibold)
                        .tracking(0.7)
                        .foregroundStyle(palette.textMuted)
                    Text(distinctGoal)
                        .herdallText(.bodySmall)
                        .foregroundStyle(palette.textPrimary)
                        .lineSpacing(2.5)
                        .lineLimit(3)
                        .fixedSize(horizontal: false, vertical: true)
                }

                if let latestReq {
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(L10n.workspaceLatest)
                            .herdallText(.caption, weight: .semibold)
                            .tracking(0.6)
                            .foregroundStyle(palette.textMuted)
                        Text(latestReq)
                            .herdallText(.bodySmall)
                            .foregroundStyle(palette.textSecondary)
                            .lineLimit(2)
                    }
                }

                if let planPath, !planPath.isEmpty {
                    let planName = HerdallModelsKt.classifyTouchedPath(raw: planPath).fileName
                    Button {
                        HerdallHaptics.tick()
                        if model.filePreviewMode != "off" {
                            previewTargetPath = planPath
                        } else {
                            selectedTab = .log
                        }
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: "doc.text")
                                .herdallText(.caption, weight: .semibold)
                            Text("PLAN · \(planName)")
                                .herdallText(.label, weight: .semibold, design: .monospaced)
                                .lineLimit(1)
                            Spacer(minLength: 4)
                            Image(systemName: "chevron.right")
                                .herdallText(.caption, weight: .semibold)
                                .accessibilityHidden(true)
                        }
                        .foregroundStyle(palette.antigravity)
                        .padding(.horizontal, 10)
                        .frame(minHeight: 38)
                        .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                    }
                    .buttonStyle(InstrumentPressStyle())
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

    @ViewBuilder
    private func recentActivityCard(
        session: SessionSnapshot,
        milestones: [Milestone],
        palette: HerdallPalette
    ) -> some View {
        let recentMilestones = Array(milestones.suffix(4).reversed())
        let trailItems = Array(session.instrumentTrail.prefix(3))
        if !recentMilestones.isEmpty || !trailItems.isEmpty {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Text(L10n.workspaceRecentActivity)
                        .herdallText(.caption, weight: .semibold)
                        .tracking(0.7)
                        .foregroundStyle(palette.textMuted)
                    Spacer()
                    Button {
                        HerdallHaptics.tick()
                        withAnimation(.easeOut(duration: 0.15)) { selectedTab = .log }
                    } label: {
                        HStack(spacing: 3) {
                            Text(L10n.actionLog)
                                .herdallText(.label, weight: .semibold)
                            Image(systemName: "chevron.right")
                                .herdallText(.caption, weight: .bold)
                                .accessibilityHidden(true)
                        }
                        .foregroundStyle(palette.antigravity)
                    }
                    .buttonStyle(.plain)
                }

                if !recentMilestones.isEmpty {
                    VStack(alignment: .leading, spacing: 8) {
                        ForEach(Array(recentMilestones.enumerated()), id: \.offset) { _, m in
                            HStack(alignment: .top, spacing: 8) {
                                Circle()
                                    .fill(m.ok ? palette.running : palette.error)
                                    .frame(width: 6, height: 6)
                                    .padding(.top, 6)
                                VStack(alignment: .leading, spacing: 2) {
                                    HStack(spacing: 6) {
                                        Text(m.title)
                                            .herdallText(.bodySmall, weight: .medium)
                                            .foregroundStyle(palette.textPrimary)
                                            .lineLimit(1)
                                        if m.count > 1 {
                                            Text("×\(m.count)")
                                                .herdallText(.caption, weight: .semibold, design: .monospaced)
                                                .foregroundStyle(palette.textMuted)
                                        }
                                    }
                                    if let detail = m.detail?.trimmingCharacters(in: .whitespacesAndNewlines), !detail.isEmpty {
                                        Text(detail)
                                            .herdallText(.caption)
                                            .foregroundStyle(palette.textSecondary)
                                            .lineLimit(1)
                                    }
                                }
                                .frame(maxWidth: .infinity, alignment: .leading)
                                if m.endedAtMs > 0 {
                                    RelativeAgeText(timestampMs: m.endedAtMs)
                                        .herdallText(.caption, design: .monospaced)
                                        .monospacedDigit()
                                        .foregroundStyle(palette.textMuted)
                                        .fixedSize()
                                }
                            }
                        }
                    }
                } else {
                    VStack(alignment: .leading, spacing: 7) {
                        ForEach(Array(trailItems.enumerated()), id: \.offset) { _, item in
                            HStack(alignment: .firstTextBaseline, spacing: 8) {
                                Text(item.tag)
                                    .herdallText(.caption, weight: .bold, design: .monospaced)
                                    .foregroundStyle(item.isAlert ? palette.error : palette.textMuted)
                                    .frame(width: 38, alignment: .leading)
                                Text(item.title)
                                    .herdallText(.bodySmall, weight: .medium)
                                    .foregroundStyle(palette.textPrimary)
                                    .lineLimit(2)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                            }
                        }
                    }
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

    @ViewBuilder
    private func touchedFilesCard(session: SessionSnapshot, palette: HerdallPalette) -> some View {
        let recentFiles = Array(session.filesTouched.suffix(4).reversed())
        if !recentFiles.isEmpty {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 6) {
                    Text(L10n.detailSubtabFiles.uppercased())
                        .herdallText(.caption, weight: .semibold)
                        .tracking(0.7)
                        .foregroundStyle(palette.textMuted)
                    Text("\(session.filesTouched.count)")
                        .herdallText(.counter, weight: .bold)
                        .monospacedDigit()
                        .foregroundStyle(palette.textPrimary)
                        .padding(.horizontal, 7)
                        .padding(.vertical, 2)
                        .background(palette.surfaceElevated, in: Capsule())
                    Spacer()
                    Button {
                        HerdallHaptics.tick()
                        withAnimation(.easeOut(duration: 0.15)) { selectedTab = .log }
                    } label: {
                        HStack(spacing: 3) {
                            Text(L10n.actionLog)
                                .herdallText(.label, weight: .semibold)
                            Image(systemName: "chevron.right")
                                .herdallText(.caption, weight: .bold)
                                .accessibilityHidden(true)
                        }
                        .foregroundStyle(palette.antigravity)
                    }
                    .buttonStyle(.plain)
                }

                VStack(spacing: 6) {
                    ForEach(Array(recentFiles.enumerated()), id: \.offset) { _, rawPath in
                        let classified = HerdallModelsKt.classifyTouchedPath(raw: rawPath)
                        let delta = session.fileDeltas[rawPath]
                        Button {
                            HerdallHaptics.tick()
                            if model.filePreviewMode != "off" {
                                previewTargetPath = rawPath
                            } else {
                                withAnimation(.easeOut(duration: 0.15)) { selectedTab = .log }
                            }
                        } label: {
                            HStack(spacing: 8) {
                                Image(systemName: "doc.text")
                                    .herdallText(.caption, weight: .medium)
                                    .foregroundStyle(palette.textMuted)
                                Text(classified.fileName)
                                    .herdallText(.code, weight: .medium)
                                    .foregroundStyle(palette.textPrimary)
                                    .lineLimit(1)
                                    .truncationMode(.middle)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                if let delta, (delta.added > 0 || delta.removed > 0) {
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
                                    .fixedSize()
                                }
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 8)
                            .background(palette.inset, in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                        }
                        .buttonStyle(.plain)
                    }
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

    // MARK: - Outcome Tab

    private func outcomeTabContent(session: SessionSnapshot, palette: HerdallPalette) -> some View {
        ScrollView(.vertical, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 12) {
                let md = session.lastOutcomeDetail?.trimmingCharacters(in: .whitespacesAndNewlines)
                let prev = session.lastOutcomePreview?.trimmingCharacters(in: .whitespacesAndNewlines)
                if let bodyText = (md?.isEmpty == false ? md : prev), !bodyText.isEmpty {
                    InstrumentOutcomeCard(
                        markdown: bodyText,
                        preview: prev,
                        closingQuestion: session.outcomeClosingQuestion,
                        hasRichStructure: session.outcomeHasRichStructure,
                        palette: palette
                    )
                } else {
                    Text(session.stageCaptionLine)
                        .herdallText(.body)
                        .foregroundStyle(palette.textSecondary)
                        .padding(16)
                }
            }
            .padding(.top, 8)
            .padding(.bottom, 20)
        }
    }

    // MARK: - Sticky Cross-Session Queue Strip

    private func stickyDecisionQueueStrip(nextKey: String, remainingCount: Int, palette: HerdallPalette) -> some View {
        VStack(spacing: 0) {
            hairline(palette)
            HStack(spacing: 10) {
                Button {
                    HerdallHaptics.tick()
                    onNavigateToSession(nextKey)
                } label: {
                    HStack(spacing: 6) {
                        Text(L10n.decisionNextRequest(remainingCount))
                            .herdallText(.bodySmall, weight: .semibold)
                            .lineLimit(1)
                            .minimumScaleFactor(0.85)
                        Image(systemName: "chevron.right")
                            .herdallText(.label, weight: .bold)
                            .accessibilityHidden(true)
                    }
                    .foregroundStyle(palette.antigravity)
                    .padding(.horizontal, 14)
                    .frame(maxWidth: .infinity, minHeight: 44)
                    .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .strokeBorder(palette.antigravity.opacity(0.35), lineWidth: 1)
                    )
                }
                .buttonStyle(InstrumentPressStyle())

                Button {
                    HerdallHaptics.tick()
                    selectedTab = .log
                } label: {
                    Text(L10n.actionLog)
                        .herdallText(.bodySmall, weight: .semibold)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                        .foregroundStyle(palette.textPrimary)
                        .padding(.horizontal, 14)
                        .frame(minHeight: 44)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                        )
                }
                .buttonStyle(InstrumentPressStyle())
                .fixedSize(horizontal: true, vertical: false)
                .layoutPriority(1)
            }
            .dynamicTypeSize(...DynamicTypeSize.accessibility2)
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            .background(palette.canvas)
        }
    }

    private func hairline(_ palette: HerdallPalette) -> some View {
        Rectangle()
            .fill(palette.hairline)
            .frame(height: 1)
    }
}
