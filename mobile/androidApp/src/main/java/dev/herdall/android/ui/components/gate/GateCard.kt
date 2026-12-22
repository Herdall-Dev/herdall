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


/** Phase 3 + 4A + 4B: Opt-in permission approval card (Diff, Plan, Risk, Session Rules, Questions, Deny & Steer + OS-native voice dictation). */
@Composable
fun InstrumentGateCard(
    gate: PendingGateInfo,
    nowMs: Long,
    isBusy: Boolean,
    /** Paired host name for approval copy; blank or placeholder names read as "your computer". */
    hostName: String? = null,
    /** True while a "More time" request for this gate is in flight. */
    isExtendBusy: Boolean = false,
    /** "More time" on a lease-capable gate; null hides the button. */
    onExtend: (() -> Unit)? = null,
    onDecide: (GateDecision, String?, Map<String, String>?, Boolean) -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    val context = LocalContext.current
    val reducedMotion = rememberReducedMotion()
    val remSec = gate.remainingSeconds(nowMs)
    val isExpired = remSec == 0L
    val isUrgent = remSec <= 10L
    val countdownText = gate.countdownLabel(nowMs)
    val countdownSpoken = gate.countdownAccessibilityLabel(nowMs)
    val deferLabel = deferActionLabel()
    val deferSpokenLabel = deferActionAccessibilityLabel(hostName)
    val canExtend = onExtend != null && gate.remoteAllowed && gate.isExtendable && !isExpired

    var showSteerDrawer by remember(gate.gateId) { mutableStateOf(false) }
    var steerReason by remember(gate.gateId) { mutableStateOf("") }
    var planExpanded by remember(gate.gateId) { mutableStateOf(false) }
    var confirmHighRisk by remember(gate.gateId) { mutableStateOf(false) }
    var showHighRiskDialog by remember(gate.gateId) { mutableStateOf(false) }
    var selectedOptions by remember(gate.gateId) { mutableStateOf<Map<String, Set<String>>>(emptyMap()) }
    var customAnswers by remember(gate.gateId) { mutableStateOf<Map<String, String>>(emptyMap()) }
    // The decision this card sent while `isBusy`, so only that button shows a spinner.
    var pendingAction by remember(gate.gateId) { mutableStateOf<PendingGateAction?>(null) }
    LaunchedEffect(isBusy) {
        if (!isBusy) pendingAction = null
    }
    fun isPending(action: PendingGateAction): Boolean = isBusy && pendingAction == action
    fun decide(
        action: PendingGateAction,
        decision: GateDecision,
        reason: String? = null,
        answers: Map<String, String>? = null,
    ) {
        pendingAction = action
        onDecide(decision, reason, answers, action == PendingGateAction.ALLOW_FOR_SESSION)
    }
    // Preview boxes cap their height in dp; grow the cap with the font scale so a large text
    // size still shows as many lines as the default one.
    val fontScale = LocalDensity.current.fontScale

    // The window closed with the gate still open: drop any half-finished high-risk confirm so a
    // dialog cannot outlive the buttons it belongs to.
    LaunchedEffect(gate.gateId, isExpired) {
        if (isExpired) {
            confirmHighRisk = false
            showHighRiskDialog = false
        }
    }

    val isInteractiveQuestion = gate.kind == GatePromptKind.QUESTION && gate.questions.isNotEmpty()
    val assembledAnswers = remember(gate.questions, selectedOptions, customAnswers) {
        if (!isInteractiveQuestion) emptyMap()
        else buildMap {
            for (q in gate.questions) {
                val custom = customAnswers[q.question]?.trim().orEmpty()
                if (custom.isNotEmpty()) {
                    put(q.question, custom)
                } else {
                    val picked = selectedOptions[q.question].orEmpty()
                    if (picked.isNotEmpty()) {
                        val ordered = q.options.map { it.label }.filter { it in picked }
                        val joined = (if (ordered.isNotEmpty()) ordered else picked.sorted()).joinToString(", ")
                        if (joined.isNotBlank()) put(q.question, joined)
                    }
                }
            }
        }
    }

    val riskTint = when (gate.riskLevel) {
        GateRiskLevel.LOW -> palette.running
        GateRiskLevel.MEDIUM -> palette.waiting
        GateRiskLevel.HIGH -> palette.error
    }

    val voice = rememberOnDeviceVoiceDictator { transcript ->
        steerReason = transcript
    }

    val headerIcon = when (gate.kind) {
        GatePromptKind.PLAN_APPROVAL -> Icons.Rounded.Description
        GatePromptKind.FILE_EDIT -> Icons.Rounded.Edit
        GatePromptKind.QUESTION -> Icons.AutoMirrored.Rounded.HelpOutline
        else -> Icons.Rounded.FrontHand
    }
    val headerTitle = when (gate.kind) {
        GatePromptKind.PLAN_APPROVAL -> "Plan approval"
        GatePromptKind.FILE_EDIT -> {
            val file = gate.targetPath?.substringAfterLast('/')?.takeIf { it.isNotBlank() }
            "Edit · ${file ?: gate.toolName}"
        }
        GatePromptKind.QUESTION -> "Question · ${gate.toolName}"
        GatePromptKind.COMMAND, GatePromptKind.GENERIC -> "Approval · ${gate.toolName}"
    }

    val cardTint = if (gate.riskLevel == GateRiskLevel.HIGH) palette.error else palette.waiting
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(cardTint.copy(alpha = if (palette.isDark) 0.09f else 0.06f))
            .border(1.dp, cardTint.copy(alpha = 0.34f), RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(11.dp),
    ) {
        // One row while the title and the risk/countdown group fit; at large font scales the
        // group moves to a second row instead of squeezing the title.
        AdaptiveActionRow(spacing = 8.dp) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                Icon(
                    imageVector = headerIcon,
                    contentDescription = null,
                    tint = palette.waiting,
                    modifier = Modifier.size(13.dp),
                )
                Text(
                    text = headerTitle.uppercase(),
                    style = HerdallTextRoles.label,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = 0.6.sp,
                    color = palette.waiting,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .weight(1f, fill = false)
                        .naturalCaseSemantics(headerTitle),
                )
                val added = gate.linesAdded ?: 0
                val removed = gate.linesRemoved ?: 0
                if (added > 0 || removed > 0) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                        modifier = Modifier
                            .clip(RoundedCornerShape(4.dp))
                            .background(palette.surface)
                            .padding(horizontal = 5.dp, vertical = 1.dp),
                    ) {
                        if (added > 0) {
                            Text(
                                text = "+$added",
                                style = HerdallTextRoles.caption,
                                fontWeight = FontWeight.Bold,
                                fontFamily = FontFamily.Monospace,
                                color = palette.running,
                            )
                        }
                        if (removed > 0) {
                            Text(
                                text = "-$removed",
                                style = HerdallTextRoles.caption,
                                fontWeight = FontWeight.Bold,
                                fontFamily = FontFamily.Monospace,
                                color = palette.error,
                            )
                        }
                    }
                }
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(3.dp),
                    modifier = Modifier
                        .clip(RoundedCornerShape(4.dp))
                        .background(riskTint.copy(alpha = palette.pillTintAlpha))
                        .border(1.dp, riskTint.copy(alpha = 0.36f), RoundedCornerShape(4.dp))
                        .padding(horizontal = 5.dp, vertical = 2.dp),
                ) {
                    Icon(
                        imageVector = if (gate.riskLevel == GateRiskLevel.HIGH) Icons.Rounded.WarningAmber else Icons.Rounded.Shield,
                        contentDescription = null,
                        tint = riskTint,
                        modifier = Modifier.size(12.dp),
                    )
                    Text(
                        text = gate.riskLevel.badgeLabel,
                        style = HerdallTextRoles.badge,
                        color = riskTint,
                    )
                }

                // At 0 s the action area says "Waiting for {host}…" instead, so the countdown hides.
                if (!isExpired) {
                    Text(
                        text = countdownText,
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        fontFamily = FontFamily.Monospace,
                        color = if (isUrgent) palette.error else palette.textSecondary,
                        style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
                        modifier = Modifier.clearAndSetSemantics { contentDescription = countdownSpoken },
                    )
                }
            }
        }

        val nonEmptyReasons = gate.riskReasons.map { it.trim() }.filter { it.isNotEmpty() }
        if (nonEmptyReasons.isNotEmpty()) {
            Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                nonEmptyReasons.forEach { reason ->
                    Text(
                        text = if (nonEmptyReasons.size > 1) "• $reason" else reason,
                        style = HerdallTextRoles.counter,
                        fontWeight = if (gate.riskLevel == GateRiskLevel.HIGH) FontWeight.SemiBold else FontWeight.Medium,
                        color = if (gate.riskLevel == GateRiskLevel.HIGH) palette.error else palette.textSecondary,
                    )
                }
            }
        }

        val diffText = gate.diffPreview
        val planText = gate.planPreview
        when {
            isInteractiveQuestion -> {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    gate.questions.forEach { q ->
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(8.dp))
                                .background(palette.inset)
                                .border(1.dp, palette.hairlineStrong, RoundedCornerShape(8.dp))
                                .padding(10.dp),
                            verticalArrangement = Arrangement.spacedBy(7.dp),
                        ) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                q.header?.takeIf { it.isNotBlank() }?.let { hdr ->
                                    Text(
                                        text = hdr.uppercase(),
                                        style = HerdallTextRoles.caption,
                                        fontWeight = FontWeight.Bold,
                                        fontFamily = FontFamily.Monospace,
                                        color = palette.antigravity,
                                        modifier = Modifier
                                            .clip(RoundedCornerShape(4.dp))
                                            .background(palette.antigravity.copy(alpha = palette.pillTintAlpha))
                                            .padding(horizontal = 6.dp, vertical = 2.dp)
                                            .naturalCaseSemantics(hdr),
                                    )
                                }
                                if (q.multiSelect) {
                                    val multiSelectLabel = "Multi-select"
                                    Text(
                                        text = multiSelectLabel.uppercase(),
                                        style = HerdallTextRoles.caption,
                                        fontWeight = FontWeight.SemiBold,
                                        fontFamily = FontFamily.Monospace,
                                        color = palette.textMuted,
                                        modifier = Modifier.naturalCaseSemantics(multiSelectLabel),
                                    )
                                }
                            }
                            Text(
                                text = q.question,
                                style = HerdallTextRoles.bodySmall,
                                fontWeight = FontWeight.SemiBold,
                                color = palette.textPrimary,
                            )
                            // TalkBack hears each option as a radio button (single choice) or a
                            // checkbox (multi-select) with its selected/checked state; the drawn
                            // circle or box below is decoration only.
                            Column(
                                modifier = if (q.multiSelect) Modifier else Modifier.selectableGroup(),
                                verticalArrangement = Arrangement.spacedBy(7.dp),
                            ) {
                                q.options.forEach { opt ->
                                    val pickedSet = selectedOptions[q.question].orEmpty()
                                    val isSelected = opt.label in pickedSet
                                    val onPick = {
                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        val next = if (q.multiSelect) {
                                            if (isSelected) pickedSet - opt.label else pickedSet + opt.label
                                        } else {
                                            if (isSelected) emptySet() else setOf(opt.label)
                                        }
                                        selectedOptions = selectedOptions + (q.question to next)
                                        if (next.isNotEmpty()) {
                                            customAnswers = customAnswers - q.question
                                        }
                                    }
                                    Row(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .clip(RoundedCornerShape(7.dp))
                                            .background(
                                                if (isSelected) palette.running.copy(alpha = palette.pillTintAlpha)
                                                else palette.surface
                                            )
                                            .border(
                                                1.dp,
                                                if (isSelected) palette.running.copy(alpha = 0.45f) else palette.hairlineStrong,
                                                RoundedCornerShape(7.dp),
                                            )
                                            .then(
                                                if (q.multiSelect) {
                                                    Modifier.toggleable(
                                                        value = isSelected,
                                                        role = Role.Checkbox,
                                                        onValueChange = { onPick() },
                                                    )
                                                } else {
                                                    Modifier.selectable(
                                                        selected = isSelected,
                                                        role = Role.RadioButton,
                                                        onClick = onPick,
                                                    )
                                                },
                                            )
                                            .padding(horizontal = 10.dp, vertical = 9.dp),
                                        verticalAlignment = Alignment.Top,
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    ) {
                                        Box(
                                            modifier = Modifier
                                                .padding(top = 2.dp)
                                                .size(16.dp)
                                                .clip(if (q.multiSelect) RoundedCornerShape(4.dp) else CircleShape)
                                                .background(if (isSelected) palette.running else Color.Transparent)
                                                .border(
                                                    1.5.dp,
                                                    if (isSelected) palette.running else palette.textMuted,
                                                    if (q.multiSelect) RoundedCornerShape(4.dp) else CircleShape,
                                                ),
                                            contentAlignment = Alignment.Center,
                                        ) {
                                            if (isSelected) {
                                                Icon(
                                                    imageVector = Icons.Rounded.Check,
                                                    contentDescription = null,
                                                    tint = palette.canvas,
                                                    modifier = Modifier.size(11.dp),
                                                )
                                            }
                                        }
                                        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                            Text(
                                                text = opt.label,
                                                style = HerdallTextRoles.bodySmall,
                                                fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                                                color = palette.textPrimary,
                                            )
                                            opt.detail?.takeIf { it.isNotBlank() }?.let { desc ->
                                                Text(
                                                    text = desc,
                                                    style = HerdallTextRoles.label,
                                                    color = palette.textSecondary,
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                            OutlinedTextField(
                                value = customAnswers[q.question].orEmpty(),
                                onValueChange = { txt ->
                                    if (txt.length <= 500) {
                                        customAnswers = customAnswers + (q.question to txt)
                                        if (txt.isNotBlank()) {
                                            selectedOptions = selectedOptions - q.question
                                        }
                                    }
                                },
                                placeholder = {
                                    Text(
                                        text = "Or type a custom answer…",
                                        style = HerdallTextRoles.counter,
                                        color = palette.textMuted,
                                    )
                                },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                    }
                }
            }
            !diffText.isNullOrBlank() -> {
                Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
                    gate.targetPath?.takeIf { it.isNotBlank() }?.let { path ->
                        Text(
                            text = path,
                            style = HerdallTextRoles.label,
                            fontFamily = FontFamily.Monospace,
                            color = palette.textSecondary,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    CompactDiffBox(diffText = diffText, maxHeight = 210.dp * fontScale)
                }
            }
            !planText.isNullOrBlank() -> {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = (if (planExpanded) 280.dp else 148.dp) * fontScale)
                            .clip(RoundedCornerShape(8.dp))
                            .background(palette.inset)
                            .border(1.dp, palette.hairlineStrong, RoundedCornerShape(8.dp))
                            .verticalScroll(rememberScrollState())
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                    ) {
                        Text(
                            text = planText,
                            style = HerdallTextRoles.bodySmall,
                            lineHeight = 19.sp,
                            color = palette.textPrimary,
                        )
                    }
                    if (planText.length > 260) {
                        Text(
                            text = if (planExpanded) "Show less" else "Expand full plan",
                            style = HerdallTextRoles.counter,
                            fontWeight = FontWeight.SemiBold,
                            color = palette.antigravity,
                            modifier = Modifier
                                .clickable(role = Role.Button) { planExpanded = !planExpanded }
                                .padding(vertical = 2.dp),
                        )
                    }
                }
            }
            else -> {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 136.dp * fontScale)
                        .clip(RoundedCornerShape(8.dp))
                        .background(palette.inset)
                        .border(1.dp, palette.hairlineStrong, RoundedCornerShape(8.dp))
                        .verticalScroll(rememberScrollState())
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                ) {
                    Text(
                        text = gate.commandPreview.ifBlank { gate.toolName },
                        style = HerdallTextRoles.bodySmall,
                        lineHeight = 18.sp,
                        fontFamily = FontFamily.Monospace,
                        color = palette.textPrimary,
                    )
                }
            }
        }

        if (gate.remoteAllowed) {
            if (!isExpired) {
                Text(
                    text = gateTimeoutHint(hostName),
                    style = HerdallTextRoles.bodySmall,
                    color = palette.textSecondary,
                )
            }
            val disabled = isBusy
            val onDefer = {
                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                decide(PendingGateAction.DEFER_LOCAL, GateDecision.DEFER_LOCAL)
            }
            val onMoreTime = {
                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                onExtend?.invoke()
                Unit
            }
            if (isExpired) {
                // The phone's window hit 0 but the gate is still open: explain instead of
                // showing a row of disabled buttons.
                GateNoticeLine(
                    text = gateWaitingForHostLabel(hostName),
                    icon = Icons.Rounded.Computer,
                    tint = palette.textSecondary,
                    announce = true,
                )
            } else if (isInteractiveQuestion) {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    GateActionButton(
                        label = "Submit answer",
                        icon = Icons.AutoMirrored.Rounded.Send,
                        tint = palette.running,
                        filled = true,
                        isBusy = isPending(PendingGateAction.ALLOW),
                        enabled = !disabled && assembledAnswers.isNotEmpty(),
                        reducedMotion = reducedMotion,
                        modifier = Modifier.fillMaxWidth(),
                        onClick = {
                            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                            decide(PendingGateAction.ALLOW, GateDecision.ALLOW, answers = assembledAnswers)
                        },
                    )
                    GateSecondaryActions(
                        deferLabel = deferLabel,
                        deferSpokenLabel = deferSpokenLabel,
                        isDeferBusy = isPending(PendingGateAction.DEFER_LOCAL),
                        enabled = !disabled,
                        showMoreTime = canExtend,
                        isExtendBusy = isExtendBusy,
                        hostName = hostName,
                        reducedMotion = reducedMotion,
                        onDefer = onDefer,
                        onMoreTime = onMoreTime,
                    )
                }
            } else if (showSteerDrawer) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(8.dp))
                        .background(palette.surface)
                        .border(1.dp, palette.error.copy(alpha = 0.28f), RoundedCornerShape(8.dp))
                        .padding(10.dp),
                    verticalArrangement = Arrangement.spacedBy(9.dp),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        gate.contextualSteerChips.forEach { chip ->
                            val selected = steerReason == chip
                            Box(
                                modifier = Modifier
                                    .clip(RoundedCornerShape(6.dp))
                                    .background(
                                        if (selected) palette.error.copy(alpha = palette.pillTintAlpha)
                                        else palette.inset
                                    )
                                    .border(
                                        1.dp,
                                        if (selected) palette.error.copy(alpha = 0.45f) else palette.hairlineStrong,
                                        RoundedCornerShape(6.dp),
                                    )
                                    .clickable(role = Role.Button) {
                                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                        steerReason = chip
                                    }
                                    .padding(horizontal = 10.dp, vertical = 7.dp),
                            ) {
                                Text(
                                    text = chip,
                                    style = HerdallTextRoles.label,
                                    fontWeight = FontWeight.Medium,
                                    color = if (selected) palette.error else palette.textSecondary,
                                    maxLines = 1,
                                )
                            }
                        }
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        OutlinedTextField(
                            value = steerReason,
                            onValueChange = { if (it.length <= 500) steerReason = it },
                            placeholder = {
                                Text(
                                    text = stringResource(R.string.steer_deny_placeholder),
                                    style = HerdallTextRoles.bodySmall,
                                    color = palette.textMuted,
                                )
                            },
                            singleLine = true,
                            modifier = Modifier.weight(1f),
                        )
                        VoiceDictationButton(voice = voice, currentText = steerReason)
                    }

                    voice.errorMessage?.let { voiceErr ->
                        Text(
                            text = voiceErr,
                            style = HerdallTextRoles.label,
                            color = palette.waiting,
                            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                        )
                    }

                    AdaptiveActionRow(weights = listOf(1f, 0.65f)) {
                        GateActionButton(
                            label = stringResource(
                                if (steerReason.isBlank()) R.string.steer_deny_now else R.string.steer_deny_and_steer
                            ),
                            icon = Icons.Outlined.Close,
                            tint = palette.error,
                            filled = true,
                            isBusy = isPending(PendingGateAction.DENY),
                            enabled = !disabled,
                            reducedMotion = reducedMotion,
                            onClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                decide(PendingGateAction.DENY, GateDecision.DENY, reason = steerReason.trim().ifEmpty { null })
                            },
                        )
                        GateActionButton(
                            label = stringResource(R.string.common_cancel),
                            icon = Icons.Rounded.ChevronRight,
                            tint = palette.textSecondary,
                            filled = false,
                            isBusy = false,
                            enabled = !isBusy,
                            reducedMotion = reducedMotion,
                            onClick = { showSteerDrawer = false },
                        )
                    }

                    // Same visibility rule as every other branch: lease and remote-allowed only.
                    if (canExtend) {
                        GateMoreTimeButton(
                            isExtendBusy = isExtendBusy,
                            enabled = !disabled,
                            hostName = hostName,
                            reducedMotion = reducedMotion,
                            modifier = Modifier.fillMaxWidth(),
                            onClick = onMoreTime,
                        )
                    }
                }
            } else if (confirmHighRisk && gate.riskLevel == GateRiskLevel.HIGH) {
                if (showHighRiskDialog) {
                    AlertDialog(
                        onDismissRequest = { showHighRiskDialog = false },
                        title = { Text("Allow high-risk action?", color = palette.textPrimary) },
                        text = {
                            Text(
                                text = gate.commandPreview.ifBlank { gate.toolName },
                                color = palette.textSecondary,
                                fontFamily = FontFamily.Monospace,
                                style = HerdallTextRoles.counter,
                            )
                        },
                        confirmButton = {
                            TextButton(
                                onClick = {
                                    showHighRiskDialog = false
                                    confirmHighRisk = false
                                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                    decide(PendingGateAction.ALLOW, GateDecision.ALLOW)
                                },
                            ) {
                                Text("Allow execution", color = palette.error, fontWeight = FontWeight.Bold)
                            }
                        },
                        dismissButton = {
                            TextButton(onClick = { showHighRiskDialog = false }) {
                                Text("Cancel", color = palette.textSecondary)
                            }
                        },
                        containerColor = palette.surfaceElevated,
                    )
                }
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(8.dp))
                        .background(palette.error.copy(alpha = if (palette.isDark) 0.12f else 0.08f))
                        .border(1.dp, palette.error.copy(alpha = 0.38f), RoundedCornerShape(8.dp))
                        .padding(10.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = "High-risk action — hold to allow, or confirm via dialog.",
                        style = HerdallTextRoles.counter,
                        fontWeight = FontWeight.SemiBold,
                        color = palette.error,
                    )
                    AdaptiveActionRow(weights = listOf(1.4f, 0.7f)) {
                        HighRiskHoldToConfirmButton(
                            label = "Hold to allow",
                            tint = palette.error,
                            enabled = !disabled,
                            reducedMotion = reducedMotion,
                            onConfirmed = {
                                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                confirmHighRisk = false
                                decide(PendingGateAction.ALLOW, GateDecision.ALLOW)
                            },
                            // TalkBack and Switch Access cannot press and hold: activating the
                            // control opens the confirmation dialog, which never allows on its
                            // own (WCAG 2.5.7).
                            onAccessibilityActivate = { showHighRiskDialog = true },
                        )
                        GateActionButton(
                            label = "Cancel",
                            icon = Icons.Outlined.Close,
                            tint = palette.textSecondary,
                            filled = false,
                            isBusy = false,
                            enabled = !isBusy,
                            reducedMotion = reducedMotion,
                            onClick = { confirmHighRisk = false },
                        )
                    }
                    TextButton(
                        onClick = {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            showHighRiskDialog = true
                        },
                        enabled = !disabled,
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 48.dp),
                    ) {
                        Text(
                            text = "Allow with confirmation",
                            style = HerdallTextRoles.counter,
                            fontWeight = FontWeight.SemiBold,
                            color = palette.textSecondary,
                            textAlign = TextAlign.Center,
                        )
                    }

                    if (canExtend) {
                        GateMoreTimeButton(
                            isExtendBusy = isExtendBusy,
                            enabled = !disabled,
                            hostName = hostName,
                            reducedMotion = reducedMotion,
                            modifier = Modifier.fillMaxWidth(),
                            onClick = onMoreTime,
                        )
                    }
                }
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    AdaptiveActionRow(weights = listOf(1f, 1f)) {
                        GateActionButton(
                            label = if (gate.kind == GatePromptKind.PLAN_APPROVAL) "Approve" else "Allow",
                            icon = Icons.Rounded.Check,
                            tint = if (gate.riskLevel == GateRiskLevel.HIGH) palette.waiting else palette.running,
                            filled = true,
                            isBusy = isPending(PendingGateAction.ALLOW),
                            enabled = !disabled,
                            reducedMotion = reducedMotion,
                            onClick = {
                                if (gate.riskLevel == GateRiskLevel.HIGH) {
                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    confirmHighRisk = true
                                } else {
                                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                    decide(PendingGateAction.ALLOW, GateDecision.ALLOW)
                                }
                            },
                        )
                        // Opens the steer drawer; the deny itself is sent from there.
                        GateActionButton(
                            label = if (gate.kind == GatePromptKind.PLAN_APPROVAL) "Revise" else "Deny",
                            icon = Icons.Outlined.Close,
                            tint = palette.error,
                            filled = true,
                            isBusy = false,
                            enabled = !disabled,
                            reducedMotion = reducedMotion,
                            onClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                showSteerDrawer = true
                            },
                        )
                    }

                    GateSecondaryActions(
                        deferLabel = deferLabel,
                        deferSpokenLabel = deferSpokenLabel,
                        isDeferBusy = isPending(PendingGateAction.DEFER_LOCAL),
                        enabled = !disabled,
                        showMoreTime = canExtend,
                        isExtendBusy = isExtendBusy,
                        hostName = hostName,
                        reducedMotion = reducedMotion,
                        onDefer = onDefer,
                        onMoreTime = onMoreTime,
                    )

                    val rule = gate.sessionRuleSuggestion?.takeIf { it.isNotBlank() }
                    if (rule != null && gate.riskLevel != GateRiskLevel.HIGH) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(7.dp))
                                .background(palette.antigravity.copy(alpha = palette.pillTintAlpha))
                                .border(1.dp, palette.antigravity.copy(alpha = 0.32f), RoundedCornerShape(7.dp))
                                .clickable(enabled = !disabled, role = Role.Button) {
                                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                    decide(PendingGateAction.ALLOW_FOR_SESSION, GateDecision.ALLOW)
                                }
                                .heightIn(min = 48.dp)
                                .padding(horizontal = 10.dp, vertical = 9.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            if (isPending(PendingGateAction.ALLOW_FOR_SESSION)) {
                                CircularProgressIndicator(
                                    modifier = Modifier.size(13.dp),
                                    strokeWidth = 1.8.dp,
                                    color = palette.antigravity,
                                )
                            } else {
                                Icon(
                                    imageVector = Icons.Rounded.Schedule,
                                    contentDescription = null,
                                    tint = palette.antigravity,
                                    modifier = Modifier.size(14.dp),
                                )
                            }
                            Text(
                                text = "Allow ‘$rule’ for this session (30m)",
                                style = HerdallTextRoles.label,
                                fontWeight = FontWeight.SemiBold,
                                color = palette.antigravity,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        Text(
                            text = stringResource(R.string.rules_gate_scope_hint),
                            style = HerdallTextRoles.caption,
                            color = palette.textMuted,
                        )
                    }
                }
            }
        } else {
            Text(
                text = stringResource(R.string.gate_remote_off_notice),
                style = HerdallTextRoles.bodySmall,
                color = palette.textSecondary,
            )
        }
    }
}

