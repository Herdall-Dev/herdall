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
fun RhythmSparkBar(
    rhythm: List<PulseOutcome>,
    lastBeatMs: Long,
    nowMs: Long,
    modifier: Modifier = Modifier,
    showAge: Boolean = true,
) {
    val palette = LocalHerdallPalette.current
    val slots = 14
    val recent = rhythm.takeLast(slots)
    val padCount = (slots - recent.size).coerceAtLeast(0)

    fun barColor(o: PulseOutcome): Color = when (o) {
        PulseOutcome.OK -> palette.running
        PulseOutcome.WARN -> palette.waiting
        PulseOutcome.ERROR -> palette.error
    }

    Row(
        modifier = modifier.semantics(mergeDescendants = true) {
            contentDescription = "Heartbeat history, ${recent.size} recent pulses"
        },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier.height(18.dp),
            verticalAlignment = Alignment.Bottom,
            horizontalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            repeat(padCount) {
                Box(
                    modifier = Modifier
                        .width(4.dp)
                        .height(6.dp)
                        .clip(RoundedCornerShape(2.dp))
                        .background(palette.track),
                )
            }
            recent.forEachIndexed { idx, outcome ->
                val isNewest = idx == recent.lastIndex
                val barH = when {
                    isNewest -> 18.dp
                    outcome == PulseOutcome.WARN || outcome == PulseOutcome.ERROR -> 14.dp
                    else -> 11.dp
                }
                Box(
                    modifier = Modifier
                        .width(4.dp)
                        .height(barH)
                        .clip(RoundedCornerShape(2.dp))
                        .background(barColor(outcome)),
                )
            }
        }
        if (showAge && lastBeatMs > 0L) {
            Text(
                text = formatElapsed(lastBeatMs, nowMs),
                fontSize = 11.5.sp,
                fontFamily = FontFamily.Monospace,
                color = palette.textMuted,
                style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
            )
        }
    }
}

@Composable
fun RunMetricsRow(
    metrics: Map<String, String>,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    val entries = remember(metrics) { metrics.entries.take(3) }
    Row(
        modifier = modifier,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        entries.forEach { (k, v) ->
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                modifier = Modifier
                    .clip(RoundedCornerShape(7.dp))
                    .background(palette.surfaceElevated)
                    .border(1.dp, palette.hairline, RoundedCornerShape(7.dp))
                    .padding(horizontal = 9.dp, vertical = 5.dp),
            ) {
                Text(text = k, style = HerdallTextRoles.label, color = palette.textMuted)
                Text(
                    text = v,
                    style = HerdallTextRoles.counter,
                    fontWeight = FontWeight.SemiBold,
                    fontFamily = FontFamily.Monospace,
                    color = palette.textPrimary,
                )
            }
        }
    }
}

