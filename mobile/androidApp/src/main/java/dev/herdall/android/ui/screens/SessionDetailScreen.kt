package dev.herdall.android.ui.screens

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.InsertDriveFile
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.NotificationsOff
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.DataObject
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.FrontHand
import androidx.compose.material.icons.rounded.NotificationsOff
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.PushPin
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import dev.herdall.android.R
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.herdall.android.ui.components.FilePreviewSheet
import dev.herdall.android.ui.components.InstrumentStatusIcon
import dev.herdall.android.ui.components.InstrumentSubagentsBlock
import dev.herdall.android.ui.components.PullRequestChip
import dev.herdall.android.ui.components.RhythmSparkBar
import dev.herdall.android.ui.components.SeparatedFlowRow
import dev.herdall.android.ui.components.StageSubtitleRow
import dev.herdall.android.ui.components.contextTone
import dev.herdall.android.ui.components.formatDialClock
import dev.herdall.android.ui.components.formatDurationMs
import dev.herdall.android.ui.components.formatElapsed
import dev.herdall.android.ui.components.rememberNowEpochMs
import dev.herdall.android.ui.components.rememberReducedMotion
import dev.herdall.android.ui.components.statusColor
import dev.herdall.android.ui.theme.HerdallPalette
import dev.herdall.android.ui.theme.HerdallTextRoles
import dev.herdall.android.ui.theme.LocalHerdallPalette
import dev.herdall.shared.a2ui.SessionDetailUiState
import dev.herdall.shared.model.ActivityPhase
import dev.herdall.shared.model.CanonicalEvent
import dev.herdall.shared.model.FilePreviewResponse
import dev.herdall.shared.model.Milestone
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.TouchedFileClass
import dev.herdall.shared.model.classifyTouchedPath
import dev.herdall.shared.model.waitingReasonLabel
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

private enum class InspectorTab(val title: String) {
    TRAIL("Trail"),
    EVENTS("Events"),
    FILES("Files"),
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SessionDetailScreen(
    detail: SessionDetailUiState?,
    fallbackSession: SessionSnapshot?,
    onBack: () -> Unit,
    onPinToggle: (String, Boolean) -> Unit,
    onMuteToggle: (String, Boolean) -> Unit,
    onDismiss: (String) -> Unit,
    filePreviewMode: String? = null,
    onFetchFilePreview: (suspend (sessionKey: String, path: String, mode: String) -> FilePreviewResponse)? = null,
) {
    val palette = LocalHerdallPalette.current
    val session = detail?.session ?: fallbackSession

    Scaffold(
        containerColor = palette.canvas,
        topBar = {
            TopAppBar(
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = palette.canvas,
                    titleContentColor = palette.textPrimary,
                ),
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(
                            imageVector = Icons.AutoMirrored.Outlined.ArrowBack,
                            contentDescription = "Back",
                        )
                    }
                },
                title = {
                    Text(
                        text = session?.displayTitle ?: "Inspect Log",
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                },
            )
        },
    ) { innerPadding ->
        SessionDetailSheetContent(
            detail = detail,
            fallbackSession = fallbackSession,
            onPinToggle = onPinToggle,
            onMuteToggle = onMuteToggle,
            onDismiss = { key ->
                onDismiss(key)
                onBack()
            },
            filePreviewMode = filePreviewMode,
            onFetchFilePreview = onFetchFilePreview,
            modifier = Modifier
                .fillMaxSize()
                .padding(top = innerPadding.calculateTopPadding())
                .consumeWindowInsets(innerPadding),
        )
    }
}