@Composable
fun PassiveQuestionsCard(questions: List<GateQuestionItem>) {
    val palette = LocalHerdallPalette.current
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(palette.surface)
            .border(1.dp, palette.waiting.copy(alpha = 0.35f), RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Icon(
                imageVector = Icons.AutoMirrored.Rounded.HelpOutline,
                contentDescription = null,
                tint = palette.waiting,
                modifier = Modifier.size(13.dp),
            )
            val headerTitle = "Agent question · answer on Mac"
            Text(
                text = headerTitle.uppercase(),
                style = HerdallTextRoles.caption,
                fontWeight = FontWeight.Bold,
                letterSpacing = 0.6.sp,
                color = palette.waiting,
                modifier = Modifier.naturalCaseSemantics(headerTitle),
            )
        }
        questions.forEach { q ->
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(8.dp))
                    .background(palette.inset)
                    .border(1.dp, palette.hairlineStrong, RoundedCornerShape(8.dp))
                    .padding(10.dp),
                verticalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                Text(
                    text = q.question,
                    style = HerdallTextRoles.bodySmall,
                    fontWeight = FontWeight.SemiBold,
                    color = palette.textPrimary,
                )
                q.options.forEach { opt ->
                    Text(
                        text = "• ${opt.label}",
                        style = HerdallTextRoles.counter,
                        color = palette.textSecondary,
                    )
                }
            }
        }
    }
}