/** Compact top hairline strip displaying remaining account quotas (hidden completely when empty). */
@Composable
fun InstrumentQuotaStrip(
    quotas: List<AgentQuota>,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    val nowMs = rememberNowEpochMs(periodMs = 60_000L)
    val visible = remember(quotas, nowMs) {
        quotas.mapNotNull { q ->
            val active = q.visibleWindows(nowMs)
            if (active.isEmpty()) null else q.copy(windows = active)
        }
    }
    if (visible.isEmpty()) return

    Column(modifier = modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(34.dp)
                .background(palette.inset)
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = 18.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            visible.forEachIndexed { idx, quota ->
                if (idx > 0) {
                    Box(
                        modifier = Modifier
                            .width(1.dp)
                            .height(13.dp)
                            .background(palette.hairlineStrong),
                    )
                }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier.clearAndSetSemantics {
                        contentDescription = quota.accessibilityDescription(nowMs)
                    },
                ) {
                    val iconRes = agentBrandIconRes(quota.agent)
                    if (iconRes != null) {
                        Icon(
                            painter = painterResource(id = iconRes),
                            contentDescription = null,
                            tint = agentColor(quota.agent, palette),
                            modifier = Modifier.size(12.5.dp),
                        )
                    } else {
                        Text(
                            text = quota.agent.shortTag,
                            style = HerdallTextRoles.caption,
                            fontWeight = FontWeight.Bold,
                            fontFamily = FontFamily.Monospace,
                            color = agentColor(quota.agent, palette),
                        )
                    }

                    quota.windows.forEachIndexed { wIdx, win ->
                        if (wIdx > 0) {
                            Text(
                                text = "·",
                                style = HerdallTextRoles.label,
                                color = palette.textMuted,
                            )
                        }
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(3.5.dp),
                        ) {
                            Text(
                                text = win.displayLabel,
                                style = HerdallTextRoles.caption,
                                fontWeight = FontWeight.Medium,
                                fontFamily = FontFamily.Monospace,
                                color = palette.textMuted,
                            )
                            Text(
                                text = "${win.remainingPct}%",
                                fontSize = 11.5.sp,
                                fontWeight = FontWeight.SemiBold,
                                fontFamily = FontFamily.Monospace,
                                color = quotaTone(win.remainingPct, palette),
                                style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                            )
                            val cd = win.formattedResetCountdown(nowMs)
                            if (cd != null) {
                                Text(
                                    text = "($cd)",
                                    fontSize = 11.sp,
                                    fontFamily = FontFamily.Monospace,
                                    color = palette.textMuted,
                                    style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                                )
                            }
                        }
                    }
                }
            }
        }
        HorizontalDivider(thickness = 1.dp, color = palette.hairline)
    }
}