@Composable
fun SessionDetailSheetContent(
    detail: SessionDetailUiState?,
    fallbackSession: SessionSnapshot?,
    onPinToggle: (String, Boolean) -> Unit,
    onMuteToggle: (String, Boolean) -> Unit,
    onDismiss: (String) -> Unit,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(0.dp),
    embeddedInWorkspace: Boolean = false,
    filePreviewMode: String? = null,
    onOpenFilePreview: ((String, String) -> Unit)? = null,
    onFetchFilePreview: (suspend (sessionKey: String, path: String, mode: String) -> FilePreviewResponse)? = null,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    val nowMs = rememberNowEpochMs()
    val session = detail?.session ?: fallbackSession
    val events = detail?.events.orEmpty()
    val milestones = detail?.milestones.orEmpty()

    var selectedTab by remember(session?.sessionKey) { mutableStateOf(InspectorTab.TRAIL) }
    var hasInitializedTab by remember(session?.sessionKey) { mutableStateOf(false) }
    var errorsOnly by remember(session?.sessionKey) { mutableStateOf(false) }
    var previewFilePath by remember(session?.sessionKey) { mutableStateOf<String?>(null) }

    val hasSubagents = session?.activeSubagents.orEmpty().isNotEmpty()
    LaunchedEffect(milestones.size, events.size, hasSubagents) {
        if (!hasInitializedTab) {
            when {
                milestones.isNotEmpty() || hasSubagents -> {
                    selectedTab = InspectorTab.TRAIL
                    hasInitializedTab = true
                }
                events.isNotEmpty() -> {
                    selectedTab = InspectorTab.EVENTS
                    hasInitializedTab = true
                }
            }
        }
    }

    if (session == null) {
        Box(
            modifier = modifier
                .fillMaxWidth()
                .padding(vertical = 48.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = stringResource(R.string.detail_loading_activity),
                style = HerdallTextRoles.bodySmall,
                color = palette.textSecondary,
            )
        }
        return
    }

    val statusTone = if (session.isCompletedState) palette.running else statusColor(session.status, palette)
    val errorCount = remember(events) { events.count { it.isError } }
    val filteredEvents = remember(events, errorsOnly) {
        if (errorsOnly) events.filter { it.isError } else events
    }

    Column(
        modifier = modifier
            .fillMaxWidth()
            .background(palette.canvas),
    ) {
        if (!embeddedInWorkspace) {
            // Pinned compact header (zero duplication of main Instrument screen)
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp)
                    .padding(top = 2.dp, bottom = 10.dp),
                verticalArrangement = Arrangement.spacedBy(3.dp),
            ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = session.displayTitle,
                    style = HerdallTextRoles.headline,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = (-0.4).sp,
                    color = palette.textPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                    modifier = Modifier
                        .clip(RoundedCornerShape(5.dp))
                        .background(statusTone.copy(alpha = 0.14f))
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
                        style = HerdallTextRoles.caption,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = 0.6.sp,
                        color = statusTone,
                    )
                }
            }

            val trailingMetric = when {
                session.dialHeroValue != null -> session.dialHeroValue
                session.status.isActive -> formatDialClock(session.timerAnchorMs, nowMs)
                else -> null
            }
            val usage = session.usage
            val ctxBadge = usage?.compactHeaderBadge
            val cost = usage?.formattedCost
            val lineTotals = session.lineTotals
            val readingStyle = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum")
            val headerSeparator: @Composable () -> Unit = {
                Text(
                    text = "·",
                    style = HerdallTextRoles.counter,
                    color = palette.textMuted,
                    modifier = Modifier.clearAndSetSemantics {},
                )
            }
            val readings = buildList<@Composable () -> Unit> {
                if (trailingMetric != null) {
                    add {
                        Text(
                            text = trailingMetric,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.SemiBold,
                            fontFamily = FontFamily.Monospace,
                            color = palette.textSecondary,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            style = readingStyle,
                        )
                    }
                }
                if (ctxBadge != null) {
                    val ctxPct = usage?.contextUsedPct
                    val ctxColor = if (ctxPct != null) contextTone(ctxPct, palette) else palette.textSecondary
                    add {
                        Text(
                            text = ctxBadge,
                            fontSize = 11.5.sp,
                            fontWeight = FontWeight.SemiBold,
                            fontFamily = FontFamily.Monospace,
                            color = ctxColor,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            style = readingStyle,
                        )
                    }
                }
                if (cost != null) {
                    add {
                        Text(
                            text = cost,
                            fontSize = 11.5.sp,
                            fontWeight = FontWeight.Medium,
                            fontFamily = FontFamily.Monospace,
                            color = palette.textMuted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            style = readingStyle,
                        )
                    }
                }
                if (lineTotals != null) {
                    add {
                        // "+156 −23" (U+2212, tabular digits), read as "156 lines added, 23 removed".
                        Text(
                            text = lineTotals.displayText,
                            fontSize = 11.5.sp,
                            fontWeight = FontWeight.Medium,
                            fontFamily = FontFamily.Monospace,
                            color = palette.textMuted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            style = readingStyle,
                            modifier = Modifier.clearAndSetSemantics {
                                contentDescription = lineTotals.accessibilityLabel
                            },
                        )
                    }
                }
            }
            // Subtitle and readings share a line while both fit at their natural widths; otherwise the
            // readings move under the subtitle (and wrap reading by reading) instead of squeezing the
            // agent and branch to a few letters or clipping a reading at large font scales.
            SeparatedFlowRow(
                items = buildList {
                    add {
                        StageSubtitleRow(
                            session = session,
                            glyphSize = 12.5.dp,
                            fontSize = 12.5.sp,
                        )
                    }
                    if (readings.isNotEmpty()) {
                        add {
                            SeparatedFlowRow(
                                items = readings,
                                spacing = 6.dp,
                                lineSpacing = 2.dp,
                                separator = headerSeparator,
                            )
                        }
                    }
                },
                modifier = Modifier.fillMaxWidth(),
                spacing = 6.dp,
                lineSpacing = 3.dp,
                separator = headerSeparator,
            )
            }
            HorizontalDivider(thickness = 1.dp, color = palette.hairline)
        }

        // Pinned segmented inspector tabs (always reachable while scrolling logs)
        InspectorTabBar(
            selectedTab = selectedTab,
            milestonesCount = milestones.size,
            eventsCount = events.size,
            filesCount = session.filesTouched.size,
            onSelectTab = { tab ->
                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                selectedTab = tab
            },
        )
        HorizontalDivider(thickness = 1.dp, color = palette.hairline)

        // Scrollable diagnostic content immediately above the fold
        LazyColumn(
            modifier = Modifier
                .weight(1f, fill = false)
                .fillMaxWidth(),
            contentPadding = contentPadding,
        ) {
            when (selectedTab) {
                InspectorTab.TRAIL -> {
                    val waiting = session.waiting
                    if (waiting != null) {
                        item(key = "waiting_band") {
                            AttentionBannerBand(
                                icon = Icons.Rounded.FrontHand,
                                tag = waitingReasonLabel(waiting.reason).uppercase(),
                                headline = session.digest?.headline
                                    ?: waiting.messagePreview
                                    ?: stringResource(R.string.detail_action_required_computer),
                                detail = waiting.messagePreview
                                    ?.takeIf { it.isNotBlank() && it != session.digest?.headline }
                                    ?: waiting.targetSummary,
                                sinceText = if (waiting.sinceMs > 0L) formatElapsed(waiting.sinceMs, nowMs) else null,
                                tint = palette.waiting,
                            )
                        }
                    } else if (session.status == SessionStatus.ERROR) {
                        item(key = "error_band") {
                            AttentionBannerBand(
                                icon = Icons.Rounded.WarningAmber,
                                tag = "EXECUTION ERROR",
                                headline = session.lastError ?: session.digest?.headline ?: "Blocked by error",
                                detail = session.lastToolSummary,
                                sinceText = if (session.timerAnchorMs > 0L) formatElapsed(session.timerAnchorMs, nowMs) else null,
                                tint = palette.error,
                            )
                        }
                    }

                    if (session.activeSubagents.isNotEmpty()) {
                        item(key = "subagents_band") {
                            InstrumentSubagentsBlock(
                                subagents = session.activeSubagents,
                                nowMs = nowMs,
                                maxVisible = null,
                                onTapOverflow = null,
                            )
                            HorizontalDivider(thickness = 1.dp, color = palette.hairline)
                        }
                    }

                    val goalText = session.sessionGoalText
                    val planPath = session.activePlanPath?.trim()?.takeIf { it.isNotEmpty() }
                    val planName = session.activePlanDisplayName
                    val latestRequest = session.distinctLatestRequest
                    val rhythm = session.effectiveRhythm
                    val pullRequest = session.visiblePullRequest
                    if (!goalText.isNullOrBlank() || planPath != null || pullRequest != null) {
                        item(key = "goal_band") {
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 20.dp, vertical = 13.dp),
                                verticalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                ) {
                                    Text(
                                        text = "SESSION GOAL",
                                        style = HerdallTextRoles.label,
                                        fontWeight = FontWeight.SemiBold,
                                        letterSpacing = 0.8.sp,
                                        color = palette.textMuted,
                                    )
                                    if (rhythm.isNotEmpty()) {
                                        RhythmSparkBar(
                                            rhythm = rhythm,
                                            lastBeatMs = session.lastEventAtMs,
                                            nowMs = nowMs,
                                            showAge = !session.isCompletedState,
                                        )
                                    }
                                }
                                if (!goalText.isNullOrBlank()) {
                                    Text(
                                        text = goalText,
                                        style = HerdallTextRoles.bodySmall,
                                        lineHeight = 19.sp,
                                        color = palette.textPrimary,
                                        maxLines = 4,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                if (planPath != null && planName != null) {
                                    val canPreviewPlan = onFetchFilePreview != null
                                    Box(
                                        modifier = Modifier
                                            .heightIn(min = 48.dp)
                                            .then(
                                                if (canPreviewPlan) {
                                                    Modifier.clickable(
                                                        role = Role.Button,
                                                        onClickLabel = "Preview plan file",
                                                    ) {
                                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                                        if (onOpenFilePreview != null) {
                                                            onOpenFilePreview(session.sessionKey, planPath)
                                                        } else {
                                                            previewFilePath = planPath
                                                        }
                                                    }
                                                } else {
                                                    Modifier
                                                },
                                            )
                                            .clearAndSetSemantics {
                                                contentDescription = "Active plan $planName"
                                            },
                                        contentAlignment = Alignment.CenterStart,
                                    ) {
                                        Row(
                                            modifier = Modifier
                                                .clip(RoundedCornerShape(8.dp))
                                                .background(palette.grok.copy(alpha = palette.pillTintAlpha))
                                                .border(
                                                    width = 1.dp,
                                                    color = palette.grok.copy(alpha = 0.28f),
                                                    shape = RoundedCornerShape(8.dp),
                                                )
                                                .padding(horizontal = 10.dp, vertical = 6.dp),
                                            verticalAlignment = Alignment.CenterVertically,
                                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                                        ) {
                                            Icon(
                                                imageVector = Icons.Rounded.Description,
                                                contentDescription = null,
                                                tint = palette.grok,
                                                modifier = Modifier.size(13.dp),
                                            )
                                            Text(
                                                text = "PLAN",
                                                style = HerdallTextRoles.caption,
                                                fontWeight = FontWeight.Bold,
                                                fontFamily = FontFamily.Monospace,
                                                letterSpacing = 0.5.sp,
                                                color = palette.grok,
                                            )
                                            Text(
                                                text = "·",
                                                style = HerdallTextRoles.caption,
                                                fontWeight = FontWeight.SemiBold,
                                                color = palette.textMuted,
                                            )
                                            Text(
                                                text = planName,
                                                style = HerdallTextRoles.counter,
                                                fontWeight = FontWeight.Medium,
                                                fontFamily = FontFamily.Monospace,
                                                color = palette.textPrimary,
                                                maxLines = 1,
                                                overflow = TextOverflow.MiddleEllipsis,
                                                modifier = Modifier.weight(1f, fill = false),
                                            )
                                            if (canPreviewPlan) {
                                                Icon(
                                                    imageVector = Icons.Rounded.ChevronRight,
                                                    contentDescription = null,
                                                    tint = palette.textMuted,
                                                    modifier = Modifier.size(14.dp),
                                                )
                                            }
                                        }
                                    }
                                }
                                if (pullRequest != null) {
                                    PullRequestChip(pullRequest = pullRequest)
                                }
                                if (!latestRequest.isNullOrBlank()) {
                                    HorizontalDivider(
                                        modifier = Modifier.padding(top = 2.dp),
                                        thickness = 1.dp,
                                        color = palette.hairline,
                                    )
                                    Row(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(top = 2.dp),
                                        verticalAlignment = Alignment.Top,
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    ) {
                                        Text(
                                            text = "LATEST",
                                            style = HerdallTextRoles.caption,
                                            fontWeight = FontWeight.Bold,
                                            fontFamily = FontFamily.Monospace,
                                            letterSpacing = 0.6.sp,
                                            color = palette.textMuted,
                                            modifier = Modifier.padding(top = 2.dp),
                                        )
                                        Text(
                                            text = latestRequest,
                                            style = HerdallTextRoles.bodySmall,
                                            lineHeight = 17.sp,
                                            color = palette.textSecondary,
                                            maxLines = 2,
                                            overflow = TextOverflow.Ellipsis,
                                            modifier = Modifier.weight(1f),
                                        )
                                    }
                                }
                            }
                            HorizontalDivider(thickness = 1.dp, color = palette.hairline)
                        }
                    } else if (rhythm.isNotEmpty()) {
                        item(key = "rhythm_band") {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 20.dp, vertical = 12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.SpaceBetween,
                            ) {
                                Text(
                                    text = "HEARTBEAT",
                                    style = HerdallTextRoles.label,
                                    fontWeight = FontWeight.SemiBold,
                                    letterSpacing = 0.8.sp,
                                    color = palette.textMuted,
                                )
                                RhythmSparkBar(
                                    rhythm = rhythm,
                                    lastBeatMs = session.lastEventAtMs,
                                    nowMs = nowMs,
                                    showAge = !session.isCompletedState,
                                )
                            }
                            HorizontalDivider(thickness = 1.dp, color = palette.hairline)
                        }
                    }

                    if (milestones.isEmpty()) {
                        item(key = "trail_empty") {
                            EmptyInspectorMessage(
                                title = "No milestones yet",
                                subtitle = if (events.isNotEmpty()) {
                                    "Switch to Events to inspect all ${events.size} raw activity records."
                                } else {
                                    "Milestones appear here as ${session.harnessDisplayName} completes steps."
                                },
                            )
                        }
                    } else {
                        item(key = "trail_heading") {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 20.dp)
                                    .padding(top = 14.dp, bottom = 10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.SpaceBetween,
                            ) {
                                Text(
                                    text = "PROGRESS TRAIL",
                                    style = HerdallTextRoles.label,
                                    fontWeight = FontWeight.SemiBold,
                                    letterSpacing = 0.8.sp,
                                    color = palette.textMuted,
                                )
                                Text(
                                    text = "${milestones.size} steps",
                                    fontSize = 11.5.sp,
                                    fontFamily = FontFamily.Monospace,
                                    color = palette.textMuted,
                                    style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                                )
                            }
                        }

                        itemsIndexed(milestones, key = { _, m -> "ms:${m.id}" }) { idx, milestone ->
                            InspectorMilestoneRow(
                                milestone = milestone,
                                nowMs = nowMs,
                                isLast = idx == milestones.lastIndex,
                            )
                        }

                        if (events.isNotEmpty()) {
                            item(key = "view_all_events_cta") {
                                HorizontalDivider(thickness = 1.dp, color = palette.hairline)
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .heightIn(min = 48.dp)
                                        .clickable(role = Role.Button) {
                                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                            selectedTab = InspectorTab.EVENTS
                                        }
                                        .padding(horizontal = 20.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                ) {
                                    Text(
                                        text = "View ${events.size} raw events",
                                        style = HerdallTextRoles.bodySmall,
                                        fontWeight = FontWeight.SemiBold,
                                        color = palette.textPrimary,
                                    )
                                    Icon(
                                        imageVector = Icons.Rounded.ChevronRight,
                                        contentDescription = null,
                                        tint = palette.textMuted,
                                        modifier = Modifier.size(18.dp),
                                    )
                                }
                            }
                        }
                    }
                }

                InspectorTab.EVENTS -> {
                    if (events.isEmpty()) {
                        item(key = "events_empty") {
                            EmptyInspectorMessage(
                                title = "No events recorded",
                                subtitle = "Live tool calls, turns, and status transitions stream here as they occur.",
                            )
                        }
                    } else {
                        if (errorCount > 0) {
                            item(key = "events_filter") {
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(horizontal = 20.dp, vertical = 8.dp),
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    EventFilterChip(
                                        label = "All (${events.size})",
                                        active = !errorsOnly,
                                        tint = palette.textPrimary,
                                        onClick = { errorsOnly = false },
                                    )
                                    EventFilterChip(
                                        label = "Errors ($errorCount)",
                                        active = errorsOnly,
                                        tint = palette.error,
                                        onClick = { errorsOnly = true },
                                    )
                                }
                                HorizontalDivider(thickness = 1.dp, color = palette.hairline)
                            }
                        }
                        items(filteredEvents, key = { ev -> "ev:${ev.id ?: "${ev.seq}:${ev.timestampMs}"}" }) { ev ->
                            InspectorEventRow(event = ev)
                            HorizontalDivider(thickness = 1.dp, color = palette.hairline)
                        }
                    }
                }

                InspectorTab.FILES -> {
                    if (filePreviewMode?.equals("off", ignoreCase = true) == true) {
                        item(key = "file_preview_off_banner") {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .background(palette.surfaceElevated)
                                    .padding(horizontal = 20.dp, vertical = 10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.VisibilityOff,
                                    contentDescription = null,
                                    tint = palette.textMuted,
                                    modifier = Modifier.size(15.dp),
                                )
                                Text(
                                    text = "File preview is off — enable in Herdall Mac Settings",
                                    style = HerdallTextRoles.counter,
                                    color = palette.textSecondary,
                                )
                            }
                            HorizontalDivider(thickness = 1.dp, color = palette.hairline)
                        }
                    }
                    if (session.filesTouched.isEmpty()) {
                        item(key = "files_empty") {
                            EmptyInspectorMessage(
                                title = "No files modified yet",
                                subtitle = "Edited or created files touched by this run appear here.",
                            )
                        }
                    } else {
                        itemsIndexed(session.filesTouched, key = { idx, path -> "file:$idx:$path" }) { _, rawPath ->
                            InspectorFileRow(
                                rawPath = rawPath,
                                delta = session.fileDeltas[rawPath],
                                canPreview = onFetchFilePreview != null,
                                onClick = {
                                    if (onFetchFilePreview != null) {
                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        if (onOpenFilePreview != null) {
                                            onOpenFilePreview(session.sessionKey, rawPath)
                                        } else {
                                            previewFilePath = rawPath
                                        }
                                    }
                                },
                            )
                            HorizontalDivider(thickness = 1.dp, color = palette.hairline)
                        }
                    }
                }
            }

            item(key = "bottom_spacer") {
                Spacer(Modifier.height(12.dp))
            }
        }

        if (!embeddedInWorkspace) {
            // Pinned Instrument Quick Action Footer
            InspectorActionFooter(
                session = session,
                onPinToggle = {
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    onPinToggle(session.sessionKey, !session.pinned)
                },
                onMuteToggle = {
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    onMuteToggle(session.sessionKey, !session.muted)
                },
                onDismiss = {
                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                    onDismiss(session.sessionKey)
                },
            )
        }
    }

    val activePreviewPath = previewFilePath
    if (activePreviewPath != null && onFetchFilePreview != null) {
        FilePreviewSheet(
            sessionKey = session.sessionKey,
            rawPath = activePreviewPath,
            onFetch = onFetchFilePreview,
            onDismiss = { previewFilePath = null },
        )
    }
}

