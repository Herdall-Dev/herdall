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
fun HostFleetSheetContent(
    hosts: List<PairedHostConfig>,
    activeHostId: String?,
    connection: ConnectionState,
    onSelectHost: (String) -> Unit,
    onUnpairHost: (String) -> Unit,
    onPairAnother: () -> Unit,
    onOpenSettings: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    var hostPendingUnpair by remember { mutableStateOf<PairedHostConfig?>(null) }

    hostPendingUnpair?.let { target ->
        AlertDialog(
            onDismissRequest = { hostPendingUnpair = null },
            title = { Text("Unpair ${target.hostName}?", color = palette.textPrimary) },
            text = {
                Text(
                    text = "This device will stop receiving live updates and push alerts from ${target.hostName}.",
                    color = palette.textSecondary,
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        hostPendingUnpair = null
                        onUnpairHost(target.hostId)
                    },
                ) {
                    Text("Unpair", color = palette.error)
                }
            },
            dismissButton = {
                TextButton(onClick = { hostPendingUnpair = null }) {
                    Text("Cancel", color = palette.textSecondary)
                }
            },
            containerColor = palette.surfaceElevated,
        )
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp)
            .padding(bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = "PAIRED HOSTS",
                style = HerdallTextRoles.label,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.Bold,
                letterSpacing = 0.8.sp,
                color = palette.textMuted,
            )
            Text(
                text = "${hosts.size} ${if (hosts.size == 1) "host" else "hosts"}",
                style = HerdallTextRoles.label,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.SemiBold,
                color = palette.textSecondary,
            )
        }

        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (host in hosts) {
                val isActive = host.hostId == activeHostId
                val badgeText = if (isActive) {
                    when (connection) {
                        is ConnectionState.Connected -> connection.transport.label.uppercase()
                        is ConnectionState.HostOffline -> "OFFLINE"
                        is ConnectionState.Connecting -> "CONNECTING"
                        is ConnectionState.Reconnecting -> "RETRY"
                        is ConnectionState.Revoked -> "REVOKED"
                        ConnectionState.Unpaired -> "STANDBY"
                    }
                } else {
                    if (host.hasRelay) "STANDBY · RELAY" else "STANDBY · LAN"
                }
                val dotColor = if (isActive) {
                    when (connection) {
                        is ConnectionState.Connected -> palette.running
                        is ConnectionState.Connecting, is ConnectionState.Reconnecting -> palette.waiting
                        is ConnectionState.Revoked -> palette.error
                        else -> palette.textMuted
                    }
                } else {
                    palette.textMuted
                }

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 64.dp)
                        .clip(RoundedCornerShape(14.dp))
                        .background(if (isActive) palette.surfaceElevated else palette.surface)
                        .border(
                            width = 1.dp,
                            color = if (isActive) palette.antigravity.copy(alpha = 0.45f) else palette.hairline,
                            shape = RoundedCornerShape(14.dp),
                        )
                        .clickable(role = Role.Button) {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            onSelectHost(host.hostId)
                        }
                        .padding(start = 14.dp, end = 6.dp, top = 10.dp, bottom = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        imageVector = if (host.isRelayOnly) Icons.Rounded.Dns else Icons.Rounded.Computer,
                        contentDescription = null,
                        tint = if (isActive) palette.antigravity else palette.textSecondary,
                        modifier = Modifier.size(20.dp),
                    )
                    Spacer(Modifier.width(12.dp))
                    Column(
                        modifier = Modifier.weight(1f),
                        verticalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(dotColor),
                            )
                            Text(
                                text = host.hostName,
                                style = HerdallTextRoles.subheadline,
                                fontWeight = FontWeight.SemiBold,
                                color = palette.textPrimary,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = badgeText,
                                style = HerdallTextRoles.caption,
                                fontFamily = FontFamily.Monospace,
                                fontWeight = FontWeight.SemiBold,
                                color = if (isActive) dotColor else palette.textMuted,
                                modifier = Modifier
                                    .clip(RoundedCornerShape(5.dp))
                                    .background(palette.canvas.copy(alpha = 0.7f))
                                    .padding(horizontal = 6.dp, vertical = 2.dp),
                            )
                        }
                        Text(
                            text = "${host.endpointDisplay} · ${host.shortFingerprint}…",
                            style = HerdallTextRoles.label,
                            fontFamily = FontFamily.Monospace,
                            color = palette.textMuted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    if (isActive) {
                        Icon(
                            imageVector = Icons.Rounded.Check,
                            contentDescription = "Active host",
                            tint = palette.antigravity,
                            modifier = Modifier
                                .padding(horizontal = 6.dp)
                                .size(18.dp),
                        )
                    }
                    Box(
                        modifier = Modifier
                            .size(48.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .clickable(role = Role.Button) {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                hostPendingUnpair = host
                            }
                            .clearAndSetSemantics {
                                contentDescription = "Unpair ${host.hostName}"
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.DeleteOutline,
                            contentDescription = null,
                            tint = palette.textMuted,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }
        }

        HorizontalDivider(thickness = 1.dp, color = palette.hairline)

        Button(
            onClick = {
                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                onPairAnother()
            },
            shape = RoundedCornerShape(12.dp),
            colors = ButtonDefaults.buttonColors(
                containerColor = palette.textPrimary,
                contentColor = palette.canvas,
            ),
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp),
        ) {
            Icon(
                imageVector = Icons.Rounded.Add,
                contentDescription = null,
                modifier = Modifier.size(18.dp),
            )
            Spacer(Modifier.width(8.dp))
            Text("Pair Another Host (Mac or VPS)", fontWeight = FontWeight.SemiBold)
        }

        OutlinedButton(
            onClick = {
                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                onOpenSettings()
            },
            shape = RoundedCornerShape(12.dp),
            border = BorderStroke(1.dp, palette.hairlineStrong),
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp),
        ) {
            Icon(
                imageVector = Icons.Rounded.Tune,
                contentDescription = null,
                tint = palette.textPrimary,
                modifier = Modifier.size(17.dp),
            )
            Spacer(Modifier.width(8.dp))
            Text("Host & App Settings", color = palette.textPrimary, fontWeight = FontWeight.Medium)
        }
    }
}

