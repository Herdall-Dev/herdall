package dev.herdall.android.ui.components

import android.provider.Settings
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import android.Manifest
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.HelpOutline
import androidx.compose.material.icons.automirrored.rounded.Send
import androidx.compose.material.icons.automirrored.rounded.Undo
import androidx.compose.material.icons.automirrored.rounded.ViewList
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.NotificationsOff
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material.icons.outlined.QrCodeScanner
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.BarChart
import androidx.compose.material.icons.rounded.BatteryAlert
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Checklist
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Dns
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.Error
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.FrontHand
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.Groups
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.NotificationsActive
import androidx.compose.material.icons.rounded.NotificationsNone
import androidx.compose.material.icons.rounded.NotificationsOff
import androidx.compose.material.icons.rounded.PauseCircle
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.PushPin
import androidx.compose.material.icons.rounded.RemoveCircleOutline
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Sensors
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.UnfoldMore
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.scale
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import dev.herdall.android.NormalizedStroke
import dev.herdall.android.PendingInboxDraft
import dev.herdall.shared.a2ui.MissionControlUiState
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.annotation.DrawableRes
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import dev.herdall.android.R
import dev.herdall.android.ui.theme.HerdallPalette
import dev.herdall.android.ui.theme.HerdallTextRoles
import dev.herdall.android.ui.theme.LocalHerdallPalette
import dev.herdall.shared.model.ActiveSubagent
import dev.herdall.shared.model.AdvisoryKind
import dev.herdall.shared.model.AdvisorySeverity
import dev.herdall.shared.model.WaitingState
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.AgentQuota
import dev.herdall.shared.model.AgentSurface
import dev.herdall.shared.model.CatchUpDigest
import dev.herdall.shared.model.ConnectionState
import dev.herdall.shared.model.DailyFlightLog
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.GatePromptKind
import dev.herdall.shared.model.GateQuestionItem
import dev.herdall.shared.model.GateRiskLevel
import dev.herdall.shared.model.HandoffResponse
import dev.herdall.shared.model.HostPowerState
import dev.herdall.shared.model.InstrumentStage
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PendingGateInfo
import dev.herdall.shared.model.PulseOutcome
import dev.herdall.shared.model.ProjectSessionGroup
import dev.herdall.shared.model.repositorySectionsIfNeeded
import dev.herdall.shared.model.QuotaWindow
import dev.herdall.shared.model.RunNode
import dev.herdall.shared.model.SessionAdvisory
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.SessionUsage
import dev.herdall.shared.model.SteeringMode
import dev.herdall.shared.model.SubagentStatus
import dev.herdall.shared.model.TransportKind
import dev.herdall.shared.model.formatLongElapsed
import dev.herdall.shared.model.ApprovalPostureKind
import dev.herdall.shared.model.GateFallbackReason
import dev.herdall.shared.model.QuotaAutoResumeState
import dev.herdall.shared.model.deferActionAccessibilityLabel
import dev.herdall.shared.model.deferActionLabel
import dev.herdall.shared.model.gateTimeoutHint
import dev.herdall.shared.model.gateWaitingForHostLabel
import dev.herdall.shared.model.hostDisplayName
import kotlinx.coroutines.delay


