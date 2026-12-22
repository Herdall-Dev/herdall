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
fun rememberReducedMotion(): Boolean {
    val context = LocalContext.current
    return remember(context) {
        runCatching {
            Settings.Global.getFloat(
                context.contentResolver,
                Settings.Global.ANIMATOR_DURATION_SCALE,
                1f,
            ) == 0f
        }.getOrDefault(false)
    }
}

@Composable
fun rememberNowEpochMs(periodMs: Long = 1_000L): Long {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(periodMs) {
        while (true) {
            delay(periodMs)
            now = System.currentTimeMillis()
        }
    }
    return now
}

fun formatElapsed(sinceMs: Long, nowMs: Long): String {
    if (sinceMs <= 0L) return "now"
    val diffSec = ((nowMs - sinceMs).coerceAtLeast(0L)) / 1000L
    return when {
        diffSec < 5L -> "now"
        diffSec < 60L -> "${diffSec}s"
        diffSec < 3600L -> "${diffSec / 60}m"
        diffSec < 86400L -> "${diffSec / 3600}h"
        else -> "${diffSec / 86400}d"
    }
}

fun formatDialClock(sinceMs: Long, nowMs: Long): String {
    if (sinceMs <= 0L) return "00:00"
    return formatLongElapsed((nowMs - sinceMs).coerceAtLeast(0L))
}

fun formatDurationMs(ms: Long): String = when {
    ms < 1_000L -> "${ms}ms"
    ms < 60_000L -> "${(ms / 100L) / 10.0}s"
    else -> "${ms / 60_000L}m ${(ms % 60_000L) / 1000L}s"
}

fun statusColor(status: SessionStatus, palette: HerdallPalette): Color = when (status) {
    SessionStatus.RUNNING -> palette.running
    SessionStatus.WAITING_INPUT -> palette.waiting
    SessionStatus.ERROR -> palette.error
    SessionStatus.IDLE -> palette.idle
    SessionStatus.STALE, SessionStatus.ENDED -> palette.stale
}

fun agentColor(agent: AgentKind, palette: HerdallPalette): Color = when (agent) {
    AgentKind.ANTIGRAVITY, AgentKind.GEMINI -> palette.antigravity
    AgentKind.CLAUDE -> palette.claude
    AgentKind.GROK, AgentKind.OPENCODE -> palette.grok
    AgentKind.CODEX, AgentKind.WINDSURF, AgentKind.CUSTOM -> palette.running
    AgentKind.CLINE -> palette.waiting
}

fun sessionAccentColor(session: SessionSnapshot, palette: HerdallPalette): Color {
    return when (session.run?.accent?.lowercase()) {
        "emerald", "green" -> palette.running
        "cyan", "sky", "blue" -> palette.antigravity
        "violet", "purple" -> palette.grok
        "amber", "orange" -> palette.waiting
        "coral", "red", "rose" -> palette.claude
        else -> agentColor(session.agent, palette)
    }
}

fun contextTone(usedPct: Int, palette: HerdallPalette): Color = when {
    usedPct >= 90 -> palette.error
    usedPct >= 75 -> palette.waiting
    else -> palette.antigravity
}

fun quotaTone(remainingPct: Int, palette: HerdallPalette): Color = when {
    remainingPct <= 10 -> palette.error
    remainingPct <= 25 -> palette.waiting
    else -> palette.running
}

@Composable
internal fun rememberPressScale(
    interactionSource: MutableInteractionSource,
    reducedMotion: Boolean,
): Float {
    val pressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed && !reducedMotion) 0.96f else 1f,
        animationSpec = tween(durationMillis = 150, easing = FastOutSlowInEasing),
        label = "instrumentPressScale",
    )
    return scale
}

@Composable
fun PulsingDot(
    color: Color,
    active: Boolean,
    modifier: Modifier = Modifier,
    size: Dp = 8.dp,
) {
    val reducedMotion = rememberReducedMotion()
    val shouldAnimate = active && !reducedMotion
    val alpha = if (shouldAnimate) {
        val transition = rememberInfiniteTransition(label = "pulse")
        transition.animateFloat(
            initialValue = 1f,
            targetValue = 0.42f,
            animationSpec = infiniteRepeatable(
                animation = tween(1100, easing = FastOutSlowInEasing),
                repeatMode = RepeatMode.Reverse,
            ),
            label = "pulseAlpha",
        ).value
    } else {
        1f
    }
    Box(
        modifier = modifier
            .size(size)
            .alpha(alpha)
            .clip(CircleShape)
            .background(color),
    )
}

