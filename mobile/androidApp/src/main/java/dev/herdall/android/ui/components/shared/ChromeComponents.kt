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
fun InstrumentTopBar(
    hostName: String,
    connection: ConnectionState,
    paired: Boolean,
    hostCount: Int = 1,
    isDemoMode: Boolean = false,
    showBoardToggle: Boolean = false,
    isBoardMode: Boolean = false,
    showFlightLogToggle: Boolean = false,
    isFlightLogMode: Boolean = false,
    alertCount: Int = 0,
    hasWaitingAlert: Boolean = false,
    onToggleBoard: () -> Unit = {},
    onToggleFlightLog: () -> Unit = {},
    onOpenAlerts: () -> Unit = {},
    onOpenPair: () -> Unit,
    onOpenFleetSwitcher: () -> Unit = onOpenPair,
    onExitDemoAndPair: () -> Unit = {},
    onRetry: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    val reducedMotion = rememberReducedMotion()

    val isReconnecting = !isDemoMode && connection is ConnectionState.Reconnecting
    val dotColor = when {
        isDemoMode -> palette.antigravity
        connection is ConnectionState.Connected -> palette.running
        connection is ConnectionState.Connecting || connection is ConnectionState.Reconnecting -> palette.waiting
        connection is ConnectionState.Revoked -> palette.error
        else -> palette.textMuted
    }
    val dotPulsing = isDemoMode ||
        connection is ConnectionState.Connected ||
        connection is ConnectionState.Connecting ||
        connection is ConnectionState.Reconnecting

    val label = when {
        isDemoMode -> "Demo Mode"
        connection is ConnectionState.Connected -> hostName.ifBlank { connection.host }
        connection is ConnectionState.HostOffline -> hostName.ifBlank { connection.hostName }
        connection is ConnectionState.Connecting -> "Connecting…"
        connection is ConnectionState.Reconnecting -> "Reconnecting…"
        connection is ConnectionState.Revoked -> "Access Revoked"
        else -> "Herdall"
    }
    val transportTag: String? = when {
        isDemoMode -> "PAIR"
        connection is ConnectionState.Connected -> connection.transport.plainDisplayLabel
        connection is ConnectionState.HostOffline -> "OFFLINE"
        connection is ConnectionState.Reconnecting -> "RETRY"
        connection is ConnectionState.Revoked -> "REVOKED"
        else -> null
    }

    val hostInteraction = remember { MutableInteractionSource() }
    val hostScale = rememberPressScale(hostInteraction, reducedMotion)

    Column(modifier = Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            val showFleetChevron = paired && !isDemoMode && hostCount >= 2
            val hostPillDescription = when {
                isDemoMode -> "Demo Mode. Tap to pair a host."
                isReconnecting -> "Reconnecting to $label. Tap to retry."
                showFleetChevron -> "Active host $label, $hostCount paired hosts. Tap to switch hosts."
                else -> "Host $label${transportTag?.let { ", $it" }.orEmpty()}. Tap to open host settings."
            }
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier
                    .weight(1f, fill = false)
                    .heightIn(min = 48.dp)
                    .scale(hostScale)
                    .clip(RoundedCornerShape(10.dp))
                    .clickable(
                        interactionSource = hostInteraction,
                        indication = null,
                        role = Role.Button,
                    ) {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        when {
                            isDemoMode -> onExitDemoAndPair()
                            isReconnecting -> onRetry()
                            showFleetChevron -> onOpenFleetSwitcher()
                            else -> onOpenPair()
                        }
                    }
                    .clearAndSetSemantics {
                        contentDescription = hostPillDescription
                    }
                    .padding(end = 6.dp),
            ) {
                PulsingDot(color = dotColor, active = dotPulsing, size = 8.dp)
                Text(
                    text = label,
                    style = HerdallTextRoles.body,
                    fontWeight = FontWeight.SemiBold,
                    color = when {
                        isDemoMode -> palette.antigravity
                        isReconnecting -> palette.waiting
                        else -> palette.textPrimary
                    },
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (transportTag != null) {
                    // At large font scales the label takes the room first and the tag gives way;
                    // one line only, so a squeezed tag never wraps letter by letter and
                    // stretches the bar.
                    Text(
                        text = transportTag,
                        style = HerdallTextRoles.label,
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Clip,
                        color = if (isDemoMode) palette.antigravity else palette.textMuted,
                        modifier = Modifier
                            .clip(RoundedCornerShape(5.dp))
                            .background(
                                if (isDemoMode) palette.antigravity.copy(alpha = 0.14f)
                                else palette.surfaceElevated,
                            )
                            .padding(horizontal = 6.dp, vertical = 2.dp),
                    )
                }
                if (showFleetChevron && !isReconnecting) {
                    Icon(
                        imageVector = Icons.Rounded.UnfoldMore,
                        contentDescription = null,
                        tint = palette.textMuted,
                        modifier = Modifier.size(16.dp),
                    )
                }
                if (isReconnecting) {
                    Icon(
                        imageVector = Icons.Outlined.Refresh,
                        contentDescription = "Retry connection",
                        tint = palette.waiting,
                        modifier = Modifier.size(14.dp),
                    )
                }
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                if (alertCount > 0) {
                    val tint = if (hasWaitingAlert) palette.waiting else palette.error
                    val alertInteraction = remember { MutableInteractionSource() }
                    val alertScale = rememberPressScale(alertInteraction, reducedMotion)
                    // Min sizes, not fixed ones: at large font scales the badge grows so the
                    // count is never clipped. The trailing row is unweighted, so the host name
                    // gives way first.
                    Box(
                        modifier = Modifier
                            .sizeIn(minWidth = 56.dp, minHeight = 48.dp)
                            .scale(alertScale)
                            .clickable(
                                interactionSource = alertInteraction,
                                indication = null,
                                role = Role.Button,
                            ) {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                onOpenAlerts()
                            }
                            .clearAndSetSemantics {
                                contentDescription = "$alertCount alerts requiring attention"
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                            modifier = Modifier
                                .heightIn(min = 38.dp)
                                .clip(RoundedCornerShape(10.dp))
                                .background(tint.copy(alpha = 0.14f))
                                .border(1.dp, tint.copy(alpha = 0.36f), RoundedCornerShape(10.dp))
                                .padding(horizontal = 10.dp),
                        ) {
                            Icon(
                                imageVector = if (hasWaitingAlert) Icons.Rounded.FrontHand else Icons.Rounded.WarningAmber,
                                contentDescription = null,
                                tint = tint,
                                modifier = Modifier.size(13.dp),
                            )
                            Text(
                                text = alertCount.toString(),
                                style = HerdallTextRoles.bodySmall,
                                fontWeight = FontWeight.Bold,
                                fontFamily = FontFamily.Monospace,
                                color = tint,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }
                }

                if (showBoardToggle) {
                    InstrumentIconButton(
                        icon = if (isBoardMode) Icons.Rounded.Speed else Icons.AutoMirrored.Rounded.ViewList,
                        contentDescription = if (isBoardMode) "Instrument focus view" else "All active runs list",
                        active = isBoardMode,
                        activeTint = palette.antigravity,
                        onClick = onToggleBoard,
                    )
                }

                if (showFlightLogToggle) {
                    InstrumentIconButton(
                        icon = Icons.Rounded.BarChart,
                        contentDescription = if (isFlightLogMode) "Back to live runs" else stringResource(R.string.settings_daily_activity_title),
                        active = isFlightLogMode,
                        activeTint = palette.antigravity,
                        onClick = onToggleFlightLog,
                    )
                }

                InstrumentIconButton(
                    icon = if (paired || isDemoMode) Icons.Rounded.Tune else Icons.Outlined.QrCodeScanner,
                    contentDescription = if (paired || isDemoMode) "Host and feature settings" else "Pair Mac with QR code",
                    active = false,
                    activeTint = palette.antigravity,
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        onOpenPair()
                    },
                )
            }
        }
        HorizontalDivider(thickness = 1.dp, color = palette.hairline)
    }
}