@Composable
private fun AttentionBannerBand(
    icon: ImageVector,
    tag: String,
    headline: String,
    detail: String?,
    sinceText: String?,
    tint: Color,
) {
    val palette = LocalHerdallPalette.current

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 10.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(tint.copy(alpha = 0.09f))
            .border(1.dp, tint.copy(alpha = 0.32f), RoundedCornerShape(12.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(5.dp),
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
                    Icon(
                        imageVector = icon,
                        contentDescription = null,
                        tint = tint,
                        modifier = Modifier.size(13.dp),
                    )
                    Text(
                        text = tag,
                        style = HerdallTextRoles.label,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = 0.7.sp,
                        color = tint,
                    )
                }
                if (sinceText != null) {
                    Text(
                        text = sinceText,
                        style = HerdallTextRoles.label,
                        fontWeight = FontWeight.SemiBold,
                        fontFamily = FontFamily.Monospace,
                        color = tint,
                    )
                }
            }

            SelectionContainer {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(
                        text = headline,
                        style = HerdallTextRoles.body,
                        lineHeight = 20.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = palette.textPrimary,
                    )
                    if (!detail.isNullOrBlank() && detail != headline) {
                        Text(
                            text = detail,
                            style = HerdallTextRoles.bodySmall,
                            lineHeight = 18.sp,
                            fontFamily = FontFamily.Monospace,
                            color = palette.textSecondary,
                        )
                    }
                }
            }
    }
}