@Composable
fun InstrumentStatusIcon(
    status: SessionStatus,
    isCompleted: Boolean,
    color: Color,
    size: Dp = 12.dp,
) {
    when {
        isCompleted -> Icon(
            imageVector = Icons.Rounded.Check,
            contentDescription = null,
            tint = color,
            modifier = Modifier.size(size),
        )
        status == SessionStatus.WAITING_INPUT -> Icon(
            imageVector = Icons.Rounded.FrontHand,
            contentDescription = null,
            tint = color,
            modifier = Modifier.size(size),
        )
        status == SessionStatus.ERROR -> Icon(
            imageVector = Icons.Rounded.WarningAmber,
            contentDescription = null,
            tint = color,
            modifier = Modifier.size(size),
        )
        status == SessionStatus.STALE -> Icon(
            imageVector = Icons.Rounded.Schedule,
            contentDescription = null,
            tint = color,
            modifier = Modifier.size(size),
        )
        status == SessionStatus.RUNNING -> PulsingDot(
            color = color,
            active = true,
            size = (size - 3.dp).coerceAtLeast(7.dp),
        )
        else -> Box(
            modifier = Modifier
                .size((size - 4.dp).coerceAtLeast(6.dp))
                .clip(CircleShape)
                .background(color),
        )
    }
}

@DrawableRes
fun agentBrandIconRes(
    agent: AgentKind,
    surface: AgentSurface? = null,
    harnessName: String? = null,
): Int? = when (agent) {
    AgentKind.ANTIGRAVITY -> R.drawable.ic_agent_antigravity
    AgentKind.CLAUDE -> R.drawable.ic_agent_claude
    AgentKind.GROK -> {
        val h = harnessName?.lowercase()
        when {
            h != null && h.contains("cursor") -> R.drawable.ic_agent_cursor
            h != null && h.contains("grok") && !h.contains("cursor") -> R.drawable.ic_agent_grok
            surface == AgentSurface.CLI -> R.drawable.ic_agent_grok
            else -> R.drawable.ic_agent_cursor
        }
    }
    AgentKind.CODEX -> R.drawable.ic_agent_codex
    AgentKind.GEMINI -> R.drawable.ic_agent_gemini
    AgentKind.OPENCODE -> R.drawable.ic_agent_opencode
    AgentKind.WINDSURF -> R.drawable.ic_agent_windsurf
    AgentKind.CLINE -> R.drawable.ic_agent_cline
    AgentKind.CUSTOM -> null
}

@Composable
fun SessionAgentInlineGlyph(
    session: SessionSnapshot,
    tint: Color,
    size: Dp = 13.dp,
    modifier: Modifier = Modifier,
) {
    val iconRes = agentBrandIconRes(
        agent = session.agent,
        surface = session.surface,
        harnessName = session.harnessDisplayName,
    )
    if (iconRes != null) {
        Icon(
            painter = painterResource(id = iconRes),
            contentDescription = null,
            tint = tint,
            modifier = modifier.size(size),
        )
    } else {
        Text(
            text = session.harnessBadge,
            color = tint,
            style = HerdallTextRoles.label,
            fontFamily = FontFamily.Monospace,
            fontWeight = FontWeight.Bold,
            modifier = modifier,
        )
    }
}

@Composable
fun AgentMark(agent: AgentKind, modifier: Modifier = Modifier) {
    val palette = LocalHerdallPalette.current
    BadgeMark(
        shortTag = agent.shortTag,
        tint = agentColor(agent, palette),
        iconRes = agentBrandIconRes(agent),
        modifier = modifier,
    )
}