@Composable
internal fun PassiveApprovalCard(waiting: WaitingState) {
    val palette = LocalHerdallPalette.current
    val headerTitle = waiting.passiveApprovalToolBadge?.let {
        "Approval · $it · approve on host"
    } ?: "Tool approval · approve on host"
    val codePreview = waiting.passiveApprovalCodePreview
    val caption = waiting.passiveApprovalCaption

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(palette.surface)
            .border(1.dp, palette.waiting.copy(alpha = 0.35f), RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Icon(
                imageVector = Icons.Rounded.FrontHand,
                contentDescription = null,
                tint = palette.waiting,
                modifier = Modifier.size(13.dp),
            )
            Text(
                text = headerTitle.uppercase(),
                style = HerdallTextRoles.caption,
                fontWeight = FontWeight.Bold,
                letterSpacing = 0.6.sp,
                color = palette.waiting,
                modifier = Modifier.naturalCaseSemantics(headerTitle),
            )
        }
        if (codePreview != null) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(8.dp))
                    .background(palette.inset)
                    .border(1.dp, palette.hairlineStrong, RoundedCornerShape(8.dp))
                    .padding(10.dp),
            ) {
                SelectionContainer {
                    Text(
                        text = codePreview,
                        style = HerdallTextRoles.counter,
                        fontFamily = FontFamily.Monospace,
                        color = palette.textPrimary,
                    )
                }
            }
        }
        if (caption != null) {
            Text(
                text = caption,
                style = HerdallTextRoles.counter,
                color = palette.textSecondary,
            )
        }
    }
}

