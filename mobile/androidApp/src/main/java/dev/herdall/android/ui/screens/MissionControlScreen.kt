package dev.herdall.android.ui.screens

import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.BarChart
import androidx.compose.material.icons.outlined.Inbox
import androidx.compose.material.icons.outlined.Layers
import androidx.compose.material.icons.rounded.BarChart
import androidx.compose.material.icons.rounded.Inbox
import androidx.compose.material.icons.rounded.Layers
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.herdall.android.NormalizedStroke
import dev.herdall.android.PendingInboxDraft
import dev.herdall.android.R
import dev.herdall.android.ui.components.EmptyIconQuiet
import dev.herdall.android.ui.components.EmptyIconRevoked
import dev.herdall.android.ui.components.EmptyIconSensors
import dev.herdall.android.ui.components.HostFleetSheetContent
import dev.herdall.android.ui.components.InstrumentEmptyStage
import dev.herdall.android.ui.components.InstrumentTopBar
import dev.herdall.android.ui.components.inbox.ActivityTabContent
import dev.herdall.android.ui.components.inbox.DecisionInboxContent
import dev.herdall.android.ui.components.inbox.SessionsTabContent
import dev.herdall.android.ui.components.rememberNowEpochMs
import dev.herdall.android.ui.theme.LocalHerdallPalette
import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.CatchUpDigest
import dev.herdall.shared.model.ConnectionState
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.HandoffResponse
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.hostDisplayName

private enum class RootTab {
    INBOX,
    SESSIONS,
    ACTIVITY,
}