@Composable
fun BadgeMark(
    shortTag: String,
    tint: Color,
    modifier: Modifier = Modifier,
    @DrawableRes iconRes: Int? = null,
    boxSize: Dp = 34.dp,
    iconSize: Dp = 18.dp,
    cornerRadius: Dp = 9.dp,
) {
    Box(
        modifier = modifier
            .size(boxSize)
            .clip(RoundedCornerShape(cornerRadius))
            .background(tint.copy(alpha = 0.14f))
            .border(1.dp, tint.copy(alpha = 0.30f), RoundedCornerShape(cornerRadius)),
        contentAlignment = Alignment.Center,
    ) {
        if (iconRes != null) {
            Icon(
                painter = painterResource(id = iconRes),
                contentDescription = null,
                tint = tint,
                modifier = Modifier.size(iconSize),
            )
        } else {
            Text(
                text = shortTag,
                color = tint,
                style = HerdallTextRoles.counter,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.Bold,
            )
        }
    }
}


@Composable
fun StageSubtitleRow(
    session: SessionSnapshot,
    modifier: Modifier = Modifier,
    showGlyph: Boolean = true,
    glyphSize: Dp = 13.5.dp,
    fontSize: androidx.compose.ui.unit.TextUnit = 12.5.sp,
) {
    val palette = LocalHerdallPalette.current
    val agentLabel = session.stageSubtitleAgent
    val branchLabel = session.stageSubtitleBranch
    val modelLabel = session.stageSubtitleModel
    val a11yLabel = remember(agentLabel, branchLabel, modelLabel, session.run?.currentNode, session.gitBranch) {
        buildList {
            add(agentLabel)
            if (branchLabel != null) {
                val node = session.run?.currentNode?.trim()?.takeIf { it.isNotEmpty() }
                val git = session.gitBranch?.trim()?.takeIf { it.isNotEmpty() }
                when {
                    node != null && node == branchLabel -> add("node $branchLabel")
                    git != null && git == branchLabel -> add("branch $branchLabel")
                    else -> add(branchLabel)
                }
            }
            if (modelLabel != null) {
                add("model $modelLabel")
            }
        }.joinToString(", ")
    }

    Row(
        modifier = modifier.clearAndSetSemantics {
            contentDescription = a11yLabel
        },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        if (showGlyph) {
            SessionAgentInlineGlyph(
                session = session,
                tint = sessionAccentColor(session, palette),
                size = glyphSize,
            )
        }
        Text(
            text = agentLabel,
            fontSize = fontSize,
            fontWeight = FontWeight.Medium,
            color = palette.textMuted,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
        )
        if (branchLabel != null) {
            Text(
                text = "·",
                fontSize = fontSize,
                fontWeight = FontWeight.Medium,
                color = palette.textMuted,
                maxLines = 1,
                softWrap = false,
            )
            Text(
                text = branchLabel,
                fontSize = fontSize,
                fontWeight = FontWeight.Medium,
                color = palette.textMuted,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.MiddleEllipsis,
            )
        }
        if (modelLabel != null) {
            Text(
                text = "·",
                fontSize = fontSize,
                fontWeight = FontWeight.Medium,
                color = palette.textMuted,
                maxLines = 1,
                softWrap = false,
            )
            Text(
                text = modelLabel,
                fontSize = 11.5.sp,
                fontWeight = FontWeight.Medium,
                fontFamily = FontFamily.Monospace,
                color = palette.textMuted,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
                style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                modifier = Modifier.weight(1f, fill = false),
            )
        }
    }
}


/** Small approval-posture pill ("Edits auto-approved", "Approvals off"); hidden for the default. */
@Composable
internal fun ApprovalPosturePill(session: SessionSnapshot, modifier: Modifier = Modifier) {
    val palette = LocalHerdallPalette.current
    val label = session.approvalPostureBadge ?: return
    val tint = when (session.approvalPosture?.postureKind) {
        ApprovalPostureKind.UNGATED, ApprovalPostureKind.EDITS_AUTO -> palette.waiting
        else -> palette.antigravity
    }
    Text(
        text = label.uppercase(),
        style = HerdallTextRoles.caption,
        fontWeight = FontWeight.Bold,
        fontFamily = FontFamily.Monospace,
        color = tint,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier
            .clip(RoundedCornerShape(5.dp))
            .background(tint.copy(alpha = palette.pillTintAlpha))
            .padding(horizontal = 5.dp, vertical = 2.dp)
            .semantics { contentDescription = "Approval mode: $label" },
    )
}

