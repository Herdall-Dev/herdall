package dev.herdall.android.ui.components.gate

import android.net.Uri
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.herdall.android.R
import dev.herdall.android.ui.components.ApprovalPosturePill
import dev.herdall.android.ui.components.InstrumentAdvisoryBanner
import dev.herdall.android.ui.components.InstrumentGateCard
import dev.herdall.android.ui.components.InstrumentOutcomeCard
import dev.herdall.android.ui.components.InstrumentRunwayBar
import dev.herdall.android.ui.components.InstrumentStatusIcon
import dev.herdall.android.ui.components.InstrumentStepsBlock
import dev.herdall.android.ui.components.InstrumentSubagentsBlock
import dev.herdall.android.ui.components.PassiveApprovalCard
import dev.herdall.android.ui.components.PassiveQuestionsCard
import dev.herdall.android.ui.components.PullRequestChip
import dev.herdall.android.ui.components.PulsingDot
import dev.herdall.android.ui.components.StageSubtitleRow
import dev.herdall.android.ui.components.formatElapsed
import dev.herdall.android.ui.components.rememberNowEpochMs
import dev.herdall.android.ui.components.stage.SessionActionBar
import dev.herdall.android.ui.components.statusColor
import dev.herdall.android.ui.components.steer.SteerSheetMode
import dev.herdall.android.ui.components.steer.UnifiedSteerSheetContent
import dev.herdall.android.ui.screens.SessionDetailSheetContent
import dev.herdall.android.ui.theme.HerdallTextRoles
import dev.herdall.android.ui.theme.LocalHerdallPalette
import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.a2ui.SessionDetailUiState
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.FilePreviewResponse
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.HandoffResponse
import dev.herdall.shared.model.Milestone
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.SteeringMode
import dev.herdall.shared.model.WaitReason
import dev.herdall.shared.model.classifyTouchedPath
import dev.herdall.shared.model.waitingReasonLabel

private enum class WorkspaceTab {
    NOW,
    OUTCOME,
    LOG,
}