@Composable
fun InstrumentSubagentsBlock(
    subagents: List<ActiveSubagent>,
    nowMs: Long,
    maxVisible: Int? = null,
    onTapOverflow: (() -> Unit)? = null,
    sessionKey: String = "",
    autoCollapseInGateFocus: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    val reducedMotion = rememberReducedMotion()
    var userExpandedInGateFocus by remember(sessionKey, autoCollapseInGateFocus) { mutableStateOf(false) }

    val total = subagents.size
    val waitingCount = subagents.count { it.status == SubagentStatus.WAITING }
    val runningCount = subagents.count { it.isActive }
    val errorCount = subagents.count { it.status == SubagentStatus.ERROR }
    val doneCount = subagents.count { it.status == SubagentStatus.DONE }
    val finishedCount = total - runningCount

    val (badgeText, badgeColor) = when {
        waitingCount > 0 -> "WAIT" to palette.waiting
        runningCount > 0 && finishedCount > 0 -> "$finishedCount/$total DONE" to palette.antigravity
        runningCount > 0 -> "$runningCount ACTIVE" to palette.running
        errorCount > 0 && doneCount == 0 -> "$errorCount ERR" to palette.error
        errorCount > 0 -> "$doneCount/$total DONE" to palette.waiting
        else -> "$total DONE" to palette.textSecondary
    }

    val isCollapsed = autoCollapseInGateFocus && !userExpandedInGateFocus
    val animModifier = if (reducedMotion) {
        Modifier
    } else {
        Modifier.animateContentSize(
            animationSpec = spring(
                dampingRatio = Spring.DampingRatioNoBouncy,
                stiffness = Spring.StiffnessMediumLow,
            ),
        )
    }

    Box(
        modifier = modifier
            .fillMaxWidth()
            .then(animModifier),
    ) {
        if (isCollapsed) {
            val firstActive = subagents.firstOrNull { it.isActive }?.displayLabel
            val summaryText = if (firstActive != null) {
                "Subagents · $badgeText · $firstActive"
            } else {
                "Subagents · $badgeText"
            }
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .clickable(role = Role.Button) {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        userExpandedInGateFocus = true
                    }
                    .clearAndSetSemantics {
                        contentDescription = summaryText
                        stateDescription = "Collapsed"
                    }
                    .padding(horizontal = 20.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(9.dp),
            ) {
                Box(
                    modifier = Modifier.size(16.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    when {
                        waitingCount > 0 -> Icon(
                            imageVector = Icons.Rounded.FrontHand,
                            contentDescription = null,
                            tint = palette.waiting,
                            modifier = Modifier.size(13.dp),
                        )
                        runningCount > 0 -> PulsingDot(
                            color = palette.running,
                            active = true,
                            size = 7.5.dp,
                        )
                        else -> Icon(
                            imageVector = Icons.Rounded.Groups,
                            contentDescription = null,
                            tint = badgeColor,
                            modifier = Modifier.size(14.dp),
                        )
                    }
                }
                Text(
                    text = summaryText,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Medium,
                    color = palette.textSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.bodySmall.copy(fontFeatureSettings = "tnum"),
                    modifier = Modifier.weight(1f),
                )
                Icon(
                    imageVector = Icons.Rounded.ExpandMore,
                    contentDescription = null,
                    tint = palette.textMuted,
                    modifier = Modifier.size(16.dp),
                )
            }
        } else {
            val visibleSubs = if (maxVisible != null) subagents.take(maxVisible) else subagents
            val extraCount = (total - visibleSubs.size).coerceAtLeast(0)

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp)
                    .padding(
                        top = if (autoCollapseInGateFocus) 4.dp else 13.dp,
                        bottom = 13.dp,
                    ),
                verticalArrangement = Arrangement.spacedBy(9.dp),
            ) {
                val headerModifier = if (autoCollapseInGateFocus) {
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .clickable(role = Role.Button) {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            userExpandedInGateFocus = false
                        }
                        .clearAndSetSemantics {
                            contentDescription = "Subagents, $badgeText"
                            stateDescription = "Expanded"
                        }
                } else {
                    Modifier
                        .fillMaxWidth()
                        .clearAndSetSemantics {
                            contentDescription = "Subagents, $badgeText"
                        }
                }
                Row(
                    modifier = headerModifier,
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = "SUBAGENTS",
                        style = HerdallTextRoles.label,
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = 0.8.sp,
                        color = palette.textMuted,
                    )
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .clip(RoundedCornerShape(4.dp))
                                .background(badgeColor.copy(alpha = palette.pillTintAlpha))
                                .padding(horizontal = 6.dp, vertical = 2.dp),
                        ) {
                            Text(
                                text = badgeText,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.Bold,
                                fontFamily = FontFamily.Monospace,
                                color = badgeColor,
                                style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                            )
                        }
                        if (autoCollapseInGateFocus) {
                            Icon(
                                imageVector = Icons.Rounded.ExpandLess,
                                contentDescription = null,
                                tint = palette.textMuted,
                                modifier = Modifier.size(16.dp),
                            )
                        }
                    }
                }

                Column(verticalArrangement = Arrangement.spacedBy(7.dp)) {
                    visibleSubs.forEachIndexed { idx, sub ->
                        key(sub.stableId(idx)) {
                            val durationText = sub.formattedDuration(nowMs)
                            val statusWord = when (sub.status) {
                                SubagentStatus.RUNNING -> "running"
                                SubagentStatus.WAITING -> "waiting for input"
                                SubagentStatus.DONE -> "completed"
                                SubagentStatus.ERROR -> "failed"
                            }
                            val rowDescription = buildString {
                                append(sub.displayLabel)
                                append(", ")
                                append(statusWord)
                                sub.cleanActivity?.let {
                                    append(", ")
                                    append(it)
                                }
                                if (durationText.isNotEmpty()) {
                                    append(", ")
                                    append(durationText)
                                }
                            }
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clearAndSetSemantics {
                                        contentDescription = rowDescription
                                    },
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(9.dp),
                            ) {
                                Box(
                                    modifier = Modifier.width(15.dp),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    when (sub.status) {
                                        SubagentStatus.RUNNING -> PulsingDot(
                                            color = palette.running,
                                            active = true,
                                            size = 7.5.dp,
                                        )
                                        SubagentStatus.WAITING -> Icon(
                                            imageVector = Icons.Rounded.FrontHand,
                                            contentDescription = null,
                                            tint = palette.waiting,
                                            modifier = Modifier.size(12.dp),
                                        )
                                        SubagentStatus.DONE -> Icon(
                                            imageVector = Icons.Rounded.Check,
                                            contentDescription = null,
                                            tint = palette.running.copy(alpha = if (palette.isDark) 0.85f else 0.90f),
                                            modifier = Modifier.size(12.dp),
                                        )
                                        SubagentStatus.ERROR -> Icon(
                                            imageVector = Icons.Rounded.WarningAmber,
                                            contentDescription = null,
                                            tint = palette.error,
                                            modifier = Modifier.size(12.dp),
                                        )
                                    }
                                }

                                Column(
                                    modifier = Modifier.weight(1f),
                                    verticalArrangement = Arrangement.spacedBy(1.dp),
                                ) {
                                    Text(
                                        text = sub.displayLabel,
                                        style = HerdallTextRoles.bodySmall,
                                        fontWeight = FontWeight.Medium,
                                        color = if (sub.isActive) palette.textPrimary else palette.textSecondary,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    val act = sub.cleanActivity
                                    if (act != null) {
                                        Text(
                                            text = act,
                                            style = HerdallTextRoles.counter,
                                            color = when (sub.status) {
                                                SubagentStatus.ERROR -> palette.error
                                                SubagentStatus.WAITING -> palette.waiting
                                                else -> palette.textMuted
                                            },
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                }

                                if (durationText.isNotEmpty()) {
                                    Text(
                                        text = durationText,
                                        fontSize = 11.5.sp,
                                        fontWeight = FontWeight.Medium,
                                        fontFamily = FontFamily.Monospace,
                                        color = palette.textMuted,
                                        maxLines = 1,
                                        style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                                    )
                                }
                            }
                        }
                    }
                }

                if (extraCount > 0 && onTapOverflow != null) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 48.dp)
                            .clickable(role = Role.Button) {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                onTapOverflow()
                            },
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = "View all $total subagents",
                            style = HerdallTextRoles.bodySmall,
                            fontWeight = FontWeight.SemiBold,
                            color = palette.antigravity,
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
    }
}