@Composable
internal fun CompactDiffBox(
    diffText: String,
    modifier: Modifier = Modifier,
    wrapLines: Boolean = false,
    maxHeight: Dp = 210.dp,
) {
    val palette = LocalHerdallPalette.current
    val lines = remember(diffText) { diffText.split('\n') }
    val baseModifier = modifier
        .fillMaxWidth()
        .then(if (maxHeight != Dp.Unspecified) Modifier.heightIn(max = maxHeight) else Modifier)
        .clip(RoundedCornerShape(8.dp))
        .background(palette.inset)
        .border(1.dp, palette.hairlineStrong, RoundedCornerShape(8.dp))
        .verticalScroll(rememberScrollState())
        .then(if (wrapLines) Modifier else Modifier.horizontalScroll(rememberScrollState()))
        .padding(vertical = 6.dp)

    Box(modifier = baseModifier) {
        Column(
            modifier = if (wrapLines) Modifier.fillMaxWidth() else Modifier,
            verticalArrangement = Arrangement.spacedBy(1.dp),
        ) {
            lines.forEach { line ->
                val isAdd = line.startsWith("+") && !line.startsWith("+++")
                val isDel = line.startsWith("-") && !line.startsWith("---")
                val isHunk = line.startsWith("@@")
                val fg = when {
                    isAdd -> palette.running
                    isDel -> palette.error
                    isHunk -> palette.antigravity
                    else -> palette.textSecondary
                }
                val bg = when {
                    isAdd -> palette.running.copy(alpha = if (palette.isDark) 0.14f else 0.10f)
                    isDel -> palette.error.copy(alpha = if (palette.isDark) 0.14f else 0.10f)
                    else -> Color.Transparent
                }
                Text(
                    text = line.ifEmpty { " " },
                    style = HerdallTextRoles.label,
                    lineHeight = 16.sp,
                    fontWeight = if (isHunk) FontWeight.SemiBold else FontWeight.Normal,
                    fontFamily = FontFamily.Monospace,
                    color = fg,
                    softWrap = wrapLines,
                    modifier = (if (wrapLines) Modifier.fillMaxWidth() else Modifier)
                        .background(bg)
                        .padding(horizontal = 8.dp, vertical = 1.dp),
                )
            }
        }
    }
}