/**
 * Phase 2 full-screen shared Decision & Session Detail surface (C2, C6, F03).
 * Replaces the duplicate ModalBottomSheet detail path in MissionControlScreen.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SessionWorkspaceScreen(
    sessionKey: String,
    focusGateId: String? = null,
    mission: MissionControlUiState,
    detail: SessionDetailUiState?,
    approvalHostName: String,
    showRunwayPref: Boolean,
    showApprovalCardsPref: Boolean,
    showHandoffPromptsPref: Boolean,
    gateBusyIds: Set<String>,
    gateExtendBusyIds: Set<String>,
    ruleRevokeBusyKeys: Set<String> = emptySet(),
    canSteer: Boolean,
    steeringBusy: Boolean,
    inboxEnabled: Boolean,
    inboxBusy: Boolean,
    handoffState: HandoffResponse? = null,
    handoffBusy: Boolean = false,
    handoffError: String? = null,
    remoteHandoffEnabled: Boolean = false,
    remoteIdleReplyEnabled: Boolean = false,
    filePreviewMode: String?,
    onBack: () -> Unit,
    onNavigateToSession: (String) -> Unit,
    onMarkOutcomeSeen: (SessionSnapshot) -> Unit,
    onOpenSessionDetail: (String) -> Unit,
    onCloseSessionDetail: () -> Unit,
    onPinToggle: (String, Boolean) -> Unit,
    onMuteToggle: (String, Boolean) -> Unit,
    onWatchToggle: (String, Boolean) -> Unit,
    onDismiss: (String) -> Unit,
    onDecideGate: (String, String, GateDecision, String?, Map<String, String>?, Boolean) -> Unit,
    onExtendGate: (String, String) -> Unit,
    onRevokeSessionRule: (String, String?) -> Unit = { _, _ -> },
    onRequestHandoff: (String?, AgentKind?) -> Unit,
    onFetchHandoffInline: (String?, AgentKind?) -> Unit = onRequestHandoff,
    onLaunchPlanHandoff: (String, AgentKind) -> Unit = { _, _ -> },
    onEnqueueSteering: (String, SteeringMode, String) -> Unit,
    onReplyIdleSession: (String, String) -> Unit = { _, _ -> },
    onCancelSteering: (String) -> Unit,
    onRequestSafeBrake: (String, String?) -> Unit,
    onUploadInboxUri: (String, Uri, String?) -> Unit,
    onOpenFilePreview: ((String, String) -> Unit)? = null,
    onFetchFilePreview: (suspend (String, String, String) -> FilePreviewResponse)?,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    val nowMs = rememberNowEpochMs()
    val activeDetail = detail?.takeIf { it.session.sessionKey == sessionKey }
    val session = activeDetail?.session ?: mission.sessions[sessionKey]

    var selectedTab by remember(sessionKey) { mutableStateOf(WorkspaceTab.NOW) }
    var steerSheetMode by remember(sessionKey) { mutableStateOf<SteerSheetMode?>(null) }
    var dismissedHandledGateId by remember(sessionKey, focusGateId) { mutableStateOf<String?>(null) }

    LaunchedEffect(focusGateId) {
        if (!focusGateId.isNullOrBlank()) {
            selectedTab = WorkspaceTab.NOW
        }
    }

    LaunchedEffect(sessionKey) {
        onOpenSessionDetail(sessionKey)
    }
    DisposableEffect(sessionKey) {
        onDispose { onCloseSessionDetail() }
    }
    LaunchedEffect(session?.sessionKey, session?.lastEventAtMs) {
        if (session != null) {
            onMarkOutcomeSeen(session)
        }
    }

    val statusTone = if (session != null) {
        if (session.isCompletedState) palette.running else statusColor(session.status, palette)
    } else {
        palette.textMuted
    }
    val otherPending = remember(mission, sessionKey) {
        mission.pendingDecisionSessions.filter { it.sessionKey != sessionKey }
    }

    Scaffold(
        containerColor = palette.canvas,
        topBar = {
            Column(modifier = Modifier.background(palette.canvas)) {
                TopAppBar(
                    colors = TopAppBarDefaults.topAppBarColors(
                        containerColor = palette.canvas,
                        titleContentColor = palette.textPrimary,
                    ),
                    navigationIcon = {
                        IconButton(onClick = onBack) {
                            Icon(
                                imageVector = Icons.AutoMirrored.Outlined.ArrowBack,
                                contentDescription = stringResource(R.string.common_close),
                                tint = palette.textPrimary,
                            )
                        }
                    },
                    title = {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(
                                text = session?.displayTitle ?: stringResource(R.string.empty_syncing_title),
                                style = HerdallTextRoles.headline,
                                color = palette.textPrimary,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f, fill = false),
                            )
                            if (session != null) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                                    modifier = Modifier
                                        .clip(RoundedCornerShape(6.dp))
                                        .background(statusTone.copy(alpha = palette.pillTintAlpha))
                                        .padding(horizontal = 7.dp, vertical = 3.dp),
                                ) {
                                    InstrumentStatusIcon(
                                        status = session.status,
                                        isCompleted = session.isCompletedState,
                                        color = statusTone,
                                        size = 10.dp,
                                    )
                                    Text(
                                        text = session.stagePhaseLabel,
                                        style = HerdallTextRoles.label,
                                        fontWeight = FontWeight.Bold,
                                        fontFamily = FontFamily.Monospace,
                                        color = statusTone,
                                    )
                                }
                            }
                        }
                    },
                )

                if (session != null) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp)
                            .padding(bottom = 8.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            StageSubtitleRow(
                                session = session,
                                glyphSize = 13.dp,
                                fontSize = 12.5.sp,
                                modifier = Modifier.weight(1f, fill = false),
                            )
                            ApprovalPosturePill(session = session)
                        }
                        session.visiblePullRequest?.let { pr ->
                            PullRequestChip(pullRequest = pr)
                        }
                    }

                    // 3-segment Workspace Tab Bar (Now / Outcome / Log)
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 12.dp),
                    ) {
                        WorkspaceTabItem(
                            title = stringResource(R.string.detail_tab_now),
                            selected = selectedTab == WorkspaceTab.NOW,
                            onClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                selectedTab = WorkspaceTab.NOW
                            },
                            modifier = Modifier.weight(1f),
                        )
                        WorkspaceTabItem(
                            title = stringResource(R.string.detail_tab_outcome),
                            selected = selectedTab == WorkspaceTab.OUTCOME,
                            onClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                selectedTab = WorkspaceTab.OUTCOME
                            },
                            modifier = Modifier.weight(1f),
                        )
                        WorkspaceTabItem(
                            title = stringResource(R.string.detail_tab_log),
                            selected = selectedTab == WorkspaceTab.LOG,
                            onClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                selectedTab = WorkspaceTab.LOG
                            },
                            modifier = Modifier.weight(1f),
                        )
                    }
                    HorizontalDivider(thickness = 1.dp, color = palette.hairline)
                }
            }
        },
        bottomBar = {
            if (session != null) {
                if (session.status == SessionStatus.WAITING_INPUT && selectedTab == WorkspaceTab.NOW) {
                    if (otherPending.isNotEmpty()) {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(palette.canvas)
                                .navigationBarsPadding(),
                        ) {
                            HorizontalDivider(thickness = 1.dp, color = palette.hairline)
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 16.dp, vertical = 8.dp),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                OutlinedButton(
                                    onClick = {
                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        onNavigateToSession(otherPending.first().sessionKey)
                                    },
                                    shape = RoundedCornerShape(10.dp),
                                    border = BorderStroke(1.dp, palette.antigravity.copy(alpha = 0.42f)),
                                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                                    modifier = Modifier
                                        .weight(1f)
                                        .heightIn(min = 48.dp),
                                ) {
                                    Text(
                                        text = stringResource(R.string.decision_next_request, otherPending.size),
                                        style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                                        color = palette.antigravity,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    Spacer(Modifier.width(4.dp))
                                    Icon(
                                        imageVector = Icons.Rounded.ChevronRight,
                                        contentDescription = null,
                                        tint = palette.antigravity,
                                        modifier = Modifier.size(16.dp),
                                    )
                                }
                                OutlinedButton(
                                    onClick = { selectedTab = WorkspaceTab.LOG },
                                    shape = RoundedCornerShape(10.dp),
                                    border = BorderStroke(1.dp, palette.hairlineStrong),
                                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                                    modifier = Modifier.heightIn(min = 48.dp),
                                ) {
                                    Text(
                                        text = stringResource(R.string.action_log),
                                        style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                                        color = palette.textPrimary,
                                    )
                                }
                            }
                        }
                    }
                } else {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .navigationBarsPadding(),
                    ) {
                        SessionActionBar(
                            session = session,
                            postItOpen = steerSheetMode != null,
                            showHandoff = showHandoffPromptsPref && !session.isCustomRun,
                            onPrimaryAction = {
                                steerSheetMode = when {
                                    session.status == SessionStatus.ERROR -> SteerSheetMode.HANDOFF
                                    session.isCompletedState || session.status == SessionStatus.IDLE ->
                                        if (session.supportsIdleCliResume) SteerSheetMode.REPLY_IDLE else SteerSheetMode.AFTER_STEP
                                    else -> SteerSheetMode.NOTE_NOW
                                }
                            },
                            onOpenLog = { selectedTab = WorkspaceTab.LOG },
                            onPin = { onPinToggle(session.sessionKey, !session.pinned) },
                            onMute = { onMuteToggle(session.sessionKey, !session.muted) },
                            onWatchToggle = { onWatchToggle(session.sessionKey, !session.watched) },
                            onRequestHandoff = if (showHandoffPromptsPref && !session.isCustomRun) {
                                { steerSheetMode = SteerSheetMode.HANDOFF }
                            } else {
                                null
                            },
                            onDismiss = {
                                onDismiss(session.sessionKey)
                                onBack()
                            },
                        )
                    }
                }
            }
        },
    ) { innerPadding ->
        if (session == null) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(innerPadding),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = stringResource(R.string.empty_syncing_title),
                    style = HerdallTextRoles.bodySmall,
                    color = palette.textSecondary,
                )
            }
            return@Scaffold
        }

        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .consumeWindowInsets(innerPadding),
        ) {
            when (selectedTab) {
                WorkspaceTab.NOW -> {
                    val milestones = activeDetail?.milestones.orEmpty()
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .verticalScroll(rememberScrollState())
                            .padding(top = 12.dp, bottom = 24.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        if (session.advisories.isNotEmpty()) {
                            InstrumentAdvisoryBanner(
                                advisories = session.advisories,
                                sessionKey = session.sessionKey,
                                onSelectRelated = onNavigateToSession,
                                onRequestHandoff = if (!session.isCustomRun && showHandoffPromptsPref) { target ->
                                    onRequestHandoff(session.sessionKey, target)
                                } else {
                                    null
                                },
                                onRequestBrake = if (session.status == SessionStatus.RUNNING && !session.brakePending && canSteer) {
                                    { onRequestSafeBrake(session.sessionKey, null) }
                                } else {
                                    null
                                },
                            )
                        }

                        if (!focusGateId.isNullOrBlank() &&
                            dismissedHandledGateId != focusGateId &&
                            session.waiting?.gate?.gateId != focusGateId
                        ) {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 16.dp, vertical = 10.dp)
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(palette.surface)
                                    .border(1.dp, palette.hairline, RoundedCornerShape(10.dp))
                                    .padding(horizontal = 12.dp, vertical = 6.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Text(
                                    text = stringResource(R.string.decision_already_handled),
                                    style = HerdallTextRoles.bodySmall,
                                    color = palette.textSecondary,
                                    modifier = Modifier.weight(1f),
                                )
                                TextButton(
                                    onClick = { dismissedHandledGateId = focusGateId },
                                    modifier = Modifier.heightIn(min = 48.dp),
                                ) {
                                    Text(
                                        text = stringResource(R.string.common_dismiss),
                                        style = HerdallTextRoles.label.copy(fontWeight = FontWeight.SemiBold),
                                        color = palette.antigravity,
                                    )
                                }
                            }
                        }

                        when {
                            session.status == SessionStatus.WAITING_INPUT -> {
                                val gate = session.waiting?.gate
                                if (showApprovalCardsPref && gate != null) {
                                    InstrumentGateCard(
                                        gate = gate,
                                        nowMs = nowMs,
                                        isBusy = gate.gateId in gateBusyIds,
                                        hostName = approvalHostName,
                                        isExtendBusy = gate.gateId in gateExtendBusyIds,
                                        onExtend = { onExtendGate(gate.gateId, gate.payloadDigest) },
                                        onDecide = { decision, reason, answers, rememberForSession ->
                                            onDecideGate(
                                                gate.gateId,
                                                gate.payloadDigest,
                                                decision,
                                                reason,
                                                answers,
                                                rememberForSession,
                                            )
                                        },
                                    )
                                } else if (!session.waiting?.questions.isNullOrEmpty()) {
                                    PassiveQuestionsCard(questions = session.waiting!!.questions)
                                } else if (session.waiting?.hasPassiveApprovalDetail == true) {
                                    PassiveApprovalCard(waiting = session.waiting!!)
                                } else {
                                    Column(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(horizontal = 16.dp)
                                            .clip(RoundedCornerShape(14.dp))
                                            .background(palette.surface)
                                            .border(1.dp, palette.waiting.copy(alpha = 0.35f), RoundedCornerShape(14.dp))
                                            .padding(14.dp),
                                        verticalArrangement = Arrangement.spacedBy(6.dp),
                                    ) {
                                        Text(
                                            text = waitingReasonLabel(session.waiting?.reason ?: WaitReason.UNKNOWN),
                                            style = HerdallTextRoles.subheadline,
                                            color = palette.waiting,
                                        )
                                        Text(
                                            text = session.stageCaptionLine,
                                            style = HerdallTextRoles.body,
                                            color = palette.textSecondary,
                                        )
                                    }
                                }
                            }

                            session.status == SessionStatus.ERROR -> {
                                Column(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(horizontal = 16.dp)
                                        .clip(RoundedCornerShape(14.dp))
                                        .background(palette.error.copy(alpha = 0.09f))
                                        .border(1.dp, palette.error.copy(alpha = 0.34f), RoundedCornerShape(14.dp))
                                        .padding(14.dp),
                                    verticalArrangement = Arrangement.spacedBy(6.dp),
                                ) {
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    ) {
                                        Icon(
                                            imageVector = Icons.Rounded.WarningAmber,
                                            contentDescription = null,
                                            tint = palette.error,
                                            modifier = Modifier.size(16.dp),
                                        )
                                        Text(
                                            text = stringResource(R.string.notif_verb_error),
                                            style = HerdallTextRoles.subheadline.copy(fontWeight = FontWeight.Bold),
                                            color = palette.error,
                                        )
                                    }
                                    Text(
                                        text = session.lastError?.takeIf { it.isNotBlank() } ?: session.stageCaptionLine,
                                        style = HerdallTextRoles.body,
                                        color = palette.textPrimary,
                                    )
                                }
                                OutcomeBlockIfPresent(session = session, asCard = true)
                                WorkspaceRecentActivityCard(
                                    session = session,
                                    milestones = milestones,
                                    nowMs = nowMs,
                                    onOpenLog = { selectedTab = WorkspaceTab.LOG },
                                )
                            }

                            session.isCompletedState || session.status == SessionStatus.IDLE -> {
                                OutcomeBlockIfPresent(session = session, fallbackToCaption = true, asCard = true)
                                if (showRunwayPref && session.hasRunwayContent(mission.quotas, nowMs)) {
                                    InstrumentRunwayBar(
                                        session = session,
                                        quotas = mission.quotas,
                                        nowMs = nowMs,
                                        showHandoffNudge = showHandoffPromptsPref,
                                        onRequestHandoff = if (showHandoffPromptsPref) { target ->
                                            onRequestHandoff(session.sessionKey, target)
                                        } else {
                                            null
                                        },
                                    )
                                }
                                WorkspaceGoalCard(
                                    session = session,
                                    filePreviewMode = filePreviewMode,
                                    onOpenFilePreview = onOpenFilePreview,
                                    onOpenLog = { selectedTab = WorkspaceTab.LOG },
                                )
                                WorkspaceRecentActivityCard(
                                    session = session,
                                    milestones = milestones,
                                    nowMs = nowMs,
                                    onOpenLog = { selectedTab = WorkspaceTab.LOG },
                                )
                                WorkspaceTouchedFilesCard(
                                    session = session,
                                    filePreviewMode = filePreviewMode,
                                    onOpenFilePreview = onOpenFilePreview,
                                    onOpenLog = { selectedTab = WorkspaceTab.LOG },
                                )
                            }

                            else -> {
                                WorkspaceLiveActivityCard(
                                    session = session,
                                    statusTone = statusTone,
                                    nowMs = nowMs,
                                )

                                WorkspaceGoalCard(
                                    session = session,
                                    filePreviewMode = filePreviewMode,
                                    onOpenFilePreview = onOpenFilePreview,
                                    onOpenLog = { selectedTab = WorkspaceTab.LOG },
                                )

                                // Real plan_steps only (synthetic FourStepPhaseStrip removed in Phase 2)
                                if (session.planSteps.isNotEmpty()) {
                                    Box(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(horizontal = 16.dp)
                                            .clip(RoundedCornerShape(14.dp))
                                            .background(palette.surface)
                                            .border(1.dp, palette.hairline, RoundedCornerShape(14.dp)),
                                    ) {
                                        InstrumentStepsBlock(
                                            session = session,
                                            isGateFocusMode = false,
                                            hasSubagents = session.activeSubagents.isNotEmpty(),
                                        )
                                    }
                                }

                                if (session.activeSubagents.isNotEmpty()) {
                                    Box(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(horizontal = 16.dp)
                                            .clip(RoundedCornerShape(14.dp))
                                            .background(palette.surface)
                                            .border(1.dp, palette.hairline, RoundedCornerShape(14.dp)),
                                    ) {
                                        InstrumentSubagentsBlock(
                                            subagents = session.activeSubagents,
                                            nowMs = nowMs,
                                            maxVisible = 5,
                                            onTapOverflow = { selectedTab = WorkspaceTab.LOG },
                                            sessionKey = session.sessionKey,
                                            autoCollapseInGateFocus = false,
                                        )
                                    }
                                }

                                if (showRunwayPref && session.hasRunwayContent(mission.quotas, nowMs)) {
                                    InstrumentRunwayBar(
                                        session = session,
                                        quotas = mission.quotas,
                                        nowMs = nowMs,
                                        showHandoffNudge = showHandoffPromptsPref,
                                        onRequestHandoff = if (showHandoffPromptsPref) { target ->
                                            onRequestHandoff(session.sessionKey, target)
                                        } else {
                                            null
                                        },
                                    )
                                }

                                WorkspaceRecentActivityCard(
                                    session = session,
                                    milestones = milestones,
                                    nowMs = nowMs,
                                    onOpenLog = { selectedTab = WorkspaceTab.LOG },
                                )

                                WorkspaceTouchedFilesCard(
                                    session = session,
                                    filePreviewMode = filePreviewMode,
                                    onOpenFilePreview = onOpenFilePreview,
                                    onOpenLog = { selectedTab = WorkspaceTab.LOG },
                                )
                            }
                        }

                        val activeRules = session.visibleAllowRules(nowMs)
                        if (activeRules.isNotEmpty()) {
                            SessionAllowRulesCard(
                                sessionKey = session.sessionKey,
                                rules = activeRules,
                                nowMs = nowMs,
                                busyKeys = ruleRevokeBusyKeys,
                                onRevokeRule = { pattern -> onRevokeSessionRule(session.sessionKey, pattern) },
                                onRevokeAll = { onRevokeSessionRule(session.sessionKey, null) },
                            )
                        }
                    }
                }

                WorkspaceTab.OUTCOME -> {
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .verticalScroll(rememberScrollState())
                            .padding(vertical = 8.dp),
                    ) {
                        OutcomeBlockIfPresent(session = session, fallbackToCaption = true)
                    }
                }

                WorkspaceTab.LOG -> {
                    SessionDetailSheetContent(
                        detail = activeDetail,
                        fallbackSession = session,
                        onPinToggle = onPinToggle,
                        onMuteToggle = onMuteToggle,
                        onDismiss = { key ->
                            onDismiss(key)
                            onBack()
                        },
                        embeddedInWorkspace = true,
                        filePreviewMode = filePreviewMode,
                        onOpenFilePreview = onOpenFilePreview,
                        onFetchFilePreview = onFetchFilePreview,
                        modifier = Modifier.fillMaxSize(),
                    )
                }
            }
        }

        val initialSteerMode = steerSheetMode
        if (initialSteerMode != null) {
            val steerSheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
            ModalBottomSheet(
                onDismissRequest = { steerSheetMode = null },
                sheetState = steerSheetState,
                shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp),
                containerColor = palette.canvas,
                contentColor = palette.textPrimary,
                dragHandle = { BottomSheetDefaults.DragHandle(color = palette.textMuted.copy(alpha = 0.45f)) },
            ) {
                UnifiedSteerSheetContent(
                    session = session,
                    initialMode = initialSteerMode,
                    canSteer = canSteer,
                    isBusy = steeringBusy,
                    inboxEnabled = inboxEnabled,
                    inboxBusy = inboxBusy,
                    showHandoff = showHandoffPromptsPref && !session.isCustomRun,
                    handoffResponse = handoffState,
                    handoffBusy = handoffBusy,
                    handoffError = handoffError,
                    remoteHandoffEnabled = remoteHandoffEnabled,
                    remoteIdleReplyEnabled = remoteIdleReplyEnabled,
                    onSendNote = { mode, text -> onEnqueueSteering(session.sessionKey, mode, text) },
                    onReplyIdleSession = { text ->
                        onReplyIdleSession(session.sessionKey, text)
                        steerSheetMode = null
                    },
                    onCancelQueued = { onCancelSteering(session.sessionKey) },
                    onRequestBrake = { reason -> onRequestSafeBrake(session.sessionKey, reason) },
                    onUploadImageUri = { uri, caption ->
                        steerSheetMode = null
                        onUploadInboxUri(session.sessionKey, uri, caption)
                    },
                    onRequestHandoff = { target -> onFetchHandoffInline(session.sessionKey, target) },
                    onLaunchPlanMode = { target -> onLaunchPlanHandoff(session.sessionKey, target) },
                    onClose = { steerSheetMode = null },
                )
            }
        }
    }
}

@Composable
private fun OutcomeBlockIfPresent(
    session: SessionSnapshot,
    fallbackToCaption: Boolean = false,
    asCard: Boolean = false,
) {
    val palette = LocalHerdallPalette.current
    val md = session.lastOutcomeDetail?.trim()?.takeIf { it.isNotEmpty() }
    val prev = session.lastOutcomePreview?.trim()?.takeIf { it.isNotEmpty() }
    val cardModifier = if (asCard) {
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(palette.surface)
            .border(1.dp, palette.hairline, RoundedCornerShape(14.dp))
    } else {
        Modifier.fillMaxWidth()
    }
    when {
        md != null -> Box(modifier = cardModifier) {
            InstrumentOutcomeCard(
                markdown = md,
                preview = prev,
                closingQuestion = session.outcomeClosingQuestion,
                hasRichStructure = session.outcomeHasRichStructure,
            )
        }
        prev != null -> Box(modifier = cardModifier) {
            InstrumentOutcomeCard(
                markdown = prev,
                preview = prev,
                closingQuestion = session.outcomeClosingQuestion,
                hasRichStructure = false,
            )
        }
        fallbackToCaption -> Box(modifier = cardModifier) {
            Text(
                text = session.stageCaptionLine,
                style = HerdallTextRoles.body,
                color = palette.textSecondary,
                modifier = Modifier.padding(14.dp),
            )
        }
    }
}

@Composable
private fun WorkspaceLiveActivityCard(
    session: SessionSnapshot,
    statusTone: androidx.compose.ui.graphics.Color,
    nowMs: Long,
) {
    val palette = LocalHerdallPalette.current
    val caption = session.stageCaptionLine
    val activeToolSummary = session.activeTools.firstOrNull()?.let { tool ->
        val raw = tool.targetSummary?.takeIf { it.isNotBlank() } ?: tool.name
        if (raw.equals(caption, ignoreCase = true)) null else raw
    }
    val ageTs = if (session.statusChangedAtMs > 0L) session.statusChangedAtMs else session.lastEventAtMs
    val stats = session.digest?.stats
    val statParts = buildList {
        if (stats != null) {
            if (stats.edits > 0) add(stringResource(R.string.workspace_stat_edits, stats.edits))
            if (stats.reads > 0) add(stringResource(R.string.workspace_stat_reads, stats.reads))
            if (stats.commands > 0) add(stringResource(R.string.workspace_stat_cmds, stats.commands))
        }
    }
    val lineTotals = session.lineTotals
    val hasLineTotals = (lineTotals?.added ?: 0) > 0 || (lineTotals?.removed ?: 0) > 0

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(palette.surface)
            .border(1.dp, palette.hairline, RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.Top,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(modifier = Modifier.padding(top = 6.dp)) {
                PulsingDot(color = statusTone, active = true, size = 8.dp)
            }
            Text(
                text = caption,
                style = HerdallTextRoles.body.copy(fontWeight = FontWeight.SemiBold),
                color = palette.textPrimary,
                modifier = Modifier.weight(1f),
            )
            if (ageTs > 0L) {
                Text(
                    text = formatElapsed(ageTs, nowMs),
                    style = HerdallTextRoles.caption.copy(
                        fontFamily = FontFamily.Monospace,
                        fontFeatureSettings = "tnum",
                    ),
                    color = palette.textMuted,
                    maxLines = 1,
                    softWrap = false,
                )
            }
        }

        if (activeToolSummary != null) {
            Text(
                text = activeToolSummary,
                style = HerdallTextRoles.code,
                color = palette.textSecondary,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(8.dp))
                    .background(palette.inset)
                    .padding(horizontal = 10.dp, vertical = 7.dp),
            )
        }

        if (statParts.isNotEmpty() || hasLineTotals) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (statParts.isNotEmpty()) {
                    Text(
                        text = statParts.joinToString(" · "),
                        style = HerdallTextRoles.caption.copy(
                            fontFamily = FontFamily.Monospace,
                            fontFeatureSettings = "tnum",
                        ),
                        color = palette.textMuted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                } else {
                    Spacer(Modifier.weight(1f))
                }
                if (lineTotals != null && hasLineTotals) {
                    Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                        if (lineTotals.added > 0) {
                            Text(
                                text = "+${lineTotals.added}",
                                style = HerdallTextRoles.caption.copy(
                                    fontWeight = FontWeight.SemiBold,
                                    fontFamily = FontFamily.Monospace,
                                    fontFeatureSettings = "tnum",
                                ),
                                color = palette.running,
                            )
                        }
                        if (lineTotals.removed > 0) {
                            Text(
                                text = "-${lineTotals.removed}",
                                style = HerdallTextRoles.caption.copy(
                                    fontWeight = FontWeight.SemiBold,
                                    fontFamily = FontFamily.Monospace,
                                    fontFeatureSettings = "tnum",
                                ),
                                color = palette.error,
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun WorkspaceGoalCard(
    session: SessionSnapshot,
    filePreviewMode: String?,
    onOpenFilePreview: ((String, String) -> Unit)?,
    onOpenLog: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    val distinctGoal = session.sessionGoalText
        ?.trim()
        ?.takeIf { it.isNotEmpty() && !it.equals(session.displayTitle, ignoreCase = true) }
    val latestReq = session.distinctLatestRequest
    val planPath = session.activePlanPath?.trim()?.takeIf { it.isNotEmpty() }

    if (distinctGoal == null && latestReq == null && planPath == null) return

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(palette.surface)
            .border(1.dp, palette.hairline, RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        if (distinctGoal != null) {
            Text(
                text = stringResource(R.string.workspace_session_goal),
                style = HerdallTextRoles.caption.copy(
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 0.7.sp,
                ),
                color = palette.textMuted,
            )
            Text(
                text = distinctGoal,
                style = HerdallTextRoles.bodySmall,
                color = palette.textPrimary,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (latestReq != null) {
            Row(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.Top,
            ) {
                Text(
                    text = stringResource(R.string.workspace_latest),
                    style = HerdallTextRoles.caption.copy(
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = 0.6.sp,
                    ),
                    color = palette.textMuted,
                )
                Text(
                    text = latestReq,
                    style = HerdallTextRoles.bodySmall,
                    color = palette.textSecondary,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
            }
        }
        if (planPath != null) {
            val planName = classifyTouchedPath(planPath).fileName
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 40.dp)
                    .clip(RoundedCornerShape(8.dp))
                    .background(palette.antigravity.copy(alpha = palette.pillTintAlpha))
                    .clickable(role = Role.Button) {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        if (filePreviewMode != "off" && onOpenFilePreview != null) {
                            onOpenFilePreview(session.sessionKey, planPath)
                        } else {
                            onOpenLog()
                        }
                    }
                    .padding(horizontal = 10.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Description,
                    contentDescription = null,
                    tint = palette.antigravity,
                    modifier = Modifier.size(14.dp),
                )
                Text(
                    text = "PLAN · $planName",
                    style = HerdallTextRoles.label.copy(
                        fontWeight = FontWeight.SemiBold,
                        fontFamily = FontFamily.Monospace,
                    ),
                    color = palette.antigravity,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Icon(
                    imageVector = Icons.Rounded.ChevronRight,
                    contentDescription = null,
                    tint = palette.antigravity,
                    modifier = Modifier.size(16.dp),
                )
            }
        }
    }
}

@Composable
private fun WorkspaceRecentActivityCard(
    session: SessionSnapshot,
    milestones: List<Milestone>,
    nowMs: Long,
    onOpenLog: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    val recentMilestones = remember(milestones) { milestones.takeLast(4).reversed() }
    val trailItems = remember(session.instrumentTrail) { session.instrumentTrail.take(3) }

    if (recentMilestones.isEmpty() && trailItems.isEmpty()) return

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(palette.surface)
            .border(1.dp, palette.hairline, RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = stringResource(R.string.workspace_recent_activity),
                style = HerdallTextRoles.caption.copy(
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 0.7.sp,
                ),
                color = palette.textMuted,
            )
            Row(
                modifier = Modifier
                    .clip(RoundedCornerShape(6.dp))
                    .clickable(role = Role.Button) {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        onOpenLog()
                    }
                    .padding(horizontal = 4.dp, vertical = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Text(
                    text = stringResource(R.string.action_log),
                    style = HerdallTextRoles.label.copy(fontWeight = FontWeight.SemiBold),
                    color = palette.antigravity,
                )
                Icon(
                    imageVector = Icons.Rounded.ChevronRight,
                    contentDescription = null,
                    tint = palette.antigravity,
                    modifier = Modifier.size(14.dp),
                )
            }
        }

        if (recentMilestones.isNotEmpty()) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                recentMilestones.forEach { m ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.Top,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .padding(top = 6.dp)
                                .size(6.dp)
                                .clip(CircleShape)
                                .background(if (m.ok) palette.running else palette.error),
                        )
                        Column(
                            modifier = Modifier.weight(1f),
                            verticalArrangement = Arrangement.spacedBy(2.dp),
                        ) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Text(
                                    text = m.title,
                                    style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.Medium),
                                    color = palette.textPrimary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f, fill = false),
                                )
                                if (m.count > 1) {
                                    Text(
                                        text = "×${m.count}",
                                        style = HerdallTextRoles.caption.copy(
                                            fontWeight = FontWeight.SemiBold,
                                            fontFamily = FontFamily.Monospace,
                                        ),
                                        color = palette.textMuted,
                                    )
                                }
                            }
                            val detailText = m.detail?.trim()?.takeIf { it.isNotEmpty() }
                            if (detailText != null) {
                                Text(
                                    text = detailText,
                                    style = HerdallTextRoles.caption,
                                    color = palette.textSecondary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                        if (m.endedAtMs > 0L) {
                            Text(
                                text = formatElapsed(m.endedAtMs, nowMs),
                                style = HerdallTextRoles.caption.copy(
                                    fontFamily = FontFamily.Monospace,
                                    fontFeatureSettings = "tnum",
                                ),
                                color = palette.textMuted,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }
                }
            }
        } else {
            Column(verticalArrangement = Arrangement.spacedBy(7.dp)) {
                trailItems.forEach { item ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.Top,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = item.tag,
                            style = HerdallTextRoles.caption.copy(
                                fontWeight = FontWeight.Bold,
                                fontFamily = FontFamily.Monospace,
                            ),
                            color = if (item.isAlert) palette.error else palette.textMuted,
                            modifier = Modifier.width(38.dp),
                        )
                        Text(
                            text = item.title,
                            style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.Medium),
                            color = palette.textPrimary,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun WorkspaceTouchedFilesCard(
    session: SessionSnapshot,
    filePreviewMode: String?,
    onOpenFilePreview: ((String, String) -> Unit)?,
    onOpenLog: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    val recentFiles = remember(session.filesTouched) { session.filesTouched.takeLast(4).reversed() }
    if (recentFiles.isEmpty()) return

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(palette.surface)
            .border(1.dp, palette.hairline, RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(
                    text = stringResource(R.string.detail_subtab_files).uppercase(),
                    style = HerdallTextRoles.caption.copy(
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = 0.7.sp,
                    ),
                    color = palette.textMuted,
                )
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(999.dp))
                        .background(palette.surfaceElevated)
                        .padding(horizontal = 7.dp, vertical = 2.dp),
                ) {
                    Text(
                        text = session.filesTouched.size.toString(),
                        style = HerdallTextRoles.counter.copy(fontWeight = FontWeight.Bold),
                        color = palette.textPrimary,
                    )
                }
            }
            Row(
                modifier = Modifier
                    .clip(RoundedCornerShape(6.dp))
                    .clickable(role = Role.Button) {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        onOpenLog()
                    }
                    .padding(horizontal = 4.dp, vertical = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Text(
                    text = stringResource(R.string.action_log),
                    style = HerdallTextRoles.label.copy(fontWeight = FontWeight.SemiBold),
                    color = palette.antigravity,
                )
                Icon(
                    imageVector = Icons.Rounded.ChevronRight,
                    contentDescription = null,
                    tint = palette.antigravity,
                    modifier = Modifier.size(14.dp),
                )
            }
        }

        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            recentFiles.forEach { rawPath ->
                val classified = classifyTouchedPath(rawPath)
                val delta = session.fileDeltas[rawPath]
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(9.dp))
                        .background(palette.inset)
                        .clickable(role = Role.Button) {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            if (filePreviewMode != "off" && onOpenFilePreview != null) {
                                onOpenFilePreview(session.sessionKey, rawPath)
                            } else {
                                onOpenLog()
                            }
                        }
                        .padding(horizontal = 10.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Description,
                        contentDescription = null,
                        tint = palette.textMuted,
                        modifier = Modifier.size(14.dp),
                    )
                    Text(
                        text = classified.fileName,
                        style = HerdallTextRoles.code.copy(fontWeight = FontWeight.Medium),
                        color = palette.textPrimary,
                        maxLines = 1,
                        overflow = TextOverflow.MiddleEllipsis,
                        modifier = Modifier.weight(1f),
                    )
                    if (delta != null && (delta.added > 0 || delta.removed > 0)) {
                        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                            if (delta.added > 0) {
                                Text(
                                    text = "+${delta.added}",
                                    style = HerdallTextRoles.caption.copy(
                                        fontWeight = FontWeight.SemiBold,
                                        fontFamily = FontFamily.Monospace,
                                        fontFeatureSettings = "tnum",
                                    ),
                                    color = palette.running,
                                )
                            }
                            if (delta.removed > 0) {
                                Text(
                                    text = "-${delta.removed}",
                                    style = HerdallTextRoles.caption.copy(
                                        fontWeight = FontWeight.SemiBold,
                                        fontFamily = FontFamily.Monospace,
                                        fontFeatureSettings = "tnum",
                                    ),
                                    color = palette.error,
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun WorkspaceTabItem(
    title: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    Column(
        modifier = modifier
            .clickable(role = Role.Tab, onClick = onClick)
            .semantics { this.selected = selected },
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            modifier = Modifier.heightIn(min = 48.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = title,
                style = HerdallTextRoles.bodySmall.copy(
                    fontWeight = if (selected) FontWeight.Bold else FontWeight.SemiBold,
                ),
                color = if (selected) palette.textPrimary else palette.textMuted,
                maxLines = 1,
            )
        }
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp)
                .height(2.5.dp)
                .clip(RoundedCornerShape(2.dp))
                .background(if (selected) palette.antigravity else androidx.compose.ui.graphics.Color.Transparent),
        )
    }
}