/** Unified Dual-Rail Runway inside InstrumentStageView: Context (L->R used) + Quota (R->L left) + Fleet drawer. */
@Composable
fun InstrumentRunwayBar(
    session: SessionSnapshot,
    quotas: List<AgentQuota>,
    nowMs: Long,
    showHandoffNudge: Boolean = true,
    onRequestHandoff: ((AgentKind?) -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    val reducedMotion = rememberReducedMotion()
    var showFleetDrawer by remember(session.sessionKey) { mutableStateOf(false) }

    val visibleQuotas = remember(quotas, nowMs) {
        quotas.mapNotNull { q ->
            val active = q.visibleWindows(nowMs)
            if (active.isEmpty()) null else q.copy(windows = active)
        }
    }
    val matchedQuota = remember(session.quotaObserved, session.agent, visibleQuotas) {
        if (session.quotaObserved) visibleQuotas.firstOrNull { it.agent == session.agent } else null
    }
    val bindingWin = remember(matchedQuota, nowMs) { matchedQuota?.bindingWindow(nowMs) }
    val usage = session.usage
    val showContext = usage != null && usage.hasDisplayableData
    val showLimitHit = bindingWin == null && session.isQuotaLimitError
    val handoffSignal = remember(showHandoffNudge, session, visibleQuotas, nowMs) {
        if (showHandoffNudge) session.proactiveHandoffSignal(visibleQuotas, nowMs, 25) else null
    }

    if (!showContext && bindingWin == null && !showLimitHit && (onRequestHandoff == null || handoffSignal == null)) return

    Column(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(palette.surface)
            .border(1.dp, palette.hairline, RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (usage != null && showContext) {
            ContextRailRow(usage = usage, reducedMotion = reducedMotion)
        }

        if (matchedQuota != null && bindingWin != null) {
            QuotaRailRow(
                quota = matchedQuota,
                window = bindingWin,
                nowMs = nowMs,
                expanded = showFleetDrawer,
                canExpand = visibleQuotas.isNotEmpty(),
                reducedMotion = reducedMotion,
                onToggle = {
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    showFleetDrawer = !showFleetDrawer
                },
            )
        } else if (showLimitHit) {
            LimitHitRailRow(
                session = session,
                expanded = showFleetDrawer,
                canExpand = visibleQuotas.isNotEmpty(),
                reducedMotion = reducedMotion,
                onToggle = {
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    showFleetDrawer = !showFleetDrawer
                },
            )
        }

        if (showHandoffNudge && onRequestHandoff != null && handoffSignal != null) {
            val nudgeTint = if (handoffSignal.isCritical) palette.error else palette.waiting
            Surface(
                shape = RoundedCornerShape(10.dp),
                color = nudgeTint.copy(alpha = 0.11f),
                border = BorderStroke(1.dp, nudgeTint.copy(alpha = 0.34f)),
                onClick = {
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    onRequestHandoff(null)
                },
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.SwapHoriz,
                        contentDescription = null,
                        tint = nudgeTint,
                        modifier = Modifier.size(16.dp),
                    )
                    Text(
                        text = handoffSignal.nudgeLabel,
                        style = HerdallTextRoles.bodySmall,
                        fontWeight = FontWeight.SemiBold,
                        color = palette.textPrimary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Icon(
                        imageVector = Icons.Rounded.ChevronRight,
                        contentDescription = null,
                        tint = palette.textSecondary,
                        modifier = Modifier.size(16.dp),
                    )
                }
            }
        }

        AnimatedVisibility(
            visible = showFleetDrawer && visibleQuotas.isNotEmpty(),
            enter = if (reducedMotion) fadeIn(tween(0)) else fadeIn(tween(180)) + expandVertically(tween(220)),
            exit = if (reducedMotion) fadeOut(tween(0)) else fadeOut(tween(130)) + shrinkVertically(tween(150)),
        ) {
            FleetRunwayDrawer(
                activeAgent = session.agent,
                quotas = visibleQuotas,
                nowMs = nowMs,
            )
        }
    }
}

@Composable
private fun ContextRailRow(
    usage: SessionUsage,
    reducedMotion: Boolean,
) {
    val palette = LocalHerdallPalette.current
    val pct = usage.contextUsedPct?.coerceIn(0, 100)
    val tone = if (pct != null) contextTone(pct, palette) else palette.textSecondary
    val targetFraction = if (pct != null) pct / 100f else 0f
    val animatedFraction by animateFloatAsState(
        targetValue = targetFraction,
        animationSpec = if (reducedMotion) tween(0) else tween(250, easing = FastOutSlowInEasing),
        label = "contextRailFill",
    )

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clearAndSetSemantics {
                contentDescription = usage.accessibilityDescription
            },
        verticalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = "CONTEXT",
                style = HerdallTextRoles.caption,
                fontWeight = FontWeight.SemiBold,
                letterSpacing = 0.7.sp,
                color = palette.textMuted,
            )

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                if (pct != null) {
                    Text(
                        text = "$pct% used",
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Bold,
                        fontFamily = FontFamily.Monospace,
                        color = tone,
                        maxLines = 1,
                        style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                    )
                }
                val tokens = usage.formattedTokensSummary
                if (tokens != null) {
                    if (pct != null) {
                        Text(text = "·", style = HerdallTextRoles.label, color = palette.textMuted)
                    }
                    Text(
                        text = tokens,
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.Medium,
                        fontFamily = FontFamily.Monospace,
                        color = palette.textSecondary,
                        maxLines = 1,
                        style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                    )
                }
                val cost = usage.formattedCost
                if (cost != null) {
                    if (pct != null || tokens != null) {
                        Text(text = "·", style = HerdallTextRoles.label, color = palette.textMuted)
                    }
                    Text(
                        text = cost,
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

        if (pct != null) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(4.dp)
                    .clip(RoundedCornerShape(2.dp))
                    .background(palette.track),
            ) {
                if (pct > 0) {
                    Box(
                        modifier = Modifier
                            .fillMaxHeight()
                            .fillMaxWidth(animatedFraction.coerceAtLeast(0.02f))
                            .clip(RoundedCornerShape(2.dp))
                            .background(tone),
                    )
                }
            }
        }
    }
}