@Composable
private fun GateActionButton(
    label: String,
    icon: ImageVector,
    tint: Color,
    filled: Boolean,
    isBusy: Boolean,
    enabled: Boolean,
    reducedMotion: Boolean,
    modifier: Modifier = Modifier,
    /** Spoken name when it should differ from the visible label (e.g. the full host name). */
    accessibilityLabel: String? = null,
    /** Labels wrap to a second line at large font scales instead of clipping. */
    maxLines: Int = 2,
    onClick: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val interaction = remember { MutableInteractionSource() }
    val scale = rememberPressScale(interaction, reducedMotion)

    Row(
        modifier = modifier
            .heightIn(min = 48.dp)
            .then(
                if (accessibilityLabel != null) {
                    Modifier.semantics { contentDescription = accessibilityLabel }
                } else {
                    Modifier
                },
            )
            .scale(scale)
            .alpha(if (enabled) 1f else 0.55f)
            .clip(RoundedCornerShape(8.dp))
            .background(if (filled) tint.copy(alpha = palette.pillTintAlpha) else palette.surface)
            .border(
                1.dp,
                if (filled) tint.copy(alpha = 0.38f) else palette.hairlineStrong,
                RoundedCornerShape(8.dp),
            )
            .clickable(
                interactionSource = interaction,
                indication = null,
                enabled = enabled,
                role = Role.Button,
                onClick = onClick,
            )
            .padding(horizontal = 8.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(5.dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (isBusy) {
            CircularProgressIndicator(
                modifier = Modifier.size(13.dp),
                strokeWidth = 1.8.dp,
                color = tint,
            )
        } else {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = tint,
                modifier = Modifier.size(14.dp),
            )
        }
        Text(
            text = label,
            style = HerdallTextRoles.bodySmall,
            fontWeight = FontWeight.SemiBold,
            color = tint,
            maxLines = maxLines,
            overflow = TextOverflow.Ellipsis,
            textAlign = TextAlign.Center,
            // With an explicit spoken name, the visible text must not be read a second time.
            modifier = if (accessibilityLabel != null) Modifier.clearAndSetSemantics {} else Modifier,
        )
    }
}

/**
 * Secondary gate actions: hand the decision back to the computer (`DEFER_LOCAL`) and, on a
 * lease-capable gate, "More time". Both labels may wrap to two lines rather than truncate, and
 * the pair stacks when either label no longer fits on one line beside the other.
 */
@Composable
private fun GateSecondaryActions(
    deferLabel: String,
    deferSpokenLabel: String,
    /** True only while this card's own defer decision is in flight. */
    isDeferBusy: Boolean,
    enabled: Boolean,
    showMoreTime: Boolean,
    isExtendBusy: Boolean,
    hostName: String?,
    reducedMotion: Boolean,
    onDefer: () -> Unit,
    onMoreTime: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    AdaptiveActionRow(weights = if (showMoreTime) listOf(1f, 1f) else listOf(1f)) {
        GateActionButton(
            label = deferLabel,
            icon = Icons.Rounded.Computer,
            tint = palette.textSecondary,
            filled = false,
            isBusy = isDeferBusy,
            enabled = enabled,
            reducedMotion = reducedMotion,
            accessibilityLabel = deferSpokenLabel,
            onClick = onDefer,
        )
        if (showMoreTime) {
            GateMoreTimeButton(
                isExtendBusy = isExtendBusy,
                enabled = enabled,
                hostName = hostName,
                reducedMotion = reducedMotion,
                onClick = onMoreTime,
            )
        }
    }
}

/**
 * Draws a label in capitals while TalkBack reads the natural-case [text] (the counterpart of iOS
 * `.textCase(.uppercase)`): pair it with `text = text.uppercase()` on the same `Text`.
 */
private fun Modifier.naturalCaseSemantics(text: String): Modifier =
    semantics { contentDescription = text }

/** A decision the gate card sent, so only the button that sent it shows a spinner. */
private enum class PendingGateAction { ALLOW, ALLOW_FOR_SESSION, DENY, DEFER_LOCAL }

/**
 * One row while every child's single-line content fits its share of the width; otherwise the
 * children stack full-width, one per line (the Compose counterpart of the iOS `ViewThatFits`
 * rows), so large font scales stack actions instead of clipping their labels.
 *
 * With [weights] (one per child), row children get proportional widths and equal heights.
 * Without, children keep their natural widths and spread to both edges.
 */
@Composable
private fun AdaptiveActionRow(
    modifier: Modifier = Modifier,
    weights: List<Float>? = null,
    spacing: Dp = 8.dp,
    content: @Composable () -> Unit,
) {
    Layout(content = content, modifier = modifier.fillMaxWidth()) { measurables, constraints ->
        if (measurables.isEmpty()) return@Layout layout(constraints.minWidth, constraints.minHeight) {}
        val gap = spacing.roundToPx()
        val count = measurables.size
        val intrinsic = measurables.map { it.maxIntrinsicWidth(Constraints.Infinity) }
        val maxWidth = if (constraints.hasBoundedWidth) {
            constraints.maxWidth
        } else {
            intrinsic.sum() + gap * (count - 1)
        }
        val rowWidth = (maxWidth - gap * (count - 1)).coerceAtLeast(0)
        val childWeights = measurables.indices.map { weights?.getOrNull(it) ?: 1f }
        val weightSum = childWeights.sum().takeIf { it > 0f } ?: 1f

        // Row widths: proportional shares (the last child takes the rounding remainder) or natural.
        val rowWidths: List<Int>? = if (weights != null) {
            val shares = childWeights.map { (rowWidth * it / weightSum).toInt() }.toMutableList()
            shares[count - 1] = rowWidth - shares.dropLast(1).sum()
            shares.takeIf { s -> intrinsic.indices.all { intrinsic[it] <= s[it] } }
        } else {
            intrinsic.takeIf { it.sum() <= rowWidth }
        }

        if (rowWidths != null) {
            val rowHeight = if (weights != null) {
                measurables.indices.maxOf { measurables[it].minIntrinsicHeight(rowWidths[it]) }
            } else {
                0
            }
            val placeables = measurables.mapIndexed { i, m ->
                if (weights != null) {
                    m.measure(Constraints.fixed(rowWidths[i], rowHeight.coerceAtLeast(0)))
                } else {
                    m.measure(Constraints(maxWidth = rowWidths[i]))
                }
            }
            val height = placeables.maxOf { it.height }.coerceAtLeast(constraints.minHeight)
            layout(maxWidth, height) {
                if (weights != null) {
                    var x = 0
                    placeables.forEach { p ->
                        p.placeRelative(x, (height - p.height) / 2)
                        x += p.width + gap
                    }
                } else {
                    // Spread to both edges, like Arrangement.SpaceBetween.
                    val free = (maxWidth - placeables.sumOf { it.width }).coerceAtLeast(0)
                    val between = if (count > 1) free / (count - 1) else 0
                    var x = 0
                    placeables.forEach { p ->
                        p.placeRelative(x, (height - p.height) / 2)
                        x += p.width + between
                    }
                }
            }
        } else {
            val placeables = measurables.map { m ->
                if (weights != null) {
                    m.measure(Constraints.fixedWidth(maxWidth))
                } else {
                    m.measure(Constraints(maxWidth = maxWidth))
                }
            }
            val height = (placeables.sumOf { it.height } + gap * (count - 1))
                .coerceAtLeast(constraints.minHeight)
            layout(maxWidth, height) {
                var y = 0
                placeables.forEach { p ->
                    p.placeRelative(0, y)
                    y += p.height + gap
                }
            }
        }
    }
}

/**
 * "More time" on a lease-capable gate. Shown in every gate sub-state (default row, question,
 * steer drawer, high-risk confirm) whenever the caller's `canExtend` holds. The spoken name
 * carries the same hint string as the iOS hint and Mac tooltip/hint: the last extension can add
 * less than a minute because the daemon caps it at the lease's max expiry.
 */
@Composable
private fun GateMoreTimeButton(
    isExtendBusy: Boolean,
    enabled: Boolean,
    hostName: String?,
    reducedMotion: Boolean,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    GateActionButton(
        label = "More time",
        icon = Icons.Rounded.Schedule,
        tint = palette.textSecondary,
        filled = false,
        isBusy = isExtendBusy,
        enabled = enabled && !isExtendBusy,
        reducedMotion = reducedMotion,
        modifier = modifier,
        accessibilityLabel = "More time. ${gateMoreTimeHint(hostName)}",
        maxLines = 2,
        onClick = onClick,
    )
}

/** Shared "More time" hint copy (same string on iOS, Mac tooltip and Mac accessibility hint). */
private fun gateMoreTimeHint(hostName: String?): String =
    "Adds up to a minute before this goes back to ${hostDisplayName(hostName)}."

/** One-line status in the gate area (icon + text, so the state never rests on color alone). */
@Composable
private fun GateNoticeLine(
    text: String,
    icon: ImageVector,
    tint: Color,
    modifier: Modifier = Modifier,
    /** Announce politely when the line appears or changes (TalkBack live region). */
    announce: Boolean = false,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = 24.dp)
            .semantics(mergeDescendants = true) {
                if (announce) liveRegion = LiveRegionMode.Polite
            },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = tint,
            modifier = Modifier.size(15.dp),
        )
        Text(
            text = text,
            style = HerdallTextRoles.bodySmall,
            lineHeight = 18.sp,
            fontWeight = FontWeight.Medium,
            color = tint,
            modifier = Modifier.weight(1f),
        )
    }
}