@Composable
private fun StepActiveDot(
    color: Color,
    reducedMotion: Boolean,
) {
    val pulseFraction = if (!reducedMotion) {
        val transition = rememberInfiniteTransition(label = "stepActivePulse")
        transition.animateFloat(
            initialValue = 0f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(
                animation = tween(1150, easing = FastOutSlowInEasing),
                repeatMode = RepeatMode.Reverse,
            ),
            label = "stepHaloPulse",
        ).value
    } else {
        0f
    }
    val haloScale = if (reducedMotion) 1f else 0.94f + 0.18f * pulseFraction
    val haloAlpha = if (reducedMotion) 0.24f else 0.24f - 0.10f * pulseFraction

    Box(
        modifier = Modifier.size(16.dp),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            modifier = Modifier
                .size(14.dp)
                .scale(haloScale)
                .clip(CircleShape)
                .background(color.copy(alpha = haloAlpha)),
        )
        Box(
            modifier = Modifier
                .size(6.5.dp)
                .clip(CircleShape)
                .background(color),
        )
    }
}

/** Adaptive-folding Plan Steps Checklist replacing Slot 2 Stage Bar in InstrumentStageView. */
@Composable
fun InstrumentStepsBlock(
    session: SessionSnapshot,
    isGateFocusMode: Boolean,
    hasSubagents: Boolean,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    val reducedMotion = rememberReducedMotion()

    val steps = session.planSteps
    val completedCount = session.completedStepsCount
    val totalCount = steps.size
    val allDone = totalCount > 0 && completedCount == totalCount && !session.hasFailedSteps
    val isCompletedOrIdle = session.status == SessionStatus.ENDED || session.status == SessionStatus.IDLE
    val autoCollapseByDefault = isGateFocusMode || isCompletedOrIdle

    var userUnfolded by remember(session.sessionKey, isGateFocusMode, isCompletedOrIdle) { mutableStateOf(false) }
    var showAllSteps by remember(session.sessionKey, isGateFocusMode, isCompletedOrIdle) { mutableStateOf(false) }

    val isCollapsed = autoCollapseByDefault && !userUnfolded
    val activeAccent = when {
        session.hasFailedSteps -> palette.error
        allDone -> palette.running
        session.status == SessionStatus.WAITING_INPUT -> palette.waiting
        else -> sessionAccentColor(session, palette)
    }
    val chipColor = activeAccent

    val animModifier = if (reducedMotion) {
        Modifier
    } else {
        Modifier.animateContentSize(
            animationSpec = spring(
                dampingRatio = Spring.DampingRatioNoBouncy,
                stiffness = Spring.StiffnessMediumLow,
            ),
        )
    }

    Box(
        modifier = modifier
            .fillMaxWidth()
            .then(animModifier),
    ) {
        if (isCollapsed) {
            val icon = when {
                session.hasFailedSteps -> Icons.Rounded.Error
                isCompletedOrIdle && allDone -> Icons.Rounded.CheckCircle
                else -> Icons.Rounded.Checklist
            }
            val iconTint = when {
                session.hasFailedSteps -> palette.error
                isCompletedOrIdle && allDone -> palette.running
                else -> chipColor
            }
            val summaryText = if (isCompletedOrIdle) {
                when {
                    session.hasFailedSteps -> "$completedCount/$totalCount steps · failed"
                    allDone -> "$completedCount/$totalCount steps completed"
                    else -> "$completedCount/$totalCount steps"
                }
            } else {
                val activeHeadline = session.activeStepHeadline
                when {
                    activeHeadline != null -> "$completedCount/$totalCount steps · $activeHeadline"
                    session.hasFailedSteps -> "$completedCount/$totalCount steps · failed"
                    else -> "$completedCount/$totalCount steps"
                }
            }

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .clickable(role = Role.Button) {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        userUnfolded = true
                    }
                    .clearAndSetSemantics {
                        contentDescription = summaryText
                        stateDescription = "Collapsed"
                    }
                    .padding(horizontal = 20.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Box(
                    modifier = Modifier.size(16.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = icon,
                        contentDescription = null,
                        tint = iconTint,
                        modifier = Modifier.size(15.dp),
                    )
                }
                Text(
                    text = summaryText,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Medium,
                    color = if (session.hasFailedSteps) palette.error else palette.textSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.bodySmall.copy(fontFeatureSettings = "tnum"),
                    modifier = Modifier.weight(1f),
                )
                Icon(
                    imageVector = Icons.Rounded.ExpandMore,
                    contentDescription = null,
                    tint = palette.textMuted,
                    modifier = Modifier.size(16.dp),
                )
            }
        } else {
            val windowLimit = if (hasSubagents) 3 else 4
            val visibleSteps = remember(steps, showAllSteps, windowLimit) {
                if (showAllSteps) steps else session.compactPlanSteps(windowLimit)
            }
            val hasOverflow = totalCount > windowLimit

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp)
                    .padding(
                        top = if (autoCollapseByDefault) 4.dp else 14.dp,
                        bottom = if (hasOverflow) 6.dp else 14.dp,
                    ),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                // Header row
                val headerModifier = if (autoCollapseByDefault) {
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .clickable(role = Role.Button) {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            userUnfolded = false
                        }
                        .clearAndSetSemantics {
                            contentDescription = "Steps, $completedCount of $totalCount"
                            stateDescription = "Expanded"
                        }
                } else {
                    Modifier
                        .fillMaxWidth()
                        .clearAndSetSemantics {
                            contentDescription = "Steps, $completedCount of $totalCount"
                        }
                }
                Row(
                    modifier = headerModifier,
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = "STEPS",
                        style = HerdallTextRoles.label,
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = 0.8.sp,
                        color = palette.textMuted,
                    )
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .clip(RoundedCornerShape(4.dp))
                                .background(chipColor.copy(alpha = palette.pillTintAlpha))
                                .padding(horizontal = 6.dp, vertical = 2.dp),
                        ) {
                            Text(
                                text = "$completedCount/$totalCount",
                                fontSize = 11.sp,
                                fontWeight = FontWeight.Bold,
                                fontFamily = FontFamily.Monospace,
                                color = chipColor,
                                style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                            )
                        }
                        if (autoCollapseByDefault) {
                            Icon(
                                imageVector = Icons.Rounded.ExpandLess,
                                contentDescription = null,
                                tint = palette.textMuted,
                                modifier = Modifier.size(16.dp),
                            )
                        }
                    }
                }

                // Integrated 4.dp progress bar (micro-segmented <= 12, smooth determinate > 12)
                if (totalCount <= 12) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(if (totalCount > 8) 2.dp else 3.dp),
                    ) {
                        steps.forEach { step ->
                            val segTarget = when (step.state.lowercase()) {
                                "done" -> palette.running
                                "skipped" -> palette.running.copy(alpha = if (palette.isDark) 0.48f else 0.42f)
                                "active" -> activeAccent
                                "error" -> palette.error
                                else -> palette.track
                            }
                            val segColor by animateColorAsState(
                                targetValue = segTarget,
                                animationSpec = if (reducedMotion) {
                                    snap()
                                } else {
                                    spring(
                                        dampingRatio = Spring.DampingRatioNoBouncy,
                                        stiffness = Spring.StiffnessMediumLow,
                                    )
                                },
                                label = "planStepSegColor",
                            )
                            Box(
                                modifier = Modifier
                                    .weight(1f)
                                    .height(4.dp)
                                    .clip(CircleShape)
                                    .background(segColor),
                            )
                        }
                    }
                } else {
                    val targetFrac = (session.stepProgressFraction ?: 0.06f).coerceIn(0.06f, 1f)
                    val animatedFrac by animateFloatAsState(
                        targetValue = targetFrac,
                        animationSpec = if (reducedMotion) {
                            snap()
                        } else {
                            spring(
                                dampingRatio = Spring.DampingRatioNoBouncy,
                                stiffness = Spring.StiffnessMediumLow,
                            )
                        },
                        label = "planStepDeterminate",
                    )
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(4.dp)
                            .clip(CircleShape)
                            .background(palette.track),
                    ) {
                        Box(
                            modifier = Modifier
                                .fillMaxHeight()
                                .fillMaxWidth(animatedFrac.coerceIn(0.06f, 1f))
                                .clip(CircleShape)
                                .background(chipColor),
                        )
                    }
                }

                // Step rows
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    val seenIds = mutableMapOf<String, Int>()
                    visibleSteps.forEach { step ->
                        val occurrence = (seenIds[step.id] ?: 0) + 1
                        seenIds[step.id] = occurrence
                        val stableKey = if (occurrence == 1) step.id else "${step.id}#$occurrence"
                        key(stableKey) {
                            PlanStepRow(
                                step = step,
                                activeAccent = activeAccent,
                                reducedMotion = reducedMotion,
                            )
                        }
                    }
                }

                // Expand / collapse toggle when total steps exceed compact window
                if (hasOverflow) {
                    val toggleText = if (showAllSteps) "Show fewer" else "Show all $totalCount steps"
                    val toggleA11y = if (showAllSteps) {
                        "Show fewer steps, showing all $totalCount steps"
                    } else {
                        "Show all $totalCount steps, showing ${visibleSteps.size} of $totalCount"
                    }
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 48.dp)
                            .clickable(role = Role.Button) {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                showAllSteps = !showAllSteps
                            }
                            .clearAndSetSemantics {
                                contentDescription = toggleA11y
                                stateDescription = if (showAllSteps) "Expanded" else "Collapsed"
                            },
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = toggleText,
                            fontSize = 12.5.sp,
                            fontWeight = FontWeight.SemiBold,
                            color = palette.antigravity,
                            style = MaterialTheme.typography.bodySmall.copy(fontFeatureSettings = "tnum"),
                        )
                        Icon(
                            imageVector = if (showAllSteps) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                            contentDescription = null,
                            tint = palette.antigravity,
                            modifier = Modifier.size(16.dp),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun PlanStepRow(
    step: RunNode,
    activeAccent: Color,
    reducedMotion: Boolean,
) {
    val palette = LocalHerdallPalette.current
    val lower = step.state.lowercase()
    val isActive = lower == "active"
    val isError = lower == "error"
    val isDone = lower == "done"
    val isSkipped = lower == "skipped"

    val statusWord = when (lower) {
        "done" -> "Completed"
        "skipped" -> "Skipped"
        "error" -> "Failed"
        "active" -> "In progress"
        else -> "Pending"
    }
    val textColor = when {
        isActive -> palette.textPrimary
        isError -> palette.error
        isDone -> palette.textSecondary
        else -> palette.textMuted
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clearAndSetSemantics {
                contentDescription = "$statusWord: ${step.label}"
            },
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(
            modifier = Modifier
                .padding(top = 2.dp)
                .size(16.dp),
            contentAlignment = Alignment.Center,
        ) {
            when {
                isDone -> Icon(
                    imageVector = Icons.Rounded.CheckCircle,
                    contentDescription = null,
                    tint = palette.running.copy(alpha = if (palette.isDark) 0.88f else 0.92f),
                    modifier = Modifier.size(15.dp),
                )
                isSkipped -> Icon(
                    imageVector = Icons.Rounded.RemoveCircleOutline,
                    contentDescription = null,
                    tint = palette.textMuted,
                    modifier = Modifier.size(15.dp),
                )
                isError -> Icon(
                    imageVector = Icons.Rounded.Error,
                    contentDescription = null,
                    tint = palette.error,
                    modifier = Modifier.size(15.dp),
                )
                isActive -> StepActiveDot(
                    color = activeAccent,
                    reducedMotion = reducedMotion,
                )
                else -> Box(
                    modifier = Modifier
                        .size(7.5.dp)
                        .border(1.5.dp, palette.textMuted.copy(alpha = 0.65f), CircleShape),
                )
            }
        }

        Text(
            text = step.label,
            fontSize = if (isActive || isError) 13.5.sp else 13.sp,
            lineHeight = 18.5.sp,
            fontWeight = if (isActive || isError) FontWeight.Medium else FontWeight.Normal,
            color = textColor,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
    }
}