@Composable
private fun InstrumentIconButton(
    icon: ImageVector,
    contentDescription: String,
    active: Boolean,
    activeTint: Color,
    tintOverride: Color? = null,
    onClick: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val reducedMotion = rememberReducedMotion()
    val interactionSource = remember { MutableInteractionSource() }
    val pressScale = rememberPressScale(interactionSource, reducedMotion)

    val fg = tintOverride ?: if (active) activeTint else palette.textSecondary
    val bg = when {
        active -> activeTint.copy(alpha = 0.15f)
        tintOverride != null -> tintOverride.copy(alpha = 0.14f)
        else -> palette.surface
    }
    val border = when {
        active -> activeTint.copy(alpha = 0.42f)
        tintOverride != null -> tintOverride.copy(alpha = 0.32f)
        else -> palette.hairline
    }

    Box(
        modifier = Modifier
            .size(44.dp)
            .scale(pressScale)
            .semantics { this.contentDescription = contentDescription }
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                role = Role.Button,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(RoundedCornerShape(11.dp))
                .background(bg)
                .border(1.dp, border, RoundedCornerShape(11.dp)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = fg,
                modifier = Modifier.size(18.dp),
            )
        }
    }
}


/** Phase 4A: Calm compact host power & Smart Awake Guard indicator strip. */
@Composable
fun HostPowerStatusStrip(
    hostName: String,
    power: HostPowerState,
    hasActiveRuns: Boolean,
) {
    val palette = LocalHerdallPalette.current
    val isWarning = !power.onAc && !power.awakeGuardActive && hasActiveRuns
    val tint = if (isWarning) palette.waiting else palette.running
    val pctPart = power.batteryPct?.let { " ($it%)" } ?: ""
    val label = when {
        power.awakeGuardActive && power.onAc -> "$hostName · On AC · Awake Guard ON"
        power.awakeGuardActive -> "$hostName · Battery$pctPart · Awake Guard ON"
        else -> "$hostName on battery$pctPart — may sleep"
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(tint.copy(alpha = if (palette.isDark) 0.12f else 0.09f))
            .border(1.dp, tint.copy(alpha = 0.30f), RoundedCornerShape(12.dp))
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(
            imageVector = if (isWarning) Icons.Rounded.BatteryAlert else Icons.Rounded.Bolt,
            contentDescription = null,
            tint = tint,
            modifier = Modifier.size(13.dp),
        )
        Text(
            text = label,
            style = HerdallTextRoles.label,
            fontWeight = FontWeight.SemiBold,
            color = tint,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
fun CatchUpDigestBanner(
    digest: CatchUpDigest,
    onDismiss: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    var expanded by remember { mutableStateOf(false) }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(palette.antigravity.copy(alpha = if (palette.isDark) 0.12f else 0.08f))
            .border(1.dp, palette.antigravity.copy(alpha = 0.28f), RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = "WHILE YOU WERE AWAY",
                style = HerdallTextRoles.caption,
                fontWeight = FontWeight.Bold,
                letterSpacing = 0.6.sp,
                color = palette.antigravity,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                if (digest.highlights.isNotEmpty()) {
                    Text(
                        text = if (expanded) "Hide" else "Details",
                        style = HerdallTextRoles.label,
                        fontWeight = FontWeight.SemiBold,
                        color = palette.antigravity,
                        modifier = Modifier
                            .clip(RoundedCornerShape(6.dp))
                            .clickable(role = Role.Button) { expanded = !expanded }
                            .padding(horizontal = 6.dp, vertical = 4.dp),
                    )
                }
                Box(
                    modifier = Modifier
                        .size(28.dp)
                        .clip(RoundedCornerShape(6.dp))
                        .clickable(role = Role.Button, onClick = onDismiss),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Outlined.Close,
                        contentDescription = "Dismiss catch-up summary",
                        tint = palette.textMuted,
                        modifier = Modifier.size(16.dp),
                    )
                }
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            if (digest.completedTurns > 0) {
                Text("${digest.completedTurns} done", style = HerdallTextRoles.counter, fontWeight = FontWeight.SemiBold, fontFamily = FontFamily.Monospace, color = palette.running)
            }
            if (digest.filesTouchedCount > 0) {
                Text("${digest.filesTouchedCount} files", style = HerdallTextRoles.counter, fontWeight = FontWeight.SemiBold, fontFamily = FontFamily.Monospace, color = palette.textSecondary)
            }
            if (digest.waitingCount > 0) {
                Text("${digest.waitingCount} waiting", style = HerdallTextRoles.counter, fontWeight = FontWeight.SemiBold, fontFamily = FontFamily.Monospace, color = palette.waiting)
            }
            if (digest.errorCount > 0) {
                Text("${digest.errorCount} errors", style = HerdallTextRoles.counter, fontWeight = FontWeight.SemiBold, fontFamily = FontFamily.Monospace, color = palette.error)
            }
        }
        if (expanded && digest.highlights.isNotEmpty()) {
            digest.highlights.forEach { item ->
                Text("• $item", style = HerdallTextRoles.counter, color = palette.textSecondary)
            }
        }
    }
}

/** Frameless left-aligned Instrument empty/onboarding state with optional actionable CLI snippet. */
@Composable
fun InstrumentEmptyStage(
    icon: ImageVector,
    accent: Color,
    phaseTag: String,
    title: String,
    subtitle: String,
    onboardingSteps: List<String> = emptyList(),
    statusPillText: String? = null,
    onStatusPillClick: (() -> Unit)? = null,
    codeHint: String? = null,
    showSpinner: Boolean = false,
    primaryButtonLabel: String? = null,
    onPrimaryAction: (() -> Unit)? = null,
    secondaryButtonLabel: String? = null,
    onSecondaryAction: (() -> Unit)? = null,
) {
    val palette = LocalHerdallPalette.current

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 24.dp, vertical = 32.dp)
            .padding(bottom = 24.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            modifier = Modifier
                .clip(RoundedCornerShape(6.dp))
                .background(accent.copy(alpha = 0.14f))
                .padding(horizontal = 10.dp, vertical = 5.dp),
        ) {
            if (showSpinner) {
                CircularProgressIndicator(
                    modifier = Modifier.size(13.dp),
                    strokeWidth = 2.dp,
                    color = accent,
                )
            } else {
                Icon(
                    imageVector = icon,
                    contentDescription = null,
                    tint = accent,
                    modifier = Modifier.size(13.dp),
                )
            }
            Text(
                text = phaseTag,
                style = HerdallTextRoles.counter,
                fontWeight = FontWeight.SemiBold,
                letterSpacing = 0.7.sp,
                color = accent,
            )
        }

        Spacer(Modifier.height(18.dp))

        Text(
            text = title,
            style = HerdallTextRoles.title,
            lineHeight = 34.sp,
            fontWeight = FontWeight.Bold,
            letterSpacing = (-0.6).sp,
            color = palette.textPrimary,
        )

        Spacer(Modifier.height(8.dp))

        Text(
            text = subtitle,
            style = HerdallTextRoles.subheadline,
            lineHeight = 21.sp,
            color = palette.textSecondary,
        )

        if (onboardingSteps.isNotEmpty()) {
            Spacer(Modifier.height(16.dp))
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(palette.surface)
                    .border(1.dp, palette.hairline, RoundedCornerShape(12.dp))
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                onboardingSteps.forEachIndexed { idx, step ->
                    Row(
                        verticalAlignment = Alignment.Top,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .size(22.dp)
                                .clip(CircleShape)
                                .background(accent.copy(alpha = palette.pillTintAlpha)),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = "${idx + 1}",
                                style = HerdallTextRoles.counter,
                                color = accent,
                            )
                        }
                        Text(
                            text = step,
                            style = HerdallTextRoles.bodySmall,
                            fontWeight = FontWeight.Medium,
                            color = palette.textPrimary,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }

        if (!statusPillText.isNullOrBlank()) {
            Spacer(Modifier.height(14.dp))
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier
                    .heightIn(min = 48.dp)
                    .clip(RoundedCornerShape(8.dp))
                    .background(palette.running.copy(alpha = 0.12f))
                    .border(1.dp, palette.running.copy(alpha = 0.32f), RoundedCornerShape(8.dp))
                    .then(
                        if (onStatusPillClick != null) {
                            Modifier.clickable(role = Role.Button, onClick = onStatusPillClick)
                        } else {
                            Modifier
                        },
                    )
                    .padding(horizontal = 12.dp, vertical = 10.dp),
            ) {
                PulsingDot(color = palette.running, active = true, size = 7.dp)
                Text(
                    text = statusPillText,
                    style = HerdallTextRoles.bodySmall,
                    fontWeight = FontWeight.Medium,
                    color = palette.running,
                    modifier = Modifier.weight(1f, fill = false),
                )
            }
        }

        if (!codeHint.isNullOrBlank()) {
            Spacer(Modifier.height(20.dp))
            Text(
                text = stringResource(R.string.empty_connected_code_hint_title),
                style = HerdallTextRoles.label,
                color = palette.textMuted,
            )
            Spacer(Modifier.height(6.dp))
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(palette.surface)
                    .border(1.dp, palette.hairline, RoundedCornerShape(10.dp))
                    .padding(horizontal = 14.dp, vertical = 11.dp),
            ) {
                Text(
                    text = codeHint,
                    style = HerdallTextRoles.bodySmall,
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.Medium,
                    color = palette.textPrimary,
                )
            }
        }

        if (!primaryButtonLabel.isNullOrBlank() && onPrimaryAction != null) {
            Spacer(Modifier.height(24.dp))
            Button(
                onClick = onPrimaryAction,
                shape = RoundedCornerShape(12.dp),
                colors = ButtonDefaults.buttonColors(
                    containerColor = palette.textPrimary,
                    contentColor = palette.canvas,
                ),
                modifier = Modifier
                    .fillMaxWidth()
                    .height(48.dp),
            ) {
                Text(
                    text = primaryButtonLabel,
                    style = HerdallTextRoles.subheadline,
                    fontWeight = FontWeight.SemiBold,
                )
            }
        }

        if (!secondaryButtonLabel.isNullOrBlank() && onSecondaryAction != null) {
            Spacer(Modifier.height(10.dp))
            OutlinedButton(
                onClick = onSecondaryAction,
                shape = RoundedCornerShape(12.dp),
                border = BorderStroke(1.dp, palette.hairlineStrong),
                modifier = Modifier
                    .fillMaxWidth()
                    .height(44.dp),
            ) {
                Text(
                    text = secondaryButtonLabel,
                    style = HerdallTextRoles.body,
                    fontWeight = FontWeight.SemiBold,
                    color = palette.textSecondary,
                )
            }
        }
    }
}

val EmptyIconSensors: ImageVector = Icons.Rounded.Sensors
val EmptyIconRevoked: ImageVector = Icons.Rounded.Lock
val EmptyIconQuiet: ImageVector = Icons.Rounded.Check