@Composable
private fun HighRiskHoldToConfirmButton(
    label: String,
    tint: Color,
    enabled: Boolean,
    reducedMotion: Boolean,
    modifier: Modifier = Modifier,
    onConfirmed: () -> Unit,
    /**
     * The semantics click (TalkBack double-tap, Switch Access): must open the confirmation
     * dialog and never confirm directly, since assistive tech cannot press and hold.
     */
    onAccessibilityActivate: () -> Unit,
) {
    val haptics = LocalHapticFeedback.current
    val scope = rememberCoroutineScope()
    val progress = remember { Animatable(0f) }
    var isHolding by remember { mutableStateOf(false) }
    val currentOnConfirmed by rememberUpdatedState(onConfirmed)

    Box(
        modifier = modifier
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(8.dp))
            .background(tint.copy(alpha = if (enabled) 0.16f else 0.08f))
            .border(1.dp, tint.copy(alpha = if (enabled) 0.55f else 0.25f), RoundedCornerShape(8.dp))
            .pointerInput(enabled) {
                if (!enabled) return@pointerInput
                detectTapGestures(
                    onPress = {
                        isHolding = true
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        val holdJob = scope.launch {
                            progress.snapTo(0f)
                            if (reducedMotion) {
                                delay(850L)
                                progress.snapTo(1f)
                            } else {
                                progress.animateTo(
                                    targetValue = 1f,
                                    animationSpec = tween(durationMillis = 850, easing = LinearEasing),
                                )
                            }
                            isHolding = false
                            currentOnConfirmed()
                        }
                        try {
                            tryAwaitRelease()
                        } finally {
                            if (holdJob.isActive) {
                                holdJob.cancel()
                            }
                            isHolding = false
                            scope.launch { progress.snapTo(0f) }
                        }
                    },
                )
            }
            // The hold progress fills the whole button, however tall a wrapped label makes it.
            .drawBehind {
                val fillWidth = size.width * progress.value.coerceIn(0f, 1f)
                if (fillWidth > 0f) {
                    val x = if (layoutDirection == LayoutDirection.Rtl) size.width - fillWidth else 0f
                    drawRect(color = tint, topLeft = Offset(x, 0f), size = Size(fillWidth, size.height))
                }
            }
            .clearAndSetSemantics {
                role = Role.Button
                contentDescription = "$label. Press and hold to allow."
                if (enabled) {
                    onClick(label = "confirm in a dialog") {
                        onAccessibilityActivate()
                        true
                    }
                } else {
                    disabled()
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
        ) {
            Icon(
                imageVector = Icons.Rounded.WarningAmber,
                contentDescription = null,
                tint = if (progress.value > 0.45f) Color.White else tint,
                modifier = Modifier.size(16.dp),
            )
            // Both labels are laid out and only the current one is drawn, so the button keeps the
            // size of the longer label and AdaptiveActionRow never re-lays out mid-press.
            Box(contentAlignment = Alignment.Center) {
                listOf(label to !isHolding, "Keep holding…" to isHolding).forEach { (text, shown) ->
                    Text(
                        text = text,
                        style = HerdallTextRoles.bodySmall,
                        fontWeight = FontWeight.Bold,
                        color = if (progress.value > 0.45f) Color.White else tint,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        textAlign = TextAlign.Center,
                        modifier = Modifier.alpha(if (shown) 1f else 0f),
                    )
                }
            }
        }
    }
}