@Composable
private fun InspectorTabBar(
    selectedTab: InspectorTab,
    milestonesCount: Int,
    eventsCount: Int,
    filesCount: Int,
    onSelectTab: (InspectorTab) -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val reducedMotion = rememberReducedMotion()
    val counts = mapOf(
        InspectorTab.TRAIL to milestonesCount,
        InspectorTab.EVENTS to eventsCount,
        InspectorTab.FILES to filesCount,
    )

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .background(palette.inset)
            .padding(horizontal = 16.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        InspectorTab.entries.forEach { tab ->
            val isSelected = selectedTab == tab
            val count = counts[tab] ?: 0
            val tabTitle = when (tab) {
                InspectorTab.TRAIL -> stringResource(R.string.detail_subtab_steps)
                InspectorTab.EVENTS -> stringResource(R.string.detail_subtab_events)
                InspectorTab.FILES -> stringResource(R.string.detail_subtab_files)
            }
            val interactionSource = remember { MutableInteractionSource() }
            val pressed by interactionSource.collectIsPressedAsState()
            val scale by animateFloatAsState(
                targetValue = if (pressed && !reducedMotion) 0.96f else 1f,
                animationSpec = tween(150, easing = FastOutSlowInEasing),
                label = "inspectorTabScale",
            )

            Box(
                modifier = Modifier
                    .weight(1f)
                    .heightIn(min = 48.dp)
                    .scale(scale)
                    .semantics {
                        selected = isSelected
                        contentDescription = "$tabTitle, $count items"
                    }
                    .clickable(
                        interactionSource = interactionSource,
                        indication = null,
                        role = Role.Tab,
                    ) { onSelectTab(tab) },
                contentAlignment = Alignment.Center,
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(36.dp)
                        .clip(RoundedCornerShape(9.dp))
                        .background(if (isSelected) palette.surface else Color.Transparent)
                        .border(
                            width = 1.dp,
                            color = if (isSelected) palette.hairlineStrong else Color.Transparent,
                            shape = RoundedCornerShape(9.dp),
                        ),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp, Alignment.CenterHorizontally),
                ) {
                    Text(
                        text = tabTitle,
                        style = HerdallTextRoles.bodySmall,
                        fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                        color = if (isSelected) palette.textPrimary else palette.textSecondary,
                    )
                    if (count > 0) {
                        Text(
                            text = count.toString(),
                            fontSize = 11.5.sp,
                            fontWeight = FontWeight.SemiBold,
                            fontFamily = FontFamily.Monospace,
                            color = if (isSelected) palette.textSecondary else palette.textMuted,
                            style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun InspectorMilestoneRow(
    milestone: Milestone,
    nowMs: Long,
    isLast: Boolean,
) {
    val palette = LocalHerdallPalette.current
    val tint = when {
        !milestone.ok || milestone.phase == ActivityPhase.ERROR -> palette.error
        milestone.phase == ActivityPhase.WAITING_APPROVAL || milestone.phase == ActivityPhase.WAITING_ANSWER -> palette.waiting
        milestone.phase == ActivityPhase.BUILDING_TESTING || milestone.phase == ActivityPhase.EDITING -> palette.running
        milestone.phase == ActivityPhase.PLANNING || milestone.phase == ActivityPhase.DELEGATING -> palette.antigravity
        else -> palette.textSecondary
    }
    val glyph = when {
        !milestone.ok || milestone.phase == ActivityPhase.ERROR -> Icons.Rounded.WarningAmber
        milestone.phase == ActivityPhase.WAITING_APPROVAL || milestone.phase == ActivityPhase.WAITING_ANSWER -> Icons.Rounded.FrontHand
        else -> Icons.Rounded.Check
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(IntrinsicSize.Min)
            .padding(horizontal = 20.dp),
    ) {
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            modifier = Modifier.width(18.dp),
        ) {
            Icon(
                imageVector = glyph,
                contentDescription = null,
                tint = tint,
                modifier = Modifier
                    .padding(top = 3.dp)
                    .size(13.dp),
            )
            if (!isLast) {
                Box(
                    modifier = Modifier
                        .width(1.dp)
                        .fillMaxHeight()
                        .padding(top = 4.dp)
                        .background(palette.hairline),
                )
            }
        }

        Spacer(Modifier.width(12.dp))

        Column(
            modifier = Modifier
                .weight(1f)
                .padding(bottom = if (isLast) 8.dp else 15.dp),
            verticalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = milestone.title,
                    style = HerdallTextRoles.body,
                    fontWeight = FontWeight.SemiBold,
                    color = palette.textPrimary,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    text = formatElapsed(milestone.endedAtMs, nowMs),
                    fontSize = 11.5.sp,
                    fontFamily = FontFamily.Monospace,
                    color = palette.textMuted,
                    style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                )
            }
            milestone.detail?.takeIf { it.isNotBlank() }?.let { det ->
                Text(
                    text = det,
                    style = HerdallTextRoles.bodySmall,
                    lineHeight = 18.sp,
                    color = palette.textSecondary,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun EventFilterChip(
    label: String,
    active: Boolean,
    tint: Color,
    onClick: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    Box(
        modifier = Modifier
            .heightIn(min = 40.dp)
            .clickable(role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            style = HerdallTextRoles.counter,
            fontWeight = FontWeight.SemiBold,
            fontFamily = FontFamily.Monospace,
            color = if (active) tint else palette.textMuted,
            modifier = Modifier
                .clip(RoundedCornerShape(7.dp))
                .background(if (active) tint.copy(alpha = 0.14f) else palette.surface)
                .border(
                    1.dp,
                    if (active) tint.copy(alpha = 0.38f) else palette.hairline,
                    RoundedCornerShape(7.dp),
                )
                .padding(horizontal = 10.dp, vertical = 6.dp),
        )
    }
}

@Composable
private fun InspectorEventRow(event: CanonicalEvent) {
    val palette = LocalHerdallPalette.current
    val (tag, tagTint) = eventTagInfo(event, palette)

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                text = formatClockTime(event.timestampMs),
                fontSize = 11.5.sp,
                fontFamily = FontFamily.Monospace,
                color = palette.textMuted,
                style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
            )
            Text(
                text = tag,
                style = HerdallTextRoles.caption,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
                color = tagTint,
                modifier = Modifier
                    .clip(RoundedCornerShape(4.dp))
                    .background(tagTint.copy(alpha = 0.13f))
                    .padding(horizontal = 6.dp, vertical = 2.dp),
            )
            Spacer(Modifier.weight(1f))
            event.durationMs?.let { dur ->
                Text(
                    text = formatDurationMs(dur),
                    fontSize = 11.5.sp,
                    fontFamily = FontFamily.Monospace,
                    color = palette.textSecondary,
                    style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                )
            }
        }

        SelectionContainer {
            Text(
                text = event.summaryLine,
                style = HerdallTextRoles.bodySmall,
                lineHeight = 19.sp,
                fontFamily = FontFamily.Monospace,
                color = if (event.isError) palette.error else palette.textPrimary,
                maxLines = 4,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

private data class FileTypeVisual(
    val icon: ImageVector,
    val tint: Color,
    val isNeutral: Boolean,
)

private fun fileTypeVisual(fileName: String, palette: HerdallPalette): FileTypeVisual {
    val ext = fileName.substringAfterLast('.', "").lowercase()
    return when (ext) {
        "md", "markdown", "mdx" -> FileTypeVisual(Icons.Rounded.Description, palette.antigravity, false)
        "html", "htm" -> FileTypeVisual(Icons.Rounded.Public, palette.grok, false)
        "json", "yaml", "yml", "toml" -> FileTypeVisual(Icons.Rounded.DataObject, palette.textSecondary, true)
        "rs", "swift", "kt", "kts", "ts", "tsx", "js", "jsx", "py", "go", "java",
        "c", "h", "cpp", "cc", "cs", "rb", "php", "sh", "zsh", "bash", "sql",
        "css", "scss", "xml", "gradle",
        -> FileTypeVisual(Icons.Rounded.Code, palette.textSecondary, true)
        else -> FileTypeVisual(Icons.AutoMirrored.Rounded.InsertDriveFile, palette.textMuted, true)
    }
}

@Composable
private fun InspectorFileRow(
    rawPath: String,
    delta: dev.herdall.shared.model.FileLineDelta? = null,
    canPreview: Boolean = false,
    onClick: () -> Unit = {},
) {
    val palette = LocalHerdallPalette.current
    val context = LocalContext.current
    val haptics = LocalHapticFeedback.current
    val classified = remember(rawPath) { classifyTouchedPath(rawPath) }
    val visual = remember(classified.fileName, palette) { fileTypeVisual(classified.fileName, palette) }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .combinedClickable(
                onClick = onClick,
                onClickLabel = if (canPreview) "Preview file" else null,
                onLongClick = {
                    val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                    cm?.setPrimaryClip(ClipData.newPlainText("File path", classified.rawPath))
                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                },
                onLongClickLabel = "Copy file path",
            )
            .padding(horizontal = 20.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(28.dp)
                .clip(RoundedCornerShape(7.dp))
                .background(
                    if (visual.isNeutral) palette.surfaceElevated else visual.tint.copy(alpha = palette.pillTintAlpha),
                )
                .border(
                    1.dp,
                    if (visual.isNeutral) palette.hairlineStrong else visual.tint.copy(alpha = 0.28f),
                    RoundedCornerShape(7.dp),
                ),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = visual.icon,
                contentDescription = null,
                tint = visual.tint,
                modifier = Modifier.size(15.dp),
            )
        }

        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            Text(
                text = classified.fileName,
                style = HerdallTextRoles.bodySmall,
                fontWeight = FontWeight.SemiBold,
                fontFamily = FontFamily.Monospace,
                color = palette.textPrimary,
                maxLines = 1,
                overflow = TextOverflow.MiddleEllipsis,
            )
            val badge = classified.badgeLabel
            val dir = classified.directory
            if (badge != null) {
                when (classified.fileClass) {
                    TouchedFileClass.ARTIFACT -> Text(
                        text = badge,
                        style = HerdallTextRoles.caption,
                        fontWeight = FontWeight.Bold,
                        fontFamily = FontFamily.Monospace,
                        letterSpacing = 0.4.sp,
                        color = palette.antigravity,
                        modifier = Modifier
                            .clip(RoundedCornerShape(4.dp))
                            .background(palette.antigravity.copy(alpha = palette.pillTintAlpha))
                            .padding(horizontal = 6.dp, vertical = 2.dp),
                    )
                    TouchedFileClass.PLAN -> Text(
                        text = badge,
                        style = HerdallTextRoles.caption,
                        fontWeight = FontWeight.Bold,
                        fontFamily = FontFamily.Monospace,
                        letterSpacing = 0.4.sp,
                        color = palette.grok,
                        modifier = Modifier
                            .clip(RoundedCornerShape(4.dp))
                            .background(palette.grok.copy(alpha = palette.pillTintAlpha))
                            .padding(horizontal = 6.dp, vertical = 2.dp),
                    )
                    TouchedFileClass.MEMORY -> Text(
                        text = badge,
                        style = HerdallTextRoles.caption,
                        fontWeight = FontWeight.Bold,
                        fontFamily = FontFamily.Monospace,
                        letterSpacing = 0.4.sp,
                        color = palette.textSecondary,
                        modifier = Modifier
                            .clip(RoundedCornerShape(4.dp))
                            .background(palette.surfaceElevated)
                            .border(1.dp, palette.hairlineStrong, RoundedCornerShape(4.dp))
                            .padding(horizontal = 6.dp, vertical = 2.dp),
                    )
                    TouchedFileClass.REPO -> Unit
                }
            } else if (!dir.isNullOrBlank()) {
                Text(
                    text = dir,
                    style = HerdallTextRoles.counter,
                    fontFamily = FontFamily.Monospace,
                    color = palette.textMuted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        if (delta != null && (delta.added > 0 || delta.removed > 0)) {
            val pillBg = when {
                delta.added > 0 && delta.removed == 0 -> palette.running.copy(alpha = palette.pillTintAlpha)
                delta.removed > 0 && delta.added == 0 -> palette.error.copy(alpha = palette.pillTintAlpha)
                else -> palette.textMuted.copy(alpha = palette.pillTintAlpha)
            }
            Row(
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .clip(RoundedCornerShape(5.dp))
                    .background(pillBg)
                    .padding(horizontal = 7.dp, vertical = 3.dp),
            ) {
                if (delta.added > 0) {
                    Text(
                        text = "+${delta.added}",
                        fontSize = 11.sp,
                        fontWeight = FontWeight.SemiBold,
                        fontFamily = FontFamily.Monospace,
                        color = palette.running,
                        style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                    )
                }
                if (delta.removed > 0) {
                    Text(
                        text = "-${delta.removed}",
                        fontSize = 11.sp,
                        fontWeight = FontWeight.SemiBold,
                        fontFamily = FontFamily.Monospace,
                        color = palette.error,
                        style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                    )
                }
            }
        }

        if (canPreview) {
            Icon(
                imageVector = Icons.Rounded.ChevronRight,
                contentDescription = null,
                tint = palette.textMuted,
                modifier = Modifier.size(16.dp),
            )
        }
    }
}

@Composable
private fun InspectorActionFooter(
    session: SessionSnapshot,
    onPinToggle: () -> Unit,
    onMuteToggle: () -> Unit,
    onDismiss: () -> Unit,
) {
    val palette = LocalHerdallPalette.current

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .background(palette.inset)
            .navigationBarsPadding(),
    ) {
        HorizontalDivider(thickness = 1.dp, color = palette.hairline)

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            FooterActionButton(
                label = if (session.pinned) "Pinned" else "Pin",
                icon = if (session.pinned) Icons.Rounded.PushPin else Icons.Outlined.PushPin,
                tint = if (session.pinned) palette.antigravity else palette.textSecondary,
                highlighted = session.pinned,
                onClick = onPinToggle,
                modifier = Modifier.weight(1f),
            )
            FooterActionButton(
                label = if (session.muted) "Muted" else "Mute",
                icon = if (session.muted) Icons.Rounded.NotificationsOff else Icons.Outlined.NotificationsOff,
                tint = if (session.muted) palette.waiting else palette.textSecondary,
                highlighted = session.muted,
                onClick = onMuteToggle,
                modifier = Modifier.weight(1f),
            )
            if (session.canDismiss) {
                FooterActionButton(
                    label = "Clear",
                    icon = Icons.Outlined.Close,
                    tint = palette.error,
                    highlighted = true,
                    onClick = onDismiss,
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }
}

@Composable
private fun FooterActionButton(
    label: String,
    icon: ImageVector,
    tint: Color,
    highlighted: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    val reducedMotion = rememberReducedMotion()
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed && !reducedMotion) 0.96f else 1f,
        animationSpec = tween(150, easing = FastOutSlowInEasing),
        label = "footerBtnScale",
    )

    Box(
        modifier = modifier
            .heightIn(min = 48.dp)
            .scale(scale)
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                role = Role.Button,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(40.dp)
                .clip(RoundedCornerShape(10.dp))
                .background(if (highlighted) tint.copy(alpha = 0.14f) else palette.surface)
                .border(
                    width = 1.dp,
                    color = if (highlighted) tint.copy(alpha = 0.40f) else palette.hairlineStrong,
                    shape = RoundedCornerShape(10.dp),
                ),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally),
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = tint,
                modifier = Modifier.size(16.dp),
            )
            Text(
                text = label,
                style = HerdallTextRoles.bodySmall,
                fontWeight = FontWeight.SemiBold,
                color = tint,
            )
        }
    }
}

@Composable
private fun EmptyInspectorMessage(title: String, subtitle: String) {
    val palette = LocalHerdallPalette.current
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp, vertical = 24.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(
            text = title,
            style = HerdallTextRoles.subheadline,
            fontWeight = FontWeight.SemiBold,
            color = palette.textPrimary,
        )
        Text(
            text = subtitle,
            style = HerdallTextRoles.bodySmall,
            lineHeight = 19.sp,
            color = palette.textSecondary,
        )
    }
}

private fun eventTagInfo(event: CanonicalEvent, palette: HerdallPalette): Pair<String, Color> {
    if (event.isError) return "ERR" to palette.error
    return when (event.kindType) {
        "tool_started" -> "TOOL" to palette.antigravity
        "tool_finished" -> "DONE" to palette.running
        "waiting_for_input" -> "WAIT" to palette.waiting
        "subagent_started", "subagent_finished" -> "SUB" to palette.grok
        "turn_started", "turn_finished" -> "TURN" to palette.textSecondary
        "session_started" -> "INIT" to palette.running
        "session_ended" -> "END" to palette.textMuted
        else -> event.kindType.take(5).uppercase() to palette.textSecondary
    }
}

private fun formatClockTime(timestampMs: Long): String {
    if (timestampMs <= 0L) return "--:--:--"
    return SimpleDateFormat("HH:mm:ss", Locale.getDefault()).format(Date(timestampMs))
}
