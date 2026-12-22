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

/**
 * Full-screen precision screenshot composer:
 * - Resolves Android cold-start `ACTION_SEND` race by waiting for LAN/Relay hydration & offering
 *   live target session selection instead of blindly defaulting to `"shared-inbox"`.
 * - Provides optional red-pen finger annotation with Undo/Clear + zero gesture conflict with
 *   bottom-sheet dismissal.
 * - Supports optional text or offline OS-native voice dictation caption.
 */
@Composable
fun AirDropScreenshotSheet(
    draft: PendingInboxDraft,
    mission: MissionControlUiState,
    connection: ConnectionState,
    isDemoMode: Boolean,
    inboxEnabled: Boolean,
    inboxBusy: Boolean,
    onRetry: () -> Unit = {},
    onDismiss: () -> Unit,
    onSend: (sessionKey: String, strokes: List<NormalizedStroke>, caption: String?) -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    val context = LocalContext.current

    var previewReady by remember(draft.id) { mutableStateOf(false) }
    var previewImage by remember(draft.id) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(draft.id) {
        previewReady = false
        previewImage = withContext(Dispatchers.Default) {
            runCatching {
                BitmapFactory.decodeByteArray(draft.previewJpegBytes, 0, draft.previewJpegBytes.size)
                    ?.asImageBitmap()
            }.getOrNull()
        }
        previewReady = true
    }

    val availableSessions = remember(mission) {
        (mission.stageSessions + mission.orderedSessions).distinctBy { it.sessionKey }
    }
    var selectedSessionKey by remember(draft.id) { mutableStateOf(draft.preferredSessionKey) }
    var userPickedSession by remember(draft.id) { mutableStateOf(false) }
    var caption by remember(draft.id) { mutableStateOf(draft.initialCaption) }
    var strokes by remember(draft.id) { mutableStateOf<List<NormalizedStroke>>(emptyList()) }
    val activeStroke = remember(draft.id) { mutableStateListOf<Pair<Float, Float>>() }

    val isUnpaired = !isDemoMode && (connection is ConnectionState.Unpaired || connection is ConnectionState.Revoked)
    val isHostOffline = !isDemoMode && connection is ConnectionState.HostOffline
    val isWaitingConnection = !isDemoMode && (
        connection is ConnectionState.Connecting ||
            connection is ConnectionState.Reconnecting ||
            (connection is ConnectionState.Connected && !mission.isInitialLoaded)
        )
    val isReadyToSend = !inboxBusy && !isUnpaired && !isHostOffline && !isWaitingConnection && (isDemoMode || inboxEnabled)

    // Auto-select the highest-priority live session once hydration completes (unless user already chose one).
    LaunchedEffect(draft.id, availableSessions, mission.isInitialLoaded, isDemoMode) {
        if (!userPickedSession) {
            val preferred = draft.preferredSessionKey?.takeIf { key ->
                availableSessions.any { it.sessionKey == key }
            }
            selectedSessionKey = preferred
                ?: availableSessions.firstOrNull()?.sessionKey
                ?: if (mission.isInitialLoaded || isDemoMode) "shared-inbox" else null
        } else if (selectedSessionKey != null && selectedSessionKey != "shared-inbox" &&
            availableSessions.none { it.sessionKey == selectedSessionKey }
        ) {
            selectedSessionKey = availableSessions.firstOrNull()?.sessionKey ?: "shared-inbox"
        }
    }

    val voice = rememberOnDeviceVoiceDictator { transcript ->
        caption = transcript.take(500)
    }

    val targetSession = remember(selectedSessionKey, availableSessions) {
        availableSessions.firstOrNull { it.sessionKey == selectedSessionKey }
    }
    val effectiveTargetKey = selectedSessionKey ?: availableSessions.firstOrNull()?.sessionKey ?: "shared-inbox"
    val targetLabel = targetSession?.projectName ?: "Mac Inbox"

    val sendButtonText = when {
        inboxBusy -> "Sending screenshot…"
        isUnpaired -> "Pair Mac in Herdall first"
        isHostOffline -> "Mac is offline"
        isWaitingConnection -> "Connecting to Mac…"
        !isDemoMode && !inboxEnabled -> "Update Mac daemon to enable Inbox"
        else -> "Send to $targetLabel"
    }

    val redPenColor = remember { Color(0xFFFF3B30) }
    val redHaloColor = remember { Color(0x78000000) }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(
            usePlatformDefaultWidth = false,
            decorFitsSystemWindows = false,
        ),
    ) {
        Surface(
            color = palette.canvas,
            contentColor = palette.textPrimary,
            modifier = Modifier
                .fillMaxSize()
                .systemBarsPadding()
                .imePadding(),
        ) {
            Column(modifier = Modifier.fillMaxSize()) {
                // Top Precision Header Bar
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    TextButton(
                        onClick = onDismiss,
                        modifier = Modifier.heightIn(min = 48.dp),
                    ) {
                        Text("Cancel", color = palette.textSecondary, fontWeight = FontWeight.Medium)
                    }

                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Lock,
                            contentDescription = null,
                            tint = palette.running,
                            modifier = Modifier.size(13.dp),
                        )
                        Text(
                            text = "AIRDROP TO AGENT",
                            style = HerdallTextRoles.label,
                            fontWeight = FontWeight.Bold,
                            letterSpacing = 0.7.sp,
                            color = palette.textPrimary,
                        )
                    }

                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .size(48.dp)
                                .clip(RoundedCornerShape(8.dp))
                                .clickable(enabled = strokes.isNotEmpty(), role = Role.Button) {
                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    strokes = strokes.dropLast(1)
                                },
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                imageVector = Icons.AutoMirrored.Rounded.Undo,
                                contentDescription = "Undo red stroke",
                                tint = if (strokes.isNotEmpty()) palette.textPrimary else palette.textMuted.copy(alpha = 0.35f),
                                modifier = Modifier.size(20.dp),
                            )
                        }
                        Box(
                            modifier = Modifier
                                .size(48.dp)
                                .clip(RoundedCornerShape(8.dp))
                                .clickable(enabled = strokes.isNotEmpty(), role = Role.Button) {
                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    strokes = emptyList()
                                    activeStroke.clear()
                                },
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.DeleteOutline,
                                contentDescription = "Clear red markup",
                                tint = if (strokes.isNotEmpty()) palette.error else palette.textMuted.copy(alpha = 0.35f),
                                modifier = Modifier.size(20.dp),
                            )
                        }
                    }
                }
                HorizontalDivider(thickness = 1.dp, color = palette.hairline)

                // Interactive Red-Pen Screenshot Canvas (exact true-aspect fit for 1:1 stroke alignment)
                BoxWithConstraints(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .background(palette.inset)
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    val img = previewImage
                    if (img != null && draft.width > 0 && draft.height > 0) {
                        val imgAspect = draft.width.toFloat() / draft.height.toFloat()
                        val availW = maxWidth.value.coerceAtLeast(1f)
                        val availH = maxHeight.value.coerceAtLeast(1f)
                        val (fitW, fitH) = if (availW / availH > imgAspect) {
                            (availH * imgAspect).dp to availH.dp
                        } else {
                            availW.dp to (availW / imgAspect).dp
                        }
                        Box(
                            modifier = Modifier
                                .size(width = fitW, height = fitH)
                                .clip(RoundedCornerShape(12.dp))
                                .border(1.dp, palette.hairlineStrong, RoundedCornerShape(12.dp))
                                .pointerInput(draft.id) {
                                    awaitEachGesture {
                                        val down = awaitFirstDown(requireUnconsumed = false)
                                        down.consume()
                                        if (strokes.size >= 100) return@awaitEachGesture
                                        val w = size.width.toFloat().coerceAtLeast(1f)
                                        val h = size.height.toFloat().coerceAtLeast(1f)
                                        val startPt = (down.position.x / w).coerceIn(0f, 1f) to
                                            (down.position.y / h).coerceIn(0f, 1f)
                                        activeStroke.clear()
                                        activeStroke.add(startPt)
                                        val pointerId = down.id
                                        while (true) {
                                            val event = awaitPointerEvent()
                                            val change = event.changes.firstOrNull { it.id == pointerId } ?: break
                                            if (!change.pressed) {
                                                change.consume()
                                                break
                                            }
                                            change.consume()
                                            if (activeStroke.size < 2_000) {
                                                val pt = (change.position.x / w).coerceIn(0f, 1f) to
                                                    (change.position.y / h).coerceIn(0f, 1f)
                                                val prev = activeStroke.lastOrNull()
                                                if (prev == null || kotlin.math.hypot(
                                                        (pt.first - prev.first).toDouble(),
                                                        (pt.second - prev.second).toDouble(),
                                                    ) > 0.0025
                                                ) {
                                                    activeStroke.add(pt)
                                                }
                                            }
                                        }
                                        if (activeStroke.isNotEmpty()) {
                                            strokes = strokes + NormalizedStroke(activeStroke.toList())
                                            activeStroke.clear()
                                        }
                                    }
                                },
                        ) {
                            Image(
                                bitmap = img,
                                contentDescription = "Screenshot preview for red-pen markup",
                                contentScale = ContentScale.FillBounds,
                                modifier = Modifier.fillMaxSize(),
                            )
                            Canvas(modifier = Modifier.fillMaxSize()) {
                                val minPx = 3.dp.toPx()
                                val maxPx = 10.dp.toPx()
                                val strokePx = (maxOf(size.width, size.height) * 0.0065f).coerceIn(minPx, maxPx)
                                fun drawNormalizedStroke(pts: List<Pair<Float, Float>>) {
                                    if (pts.isEmpty()) return
                                    if (pts.size == 1) {
                                        val center = Offset(pts[0].first * size.width, pts[0].second * size.height)
                                        drawCircle(color = redHaloColor, radius = strokePx * 0.85f, center = center)
                                        drawCircle(color = redPenColor, radius = strokePx * 0.6f, center = center)
                                    } else {
                                        val path = Path().apply {
                                            pts.forEachIndexed { i, (nx, ny) ->
                                                val x = nx * size.width
                                                val y = ny * size.height
                                                if (i == 0) moveTo(x, y) else lineTo(x, y)
                                            }
                                        }
                                        drawPath(
                                            path = path,
                                            color = redHaloColor,
                                            style = Stroke(
                                                width = strokePx * 1.45f,
                                                cap = StrokeCap.Round,
                                                join = StrokeJoin.Round,
                                            ),
                                        )
                                        drawPath(
                                            path = path,
                                            color = redPenColor,
                                            style = Stroke(
                                                width = strokePx,
                                                cap = StrokeCap.Round,
                                                join = StrokeJoin.Round,
                                            ),
                                        )
                                    }
                                }
                                strokes.forEach { drawNormalizedStroke(it.points) }
                                if (activeStroke.isNotEmpty()) drawNormalizedStroke(activeStroke)
                            }
                        }
                    } else if (!previewReady) {
                        CircularProgressIndicator(
                            color = palette.antigravity,
                            strokeWidth = 2.dp,
                            modifier = Modifier.size(24.dp),
                        )
                    } else {
                        Text(
                            text = "Preview unavailable",
                            style = HerdallTextRoles.bodySmall,
                            color = palette.textMuted,
                        )
                    }
                }

                // Subtle Red-Pen Status Strip
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(palette.surface)
                        .padding(horizontal = 16.dp, vertical = 7.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(9.dp)
                            .clip(CircleShape)
                            .background(redPenColor),
                    )
                    Text(
                        text = if (strokes.isEmpty()) {
                            "Red pen ready · Drag on screenshot to highlight an issue (optional)"
                        } else {
                            "${strokes.size} red-pen stroke${if (strokes.size == 1) "" else "s"} added"
                        },
                        style = HerdallTextRoles.label,
                        color = palette.textSecondary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                HorizontalDivider(thickness = 1.dp, color = palette.hairline)

                // Bottom Control Deck: Target Session Picker + Voice Caption + Primary Send CTA
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(palette.canvas)
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    // Target Session Selector Row
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text(
                            text = "TARGET SESSION",
                            style = HerdallTextRoles.caption,
                            fontWeight = FontWeight.Bold,
                            letterSpacing = 0.6.sp,
                            color = palette.textMuted,
                        )
                        if (isWaitingConnection) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(8.dp))
                                    .background(palette.surface)
                                    .border(1.dp, palette.hairlineStrong, RoundedCornerShape(8.dp))
                                    .padding(horizontal = 12.dp, vertical = 10.dp),
                            ) {
                                CircularProgressIndicator(
                                    color = palette.antigravity,
                                    strokeWidth = 2.dp,
                                    modifier = Modifier.size(15.dp),
                                )
                                Text(
                                    text = "Connecting to Mac & loading active agent sessions…",
                                    style = HerdallTextRoles.counter,
                                    color = palette.textSecondary,
                                    modifier = Modifier.weight(1f),
                                )
                                if (connection is ConnectionState.Reconnecting) {
                                    Text(
                                        text = "Retry",
                                        style = HerdallTextRoles.counter,
                                        fontWeight = FontWeight.SemiBold,
                                        color = palette.antigravity,
                                        modifier = Modifier
                                            .clickable(role = Role.Button, onClick = onRetry)
                                            .padding(horizontal = 4.dp, vertical = 2.dp),
                                    )
                                }
                            }
                        } else if (isHostOffline) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(8.dp))
                                    .background(palette.surface)
                                    .border(1.dp, palette.hairlineStrong, RoundedCornerShape(8.dp))
                                    .padding(horizontal = 12.dp, vertical = 10.dp),
                            ) {
                                Text(
                                    text = "Mac is asleep or offline.",
                                    style = HerdallTextRoles.counter,
                                    color = palette.textSecondary,
                                    modifier = Modifier.weight(1f),
                                )
                                Text(
                                    text = "Retry",
                                    style = HerdallTextRoles.counter,
                                    fontWeight = FontWeight.SemiBold,
                                    color = palette.antigravity,
                                    modifier = Modifier
                                        .clickable(role = Role.Button, onClick = onRetry)
                                        .padding(horizontal = 4.dp, vertical = 2.dp),
                                )
                            }
                        } else {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .horizontalScroll(rememberScrollState()),
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                availableSessions.forEach { sess ->
                                    val selected = effectiveTargetKey == sess.sessionKey
                                    val accent = sessionAccentColor(sess, palette)
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                                        modifier = Modifier
                                            .heightIn(min = 48.dp)
                                            .clip(RoundedCornerShape(8.dp))
                                            .background(if (selected) accent.copy(alpha = palette.pillTintAlpha) else palette.surface)
                                            .border(
                                                1.dp,
                                                if (selected) accent.copy(alpha = 0.55f) else palette.hairlineStrong,
                                                RoundedCornerShape(8.dp),
                                            )
                                            .clickable(role = Role.Button) {
                                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                                userPickedSession = true
                                                selectedSessionKey = sess.sessionKey
                                            }
                                            .padding(horizontal = 10.dp, vertical = 8.dp),
                                    ) {
                                        Box(
                                            modifier = Modifier
                                                .size(7.dp)
                                                .clip(CircleShape)
                                                .background(accent),
                                        )
                                        Text(
                                            text = "${sess.projectName} · ${sess.agent.displayName}",
                                            style = HerdallTextRoles.counter,
                                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                                            color = if (selected) accent else palette.textSecondary,
                                            maxLines = 1,
                                        )
                                    }
                                }
                                // General Mac Inbox fallback option
                                val inboxSelected = effectiveTargetKey == "shared-inbox"
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    modifier = Modifier
                                        .heightIn(min = 48.dp)
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(if (inboxSelected) palette.antigravity.copy(alpha = palette.pillTintAlpha) else palette.surface)
                                        .border(
                                            1.dp,
                                            if (inboxSelected) palette.antigravity.copy(alpha = 0.55f) else palette.hairlineStrong,
                                            RoundedCornerShape(8.dp),
                                        )
                                        .clickable(role = Role.Button) {
                                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                            userPickedSession = true
                                            selectedSessionKey = "shared-inbox"
                                        }
                                        .padding(horizontal = 10.dp, vertical = 8.dp),
                                ) {
                                    Text(
                                        text = "Mac Inbox (general)",
                                        style = HerdallTextRoles.counter,
                                        fontWeight = if (inboxSelected) FontWeight.SemiBold else FontWeight.Medium,
                                        color = if (inboxSelected) palette.antigravity else palette.textSecondary,
                                        maxLines = 1,
                                    )
                                }
                            }
                        }
                    }

                    // Caption + Offline Voice Dictation Row
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        OutlinedTextField(
                            value = caption,
                            onValueChange = { if (it.length <= 500) caption = it },
                            placeholder = {
                                Text(
                                    text = "Voice or text note for agent (optional)…",
                                    style = HerdallTextRoles.bodySmall,
                                    color = palette.textMuted,
                                )
                            },
                            singleLine = true,
                            modifier = Modifier.weight(1f),
                        )
                        VoiceDictationButton(voice = voice, currentText = caption)
                    }

                    voice.errorMessage?.let { voiceErr ->
                        Text(
                            text = voiceErr,
                            style = HerdallTextRoles.label,
                            color = palette.waiting,
                            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                        )
                    }

                    // Primary E2EE Send Button
                    Button(
                        onClick = {
                            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                            onSend(
                                effectiveTargetKey,
                                strokes,
                                caption.trim().takeIf { it.isNotEmpty() },
                            )
                        },
                        enabled = isReadyToSend,
                        shape = RoundedCornerShape(11.dp),
                        colors = ButtonDefaults.buttonColors(
                            containerColor = palette.antigravity,
                            contentColor = Color.White,
                        ),
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(50.dp),
                    ) {
                        if (inboxBusy || isWaitingConnection) {
                            CircularProgressIndicator(
                                color = Color.White,
                                strokeWidth = 2.dp,
                                modifier = Modifier.size(16.dp),
                            )
                            Spacer(Modifier.width(8.dp))
                        } else {
                            Icon(
                                imageVector = Icons.AutoMirrored.Rounded.Send,
                                contentDescription = null,
                                modifier = Modifier.size(17.dp),
                            )
                            Spacer(Modifier.width(8.dp))
                        }
                        Text(
                            text = sendButtonText,
                            style = HerdallTextRoles.body,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
    }
}