@Composable
private fun QuotaRailRow(
    quota: AgentQuota,
    window: QuotaWindow,
    nowMs: Long,
    expanded: Boolean,
    canExpand: Boolean,
    reducedMotion: Boolean,
    onToggle: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val pct = window.remainingPct.coerceIn(0, 100)
    val stale = quota.isStale(nowMs)
    val tone = if (stale) palette.textSecondary else quotaTone(pct, palette)
    val glyphPrefix = when {
        stale -> ""
        pct <= 10 -> "▲ "
        pct <= 25 -> "! "
        else -> ""
    }
    val trailingMeta = quota.staleAgeLabel(nowMs) ?: window.formattedResetCountdown(nowMs)?.let { "↻ $it" }
    val animatedFraction by animateFloatAsState(
        targetValue = pct / 100f,
        animationSpec = if (reducedMotion) tween(0) else tween(250, easing = FastOutSlowInEasing),
        label = "quotaRailFill",
    )
    val chevronRot by animateFloatAsState(
        targetValue = if (expanded) 180f else 0f,
        animationSpec = if (reducedMotion) tween(0) else tween(200),
        label = "quotaChevron",
    )

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clickable(enabled = canExpand, role = Role.Button, onClick = onToggle)
            .clearAndSetSemantics {
                contentDescription = "${quota.accessibilityDescription(nowMs)}. ${if (expanded) "Hide" else "Show"} fleet quotas"
            }
            .padding(vertical = 4.dp),
        verticalArrangement = Arrangement.Center,
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                modifier = Modifier.weight(1f, fill = false),
            ) {
                val iconRes = agentBrandIconRes(quota.agent)
                if (iconRes != null) {
                    Icon(
                        painter = painterResource(id = iconRes),
                        contentDescription = null,
                        tint = agentColor(quota.agent, palette),
                        modifier = Modifier.size(12.dp),
                    )
                }
                Text(
                    text = "${quota.agent.displayName.uppercase()} ${window.displayLabel.uppercase()}",
                    style = HerdallTextRoles.caption,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 0.6.sp,
                    color = palette.textMuted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (canExpand) {
                    Icon(
                        imageVector = Icons.Rounded.ExpandMore,
                        contentDescription = null,
                        tint = palette.textMuted,
                        modifier = Modifier
                            .size(14.dp)
                            .rotate(chevronRot),
                    )
                }
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                Text(
                    text = "$glyphPrefix$pct% left",
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Bold,
                    fontFamily = FontFamily.Monospace,
                    color = tone,
                    maxLines = 1,
                    style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                )
                if (trailingMeta != null) {
                    Text(text = "·", style = HerdallTextRoles.label, color = palette.textMuted)
                    Text(
                        text = trailingMeta,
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

        Spacer(Modifier.height(5.dp))

        // Fuel rail fills Left-to-Right to match Context and standard battery/quota gauges.
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(4.dp)
                .clip(RoundedCornerShape(2.dp))
                .background(palette.track),
            contentAlignment = Alignment.CenterStart,
        ) {
            if (pct > 0) {
                Box(
                    modifier = Modifier
                        .fillMaxHeight()
                        .fillMaxWidth(animatedFraction.coerceAtLeast(0.02f))
                        .clip(RoundedCornerShape(2.dp))
                        .background(if (stale) palette.textMuted.copy(alpha = 0.45f) else tone),
                )
            }
        }
    }
}

@Composable
private fun LimitHitRailRow(
    session: SessionSnapshot,
    expanded: Boolean,
    canExpand: Boolean,
    reducedMotion: Boolean,
    onToggle: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val chevronRot by animateFloatAsState(
        targetValue = if (expanded) 180f else 0f,
        animationSpec = if (reducedMotion) tween(0) else tween(200),
        label = "limitChevron",
    )

    val limitReachedLabel = stringResource(R.string.quota_limit_reached)
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clickable(enabled = canExpand, role = Role.Button, onClick = onToggle)
            .clearAndSetSemantics {
                contentDescription = "${session.agent.displayName} $limitReachedLabel"
            }
            .padding(vertical = 4.dp),
        verticalArrangement = Arrangement.Center,
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                val iconRes = agentBrandIconRes(
                    agent = session.agent,
                    surface = session.surface,
                    harnessName = session.stageSubtitleAgent,
                )
                if (iconRes != null) {
                    Icon(
                        painter = painterResource(id = iconRes),
                        contentDescription = null,
                        tint = agentColor(session.agent, palette),
                        modifier = Modifier.size(12.dp),
                    )
                }
                Text(
                    text = session.stageSubtitleAgent.uppercase(),
                    style = HerdallTextRoles.caption,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 0.6.sp,
                    color = palette.textMuted,
                    maxLines = 1,
                )
                if (canExpand) {
                    Icon(
                        imageVector = Icons.Rounded.ExpandMore,
                        contentDescription = null,
                        tint = palette.textMuted,
                        modifier = Modifier
                            .size(14.dp)
                            .rotate(chevronRot),
                    )
                }
            }

            Text(
                text = "▲ $limitReachedLabel",
                style = HerdallTextRoles.counter,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
                color = palette.error,
                maxLines = 1,
            )
        }

        Spacer(Modifier.height(5.dp))

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(3.dp)
                .clip(RoundedCornerShape(1.5.dp))
                .background(palette.error.copy(alpha = palette.pillTintAlpha))
                .border(1.dp, palette.error.copy(alpha = 0.6f), RoundedCornerShape(1.5.dp)),
        )
    }
}