/**
 * Phase 2 platform-native Android shell (C6):
 * Material 3 `Scaffold` + `NavigationBar` (`Inbox`, `Sessions`, `Activity`) navigating directly to
 * full-screen `SessionWorkspaceScreen` via `NavHost`.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MissionControlScreen(
    mission: MissionControlUiState,
    seenOutcomes: Map<String, Long>,
    connection: ConnectionState,
    pairedHostName: String?,
    pairedHosts: List<PairedHostConfig> = emptyList(),
    activeHostId: String? = null,
    onSwitchHost: (String) -> Unit = {},
    onUnpairHost: (String) -> Unit = {},
    discoveredLanHost: String? = null,
    isDemoMode: Boolean = false,
    actionError: String?,
    canRetryActionError: Boolean = false,
    onRetryActionError: () -> Unit = {},
    gateBusyIds: Set<String> = emptySet(),
    showApprovalCardsPref: Boolean = true,
    showHandoffPromptsPref: Boolean = true,
    showFlightLog: Boolean = false,
    showHandoffSheet: Boolean = false,
    handoffState: HandoffResponse? = null,
    handoffBusy: Boolean = false,
    handoffError: String? = null,
    onConsumeShowFlightLog: () -> Unit = {},
    onRequestHandoff: (String?, AgentKind?) -> Unit = { _, _ -> },
    onDismissHandoff: () -> Unit = {},
    onClearError: () -> Unit,
    onOpenPair: () -> Unit,
    onUnpair: () -> Unit,
    onRetry: () -> Unit,
    onEnterDemo: () -> Unit = {},
    onExitDemo: () -> Unit = {},
    onNavigateToSession: (String) -> Unit,
    onMarkOutcomeSeen: (SessionSnapshot) -> Unit,
    onDismissAllErrors: () -> Unit,
    onDecideGate: (String, String, GateDecision, String?, Map<String, String>?, Boolean) -> Unit = { _, _, _, _, _, _ -> },
    canApproveRemote: Boolean = false,
    catchUpDigest: CatchUpDigest? = null,
    inboxEnabled: Boolean = true,
    remoteHandoffEnabled: Boolean = false,
    inboxBusy: Boolean = false,
    inboxNotice: String? = null,
    onDismissCatchUpDigest: () -> Unit = {},
    onClearInboxNotice: () -> Unit = {},
    pendingInboxDraft: PendingInboxDraft? = null,
    onDismissInboxDraft: () -> Unit = {},
    onSendAnnotatedInboxDraft: (String, List<NormalizedStroke>, String?) -> Unit = { _, _, _ -> },
    onLaunchPlanHandoff: (String, AgentKind) -> Unit = { _, _ -> },
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    val nowMs = rememberNowEpochMs()
    val snackbarHostState = remember { SnackbarHostState() }

    var selectedTab by remember { mutableStateOf(RootTab.INBOX) }
    var showFleetSheet by remember { mutableStateOf(false) }
    var prevStatuses by remember { mutableStateOf<Map<String, SessionStatus>>(emptyMap()) }
    var transitionsSeeded by remember { mutableStateOf(false) }
    var lastHapticMs by remember { mutableLongStateOf(0L) }

    LaunchedEffect(showFlightLog) {
        if (showFlightLog) {
            selectedTab = RootTab.ACTIVITY
            onConsumeShowFlightLog()
        }
    }

    val transitionSig = remember(mission) {
        if (!mission.isInitialLoaded) {
            ""
        } else {
            mission.orderedSessions.joinToString("|") { "${it.sessionKey}:${it.status.name}:${it.isCompletedState}:${it.muted}" }
        }
    }

    LaunchedEffect(transitionSig) {
        if (!mission.isInitialLoaded) return@LaunchedEffect
        val nextMap = mission.orderedSessions.associate { it.sessionKey to it.status }
        if (!transitionsSeeded) {
            transitionsSeeded = true
            prevStatuses = nextMap
            return@LaunchedEffect
        }
        var cue = 0
        for (sess in mission.orderedSessions) {
            if (sess.muted) continue
            if (prevStatuses[sess.sessionKey] != SessionStatus.RUNNING) continue
            when {
                sess.status == SessionStatus.WAITING_INPUT || sess.status == SessionStatus.ERROR -> cue = maxOf(cue, 2)
                sess.isCompletedState -> cue = maxOf(cue, 1)
            }
        }
        prevStatuses = nextMap
        if (cue > 0) {
            val now = System.currentTimeMillis()
            if (now - lastHapticMs >= 2_000L) {
                lastHapticMs = now
                haptics.performHapticFeedback(
                    if (cue >= 2) HapticFeedbackType.LongPress else HapticFeedbackType.TextHandleMove,
                )
            }
        }
    }

    val retryLabel = stringResource(R.string.common_retry)
    LaunchedEffect(actionError, canRetryActionError) {
        if (!actionError.isNullOrBlank()) {
            val result = snackbarHostState.showSnackbar(
                message = actionError,
                actionLabel = if (canRetryActionError) retryLabel else null,
                withDismissAction = true,
                duration = SnackbarDuration.Indefinite,
            )
            if (result == SnackbarResult.ActionPerformed) {
                onRetryActionError()
            } else {
                onClearError()
            }
        }
    }

    LaunchedEffect(inboxNotice) {
        if (!inboxNotice.isNullOrBlank()) {
            snackbarHostState.showSnackbar(
                message = inboxNotice,
                withDismissAction = true,
                duration = SnackbarDuration.Long,
            )
            onClearInboxNotice()
        }
    }

    val hostTitle = pairedHostName?.takeIf { it.isNotBlank() } ?: mission.host.name
    val approvalHostName = hostDisplayName(pairedHostName, mission.host.name)
    val isConnectedArea = isDemoMode ||
        (connection !is ConnectionState.Unpaired && connection !is ConnectionState.Revoked)
    val hasAnySessions = mission.orderedSessions.isNotEmpty()
    val showTabs = isConnectedArea && (hasAnySessions || mission.isInitialLoaded) &&
        !(connection is ConnectionState.HostOffline && !hasAnySessions && !isDemoMode)
    val inboxBadgeCount = remember(mission, seenOutcomes, nowMs) {
        mission.inboxItems(seenOutcomes = seenOutcomes, nowMs = nowMs).size
    }

    Scaffold(
        containerColor = palette.canvas,
        contentWindowInsets = WindowInsets.statusBars,
        snackbarHost = { SnackbarHost(snackbarHostState) },
        bottomBar = {
            if (showTabs) {
                NavigationBar(
                    containerColor = palette.surface,
                    contentColor = palette.textPrimary,
                ) {
                    val navItemColors = NavigationBarItemDefaults.colors(
                        selectedIconColor = palette.antigravity,
                        selectedTextColor = palette.antigravity,
                        indicatorColor = palette.antigravity.copy(alpha = palette.pillTintAlpha),
                        unselectedIconColor = palette.textMuted,
                        unselectedTextColor = palette.textMuted,
                    )

                    NavigationBarItem(
                        selected = selectedTab == RootTab.INBOX,
                        onClick = { selectedTab = RootTab.INBOX },
                        colors = navItemColors,
                        icon = {
                            BadgedBox(
                                badge = {
                                    if (inboxBadgeCount > 0) {
                                        Badge(
                                            containerColor = palette.waiting,
                                            contentColor = palette.onWaiting,
                                        ) {
                                            Text(inboxBadgeCount.toString())
                                        }
                                    }
                                },
                            ) {
                                Icon(
                                    imageVector = if (selectedTab == RootTab.INBOX) Icons.Rounded.Inbox else Icons.Outlined.Inbox,
                                    contentDescription = null,
                                )
                            }
                        },
                        label = { Text(stringResource(R.string.tab_inbox)) },
                    )

                    NavigationBarItem(
                        selected = selectedTab == RootTab.SESSIONS,
                        onClick = { selectedTab = RootTab.SESSIONS },
                        colors = navItemColors,
                        icon = {
                            Icon(
                                imageVector = if (selectedTab == RootTab.SESSIONS) Icons.Rounded.Layers else Icons.Outlined.Layers,
                                contentDescription = null,
                            )
                        },
                        label = { Text(stringResource(R.string.tab_sessions)) },
                    )

                    NavigationBarItem(
                        selected = selectedTab == RootTab.ACTIVITY,
                        onClick = { selectedTab = RootTab.ACTIVITY },
                        colors = navItemColors,
                        icon = {
                            Icon(
                                imageVector = if (selectedTab == RootTab.ACTIVITY) Icons.Rounded.BarChart else Icons.Outlined.BarChart,
                                contentDescription = null,
                            )
                        },
                        label = { Text(stringResource(R.string.tab_activity)) },
                    )
                }
            }
        },
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .background(palette.canvas)
                .padding(innerPadding),
        ) {
            InstrumentTopBar(
                hostName = hostTitle,
                connection = connection,
                paired = connection !is ConnectionState.Unpaired,
                hostCount = pairedHosts.size,
                isDemoMode = isDemoMode,
                showBoardToggle = false,
                isBoardMode = false,
                showFlightLogToggle = false,
                isFlightLogMode = false,
                alertCount = 0,
                hasWaitingAlert = false,
                onToggleBoard = {},
                onToggleFlightLog = {},
                onOpenAlerts = {},
                onOpenPair = onOpenPair,
                onOpenFleetSwitcher = { showFleetSheet = true },
                onExitDemoAndPair = {
                    onExitDemo()
                    onOpenPair()
                },
                onRetry = onRetry,
            )

            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
                contentAlignment = Alignment.TopStart,
            ) {
                when {
                    !isDemoMode && connection is ConnectionState.Unpaired -> {
                        InstrumentEmptyStage(
                            icon = EmptyIconSensors,
                            accent = palette.antigravity,
                            phaseTag = stringResource(R.string.empty_unpaired_phase),
                            title = stringResource(R.string.empty_unpaired_title),
                            subtitle = stringResource(R.string.empty_unpaired_subtitle),
                            onboardingSteps = listOf(
                                stringResource(R.string.empty_unpaired_step1),
                                stringResource(R.string.empty_unpaired_step2),
                                stringResource(R.string.empty_unpaired_step3),
                            ),
                            statusPillText = discoveredLanHost?.let {
                                stringResource(R.string.empty_unpaired_found_wifi, it)
                            },
                            onStatusPillClick = onOpenPair,
                            primaryButtonLabel = stringResource(R.string.empty_unpaired_scan_qr),
                            onPrimaryAction = onOpenPair,
                            secondaryButtonLabel = stringResource(R.string.empty_unpaired_preview_demo),
                            onSecondaryAction = onEnterDemo,
                        )
                    }

                    !isDemoMode && connection is ConnectionState.Revoked -> {
                        InstrumentEmptyStage(
                            icon = EmptyIconRevoked,
                            accent = palette.error,
                            phaseTag = stringResource(R.string.empty_revoked_phase),
                            title = stringResource(R.string.empty_revoked_title),
                            subtitle = stringResource(R.string.empty_revoked_subtitle),
                            primaryButtonLabel = stringResource(R.string.empty_revoked_pair_again),
                            onPrimaryAction = onOpenPair,
                            secondaryButtonLabel = stringResource(R.string.empty_revoked_forget),
                            onSecondaryAction = onUnpair,
                        )
                    }

                    !isDemoMode && connection is ConnectionState.HostOffline && !hasAnySessions -> {
                        InstrumentEmptyStage(
                            icon = EmptyIconQuiet,
                            accent = palette.textMuted,
                            phaseTag = stringResource(R.string.empty_offline_phase),
                            title = stringResource(R.string.empty_offline_title, connection.hostName),
                            subtitle = stringResource(R.string.empty_offline_subtitle),
                            primaryButtonLabel = stringResource(R.string.empty_offline_retry),
                            onPrimaryAction = onRetry,
                        )
                    }

                    !hasAnySessions && !mission.isInitialLoaded -> {
                        InstrumentEmptyStage(
                            icon = EmptyIconQuiet,
                            accent = palette.antigravity,
                            phaseTag = stringResource(R.string.empty_syncing_phase),
                            title = stringResource(R.string.empty_syncing_title),
                            subtitle = stringResource(R.string.empty_syncing_subtitle, approvalHostName),
                            showSpinner = true,
                        )
                    }

                    selectedTab == RootTab.INBOX -> {
                        if (hasAnySessions) {
                            DecisionInboxContent(
                                mission = mission,
                                seenOutcomes = seenOutcomes,
                                nowMs = nowMs,
                                hostTitle = hostTitle,
                                pairedHosts = pairedHosts,
                                activeHostId = activeHostId,
                                onSwitchHost = onSwitchHost,
                                canApproveRemote = canApproveRemote || isDemoMode,
                                showApprovalCardsPref = showApprovalCardsPref,
                                showHandoffPromptsPref = showHandoffPromptsPref,
                                gateBusyIds = gateBusyIds,
                                catchUpDigest = catchUpDigest,
                                onDismissCatchUpDigest = onDismissCatchUpDigest,
                                onSelectSession = onNavigateToSession,
                                onMarkOutcomeSeen = onMarkOutcomeSeen,
                                onInlineDecide = { gate, decision ->
                                    onDecideGate(gate.gateId, gate.payloadDigest, decision, null, null, false)
                                },
                                onRequestHandoff = { sk, target -> onRequestHandoff(sk, target) },
                                onDismissAllErrors = onDismissAllErrors,
                                onSwitchToSessions = { selectedTab = RootTab.SESSIONS },
                            )
                        } else {
                            InstrumentEmptyStage(
                                icon = EmptyIconQuiet,
                                accent = palette.running,
                                phaseTag = stringResource(R.string.empty_connected_phase),
                                title = stringResource(R.string.empty_connected_title),
                                subtitle = stringResource(R.string.empty_connected_subtitle),
                                codeHint = "herdall run start nightly --total 20",
                            )
                        }
                    }

                    selectedTab == RootTab.SESSIONS -> {
                        if (hasAnySessions) {
                            SessionsTabContent(
                                mission = mission,
                                onSelectSession = onNavigateToSession,
                            )
                        } else {
                            InstrumentEmptyStage(
                                icon = EmptyIconQuiet,
                                accent = palette.running,
                                phaseTag = stringResource(R.string.empty_connected_phase),
                                title = stringResource(R.string.empty_connected_title),
                                subtitle = stringResource(R.string.empty_connected_subtitle),
                                codeHint = "herdall run start nightly --total 20",
                            )
                        }
                    }

                    else -> {
                        ActivityTabContent(
                            mission = mission,
                            nowMs = nowMs,
                        )
                    }
                }
            }
        }
    }

    if (showFleetSheet) {
        val fleetSheetState = rememberModalBottomSheetState(skipPartiallyExpanded = false)
        ModalBottomSheet(
            onDismissRequest = { showFleetSheet = false },
            sheetState = fleetSheetState,
            shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp),
            containerColor = palette.canvas,
            contentColor = palette.textPrimary,
            dragHandle = { BottomSheetDefaults.DragHandle(color = palette.textMuted.copy(alpha = 0.45f)) },
        ) {
            HostFleetSheetContent(
                hosts = pairedHosts,
                activeHostId = activeHostId,
                connection = connection,
                onSelectHost = { hostId ->
                    showFleetSheet = false
                    onSwitchHost(hostId)
                },
                onUnpairHost = { hostId ->
                    onUnpairHost(hostId)
                    if (pairedHosts.size <= 1) showFleetSheet = false
                },
                onPairAnother = {
                    showFleetSheet = false
                    onOpenPair()
                },
                onOpenSettings = {
                    showFleetSheet = false
                    onOpenPair()
                },
            )
        }
    }
}