@Composable
private fun FleetRunwayDrawer(
    activeAgent: AgentKind,
    quotas: List<AgentQuota>,
    nowMs: Long,
) {
    val palette = LocalHerdallPalette.current
    val sorted = remember(quotas, activeAgent) {
        quotas.sortedWith(
            compareByDescending<AgentQuota> { it.agent == activeAgent }
                .thenBy { it.agent.displayName },
        )
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(9.dp))
            .background(palette.inset)
            .border(1.dp, palette.hairline, RoundedCornerShape(9.dp))
            .padding(horizontal = 12.dp, vertical = 9.dp),
        verticalArrangement = Arrangement.spacedBy(7.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "FLEET RUNWAY",
                style = HerdallTextRoles.caption,
                fontWeight = FontWeight.SemiBold,
                letterSpacing = 0.7.sp,
                color = palette.textMuted,
            )
            Text(
                text = "${sorted.size} observed",
                fontSize = 11.sp,
                fontFamily = FontFamily.Monospace,
                color = palette.textMuted,
                style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
            )
        }

        sorted.forEach { q ->
            val stale = q.isStale(nowMs)
            // Agent and readings share a line while both fit; otherwise the readings move under the
            // agent (and wrap window by window), so the agent name is never squeezed to zero width.
            SeparatedFlowRow(
                items = listOf(
                    {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            val iconRes = agentBrandIconRes(q.agent)
                            if (iconRes != null) {
                                Icon(
                                    painter = painterResource(id = iconRes),
                                    contentDescription = null,
                                    tint = agentColor(q.agent, palette),
                                    modifier = Modifier.size(12.dp),
                                )
                            }
                            Text(
                                text = q.agent.displayName,
                                style = HerdallTextRoles.counter,
                                fontWeight = if (q.agent == activeAgent) FontWeight.SemiBold else FontWeight.Medium,
                                color = palette.textPrimary,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f, fill = false),
                            )
                            if (q.agent == activeAgent) {
                                Text(
                                    text = "ACTIVE",
                                    style = HerdallTextRoles.caption,
                                    fontWeight = FontWeight.Bold,
                                    fontFamily = FontFamily.Monospace,
                                    color = palette.antigravity,
                                    maxLines = 1,
                                    modifier = Modifier
                                        .clip(RoundedCornerShape(4.dp))
                                        .background(palette.antigravity.copy(alpha = palette.pillTintAlpha))
                                        .padding(horizontal = 5.dp, vertical = 1.5.dp),
                                )
                            }
                        }
                    },
                    {
                        QuotaWindowReadings(
                            quota = q,
                            stale = stale,
                            nowMs = nowMs,
                            labelSize = 10.5.sp,
                            valueSize = 11.sp,
                            valueWeight = FontWeight.SemiBold,
                            spacing = 5.dp,
                            innerSpacing = 2.5.dp,
                        )
                    },
                ),
                modifier = Modifier
                    .fillMaxWidth()
                    .clearAndSetSemantics {
                        contentDescription = q.accessibilityDescription(nowMs)
                    },
                spacing = 8.dp,
                lineSpacing = 3.dp,
                alignLastItemToEnd = true,
            )
        }
    }
}

/**
 * One agent's quota readings ("5h 76% (2h 14m) · 7d 58% (3d 6h) · Monthly spend 64% (12d)"): one
 * line while they fit, otherwise window by window, and a window's label, percentage and countdown
 * wrap as units at the largest font scales. Every text stays on one line (no character-by-character
 * wrapping); the row's caller supplies the accessible description.
 */
@Composable
internal fun QuotaWindowReadings(
    quota: AgentQuota,
    stale: Boolean,
    nowMs: Long,
    labelSize: androidx.compose.ui.unit.TextUnit,
    valueSize: androidx.compose.ui.unit.TextUnit,
    valueWeight: FontWeight,
    spacing: Dp,
    innerSpacing: Dp,
) {
    val palette = LocalHerdallPalette.current
    val tnum = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum")
    val items = buildList<@Composable () -> Unit> {
        quota.windows.forEach { w ->
            add {
                val countdown = if (stale) null else w.formattedResetCountdown(nowMs)
                SeparatedFlowRow(
                    items = buildList {
                        add {
                            Text(
                                text = w.displayLabel,
                                fontSize = labelSize,
                                fontFamily = FontFamily.Monospace,
                                color = palette.textMuted,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        add {
                            Text(
                                text = "${w.remainingPct}%",
                                fontSize = valueSize,
                                fontWeight = valueWeight,
                                fontFamily = FontFamily.Monospace,
                                color = if (stale) palette.textSecondary else quotaTone(w.remainingPct, palette),
                                maxLines = 1,
                                style = tnum,
                            )
                        }
                        if (countdown != null) {
                            add {
                                Text(
                                    text = "($countdown)",
                                    fontSize = labelSize,
                                    fontFamily = FontFamily.Monospace,
                                    color = palette.textMuted,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    style = tnum,
                                )
                            }
                        }
                    },
                    spacing = innerSpacing,
                    lineSpacing = 0.dp,
                )
            }
        }
        val age = quota.staleAgeLabel(nowMs)
        if (age != null) {
            add {
                Text(
                    text = age,
                    fontSize = labelSize,
                    fontFamily = FontFamily.Monospace,
                    color = palette.textMuted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    style = tnum,
                )
            }
        }
    }
    SeparatedFlowRow(
        items = items,
        spacing = spacing,
        lineSpacing = 2.dp,
        separator = { Text(text = "·", fontSize = labelSize, color = palette.textMuted) },
    )
}

@Composable
fun InstrumentAdvisoryBanner(
    advisories: List<SessionAdvisory>,
    sessionKey: String = "",
    onSelectRelated: ((String) -> Unit)? = null,
    onRequestHandoff: ((AgentKind?) -> Unit)? = null,
    onRequestBrake: (() -> Unit)? = null,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    var showAll by remember(sessionKey) { mutableStateOf(false) }
    val ordered = remember(advisories) {
        advisories.sortedByDescending {
            when (it.severity) {
                AdvisorySeverity.CRITICAL -> 3
                AdvisorySeverity.WARNING -> 2
                AdvisorySeverity.INFO -> 1
            }
        }
    }
    LaunchedEffect(ordered.size) {
        if (ordered.size <= 1) {
            showAll = false
        }
    }
    val visible = if (ordered.size > 1 && !showAll) ordered.take(1) else ordered
    val hiddenCount = (ordered.size - visible.size).coerceAtLeast(0)
    val hasCriticalHidden = ordered.drop(1).any { it.severity == AdvisorySeverity.CRITICAL }
    val toggleTint = if (hasCriticalHidden) palette.error else palette.waiting

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        visible.forEach { adv ->
            val isCritical = adv.severity == AdvisorySeverity.CRITICAL
            val tint = if (isCritical) palette.error else palette.waiting
            val badge = when (adv.kind) {
                AdvisoryKind.FILE_COLLISION -> "FILE COLLISION"
                AdvisoryKind.REPO_CONCURRENT_EDIT -> "CONCURRENT EDIT"
                AdvisoryKind.FIX_LOOP -> "FIX LOOP"
                AdvisoryKind.TOOL_STALL -> "STALLED TOOL"
                AdvisoryKind.CONTEXT_ROT -> "CONTEXT ROT"
            }
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(14.dp))
                    .background(tint.copy(alpha = if (palette.isDark) 0.11f else 0.08f))
                    .border(1.dp, tint.copy(alpha = 0.34f), RoundedCornerShape(14.dp))
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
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
                            imageVector = Icons.Rounded.WarningAmber,
                            contentDescription = null,
                            tint = tint,
                            modifier = Modifier.size(14.dp),
                        )
                        Text(
                            text = badge,
                            style = HerdallTextRoles.caption,
                            fontWeight = FontWeight.Bold,
                            letterSpacing = 0.6.sp,
                            color = tint,
                        )
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                        val sibling = adv.relatedSessions.firstOrNull()
                        if (sibling != null && onSelectRelated != null) {
                            Text(
                                text = stringResource(R.string.advisory_inspect_other),
                                style = HerdallTextRoles.label,
                                fontWeight = FontWeight.SemiBold,
                                color = tint,
                                modifier = Modifier
                                    .clickable(role = Role.Button) { onSelectRelated(sibling) }
                                    .padding(horizontal = 4.dp, vertical = 2.dp),
                            )
                        } else if (adv.kind == AdvisoryKind.CONTEXT_ROT && onRequestHandoff != null) {
                            Text(
                                text = stringResource(R.string.steer_mode_handoff),
                                style = HerdallTextRoles.label,
                                fontWeight = FontWeight.SemiBold,
                                color = tint,
                                modifier = Modifier
                                    .clickable(role = Role.Button) { onRequestHandoff(null) }
                                    .padding(horizontal = 4.dp, vertical = 2.dp),
                            )
                        }
                        if ((adv.kind == AdvisoryKind.FIX_LOOP || adv.kind == AdvisoryKind.TOOL_STALL || adv.kind == AdvisoryKind.FILE_COLLISION) && onRequestBrake != null) {
                            Text(
                                text = stringResource(R.string.advisory_pause_turn),
                                style = HerdallTextRoles.label,
                                fontWeight = FontWeight.SemiBold,
                                color = palette.error,
                                modifier = Modifier
                                    .clickable(role = Role.Button) { onRequestBrake() }
                                    .padding(horizontal = 4.dp, vertical = 2.dp),
                            )
                        }
                    }
                }
                Text(
                    text = adv.title,
                    style = HerdallTextRoles.bodySmall,
                    fontWeight = FontWeight.SemiBold,
                    color = palette.textPrimary,
                )
                adv.detail?.takeIf { it.isNotBlank() }?.let { det ->
                    Text(
                        text = det,
                        style = HerdallTextRoles.counter,
                        lineHeight = 17.sp,
                        color = palette.textSecondary,
                    )
                }
            }
        }
        if (ordered.size > 1) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(toggleTint.copy(alpha = palette.pillTintAlpha))
                    .border(1.dp, toggleTint.copy(alpha = 0.30f), RoundedCornerShape(10.dp))
                    .clickable(role = Role.Button) {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        showAll = !showAll
                    }
                    .padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = if (showAll) {
                        "Hide extra advisories"
                    } else {
                        "+$hiddenCount more ${if (hiddenCount == 1) "advisory" else "advisories"}"
                    },
                    style = HerdallTextRoles.counter,
                    fontWeight = FontWeight.SemiBold,
                    color = toggleTint,
                )
                Icon(
                    imageVector = if (showAll) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                    contentDescription = null,
                    tint = toggleTint,
                    modifier = Modifier.size(16.dp),
                )
            }
        }
    }
}

