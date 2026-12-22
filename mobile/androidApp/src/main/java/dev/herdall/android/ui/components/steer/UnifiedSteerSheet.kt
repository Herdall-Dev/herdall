package dev.herdall.android.ui.components.steer

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.PauseCircle
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.herdall.android.R
import dev.herdall.android.ui.components.VoiceDictationButton
import dev.herdall.android.ui.components.rememberOnDeviceVoiceDictator
import dev.herdall.android.ui.theme.HerdallTextRoles
import dev.herdall.android.ui.theme.LocalHerdallPalette
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.HandoffResponse
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.SteeringMode

enum class SteerSheetMode {
    REPLY_IDLE,
    NOTE_NOW,
    AFTER_STEP,
    PAUSE,
    HANDOFF,
}

/**
 * Phase 3 Unified `Steer` (`Yönlendir`) sheet (F06):
 * Consolidates mid-flight redirect (`Now`), queued follow-up (`After step`), Safe Brake (`Pause`),
 * and Guided 4-step `Hand off` into one sheet with explicit mode tabs and shared on-device dictation.
 */
@Composable
fun UnifiedSteerSheetContent(
    session: SessionSnapshot,
    initialMode: SteerSheetMode,
    canSteer: Boolean,
    isBusy: Boolean,
    inboxEnabled: Boolean,
    inboxBusy: Boolean,
    showHandoff: Boolean,
    handoffResponse: HandoffResponse?,
    handoffBusy: Boolean,
    handoffError: String?,
    remoteHandoffEnabled: Boolean,
    remoteIdleReplyEnabled: Boolean = false,
    onSendNote: (SteeringMode, String) -> Unit,
    onReplyIdleSession: (String) -> Unit = {},
    onCancelQueued: () -> Unit,
    onRequestBrake: (String?) -> Unit,
    onUploadImageUri: (Uri, String?) -> Unit,
    onRequestHandoff: (AgentKind?) -> Unit,
    onLaunchPlanMode: (AgentKind) -> Unit,
    onClose: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current

    val availableModes = remember(session.status, showHandoff, session.isCustomRun, session.supportsIdleCliResume) {
        buildList {
            if ((session.isCompletedState || session.status == SessionStatus.IDLE) && session.supportsIdleCliResume) {
                add(SteerSheetMode.REPLY_IDLE)
            }
            if (session.status == SessionStatus.RUNNING || session.status == SessionStatus.WAITING_INPUT) {
                add(SteerSheetMode.NOTE_NOW)
            }
            add(SteerSheetMode.AFTER_STEP)
            if (session.status == SessionStatus.RUNNING) {
                add(SteerSheetMode.PAUSE)
            }
            if (showHandoff && !session.isCustomRun) {
                add(SteerSheetMode.HANDOFF)
            }
        }
    }

    var activeMode by remember(session.sessionKey, initialMode) {
        mutableStateOf(if (initialMode in availableModes) initialMode else availableModes.first())
    }
    var noteText by remember(session.sessionKey) { mutableStateOf("") }
    var pauseReason by remember(session.sessionKey) { mutableStateOf("") }

    val voice = rememberOnDeviceVoiceDictator { transcript ->
        if (activeMode == SteerSheetMode.PAUSE) {
            pauseReason = transcript
        } else {
            noteText = transcript
        }
    }

    val imagePickerLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.GetContent(),
    ) { uri: Uri? ->
        if (uri != null) {
            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
            onUploadImageUri(uri, noteText.trim().takeIf { it.isNotEmpty() })
        }
    }

    LaunchedEffect(activeMode, session.sessionKey) {
        if (activeMode == SteerSheetMode.HANDOFF &&
            handoffResponse?.sessionKey != session.sessionKey &&
            !handoffBusy
        ) {
            onRequestHandoff(null)
        }
    }

    val quickChips = listOf(
        stringResource(R.string.steer_chip_minimal_diff),
        stringResource(R.string.steer_chip_run_tests),
        stringResource(R.string.steer_chip_no_unrelated),
        stringResource(R.string.steer_chip_summarize),
    )

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp)
            .padding(bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = stringResource(R.string.steer_title),
                style = HerdallTextRoles.headline,
                color = palette.textPrimary,
            )
            TextButton(
                onClick = {
                    voice.stop()
                    onClose()
                },
                modifier = Modifier.heightIn(min = 48.dp),
            ) {
                Text(
                    text = stringResource(R.string.common_done),
                    style = HerdallTextRoles.body.copy(fontWeight = FontWeight.SemiBold),
                    color = palette.antigravity,
                )
            }
        }

        // Explicit mode selector pills
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            availableModes.forEach { mode ->
                val isSelected = activeMode == mode
                val label = when (mode) {
                    SteerSheetMode.REPLY_IDLE -> stringResource(R.string.steer_mode_reply_idle)
                    SteerSheetMode.NOTE_NOW -> stringResource(R.string.steer_mode_now)
                    SteerSheetMode.AFTER_STEP -> stringResource(R.string.steer_mode_after_step)
                    SteerSheetMode.PAUSE -> stringResource(R.string.steer_mode_pause)
                    SteerSheetMode.HANDOFF -> stringResource(R.string.steer_mode_handoff)
                }
                Surface(
                    shape = RoundedCornerShape(10.dp),
                    color = if (isSelected) palette.antigravity.copy(alpha = palette.pillTintAlpha) else palette.surface,
                    border = BorderStroke(
                        1.dp,
                        if (isSelected) palette.antigravity.copy(alpha = 0.45f) else palette.hairlineStrong,
                    ),
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        voice.stop()
                        activeMode = mode
                    },
                    modifier = Modifier
                        .heightIn(min = 48.dp)
                        .semantics { selected = isSelected },
                ) {
                    Box(
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = label,
                            style = HerdallTextRoles.bodySmall.copy(
                                fontWeight = if (isSelected) FontWeight.Bold else FontWeight.SemiBold,
                            ),
                            color = if (isSelected) palette.antigravity else palette.textSecondary,
                        )
                    }
                }
            }
        }

        when {
            activeMode == SteerSheetMode.HANDOFF -> {
                GuidedHandoffContent(
                    response = handoffResponse?.takeIf { it.sessionKey == session.sessionKey },
                    liveSession = session,
                    isBusy = handoffBusy,
                    errorMessage = handoffError,
                    canSteer = canSteer,
                    steeringBusy = isBusy,
                    remoteHandoffEnabled = remoteHandoffEnabled,
                    onSelectTarget = onRequestHandoff,
                    onRequestBrake = { onRequestBrake(null) },
                    onLaunchPlanMode = onLaunchPlanMode,
                    onRetry = { onRequestHandoff(handoffResponse?.recommendedTarget) },
                )
            }

            activeMode == SteerSheetMode.REPLY_IDLE -> {
                if (!remoteIdleReplyEnabled) {
                    Text(
                        text = stringResource(R.string.steer_reply_idle_off_notice),
                        style = HerdallTextRoles.bodySmall,
                        color = palette.textSecondary,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(palette.surface)
                            .padding(14.dp),
                    )
                } else {
                    Text(
                        text = stringResource(R.string.steer_reply_idle_explain, session.agent.displayName),
                        style = HerdallTextRoles.bodySmall,
                        color = palette.textSecondary,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .background(palette.surface)
                            .padding(12.dp),
                    )
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        quickChips.forEach { chip ->
                            Surface(
                                shape = RoundedCornerShape(8.dp),
                                color = palette.surface,
                                border = BorderStroke(1.dp, palette.hairlineStrong),
                                onClick = {
                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    noteText = chip
                                },
                                modifier = Modifier.heightIn(min = 38.dp),
                            ) {
                                Box(
                                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text(
                                        text = chip,
                                        style = HerdallTextRoles.label,
                                        color = palette.textSecondary,
                                    )
                                }
                            }
                        }
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        OutlinedTextField(
                            value = noteText,
                            onValueChange = { if (it.length <= 500) noteText = it },
                            placeholder = {
                                Text(
                                    text = stringResource(R.string.steer_placeholder_reply_idle),
                                    style = HerdallTextRoles.bodySmall,
                                    color = palette.textMuted,
                                )
                            },
                            singleLine = true,
                            modifier = Modifier.weight(1f),
                        )
                        VoiceDictationButton(voice = voice, currentText = noteText)
                    }
                    voice.errorMessage?.let { voiceErr ->
                        Text(
                            text = voiceErr,
                            style = HerdallTextRoles.label,
                            color = palette.waiting,
                            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                        )
                    }
                    Button(
                        onClick = {
                            voice.stop()
                            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                            onReplyIdleSession(noteText.trim())
                            noteText = ""
                        },
                        enabled = !isBusy && noteText.isNotBlank(),
                        shape = RoundedCornerShape(11.dp),
                        colors = ButtonDefaults.buttonColors(
                            containerColor = palette.antigravity,
                            contentColor = palette.onAccent,
                        ),
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 48.dp),
                    ) {
                        Text(
                            text = stringResource(R.string.steer_send_reply),
                            style = HerdallTextRoles.body.copy(fontWeight = FontWeight.SemiBold),
                        )
                    }
                }
            }

            !canSteer -> {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(palette.surface)
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Text(
                        text = stringResource(R.string.steering_off_notice),
                        style = HerdallTextRoles.bodySmall,
                        color = palette.textSecondary,
                    )
                    if (inboxEnabled) {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(min = 48.dp)
                                .clip(RoundedCornerShape(10.dp))
                                .background(palette.surfaceElevated)
                                .border(1.dp, palette.hairlineStrong, RoundedCornerShape(10.dp))
                                .clickable(enabled = !inboxBusy, role = Role.Button) {
                                    imagePickerLauncher.launch("image/*")
                                }
                                .padding(horizontal = 12.dp, vertical = 10.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.Image,
                                    contentDescription = null,
                                    tint = palette.antigravity,
                                    modifier = Modifier.size(18.dp),
                                )
                                Text(
                                    text = stringResource(
                                        if (inboxBusy) R.string.sending_screenshot_to_computer
                                        else R.string.send_screenshot_to_computer
                                    ),
                                    style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                                    color = palette.textPrimary,
                                )
                            }
                        }
                    }
                }
            }

            activeMode == SteerSheetMode.PAUSE -> {
                Text(
                    text = stringResource(R.string.steer_pause_explain),
                    style = HerdallTextRoles.bodySmall,
                    color = palette.textSecondary,
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    OutlinedTextField(
                        value = pauseReason,
                        onValueChange = { if (it.length <= 500) pauseReason = it },
                        placeholder = {
                            Text(
                                text = stringResource(R.string.steer_placeholder_pause_reason),
                                style = HerdallTextRoles.bodySmall,
                                color = palette.textMuted,
                            )
                        },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    VoiceDictationButton(voice = voice, currentText = pauseReason)
                }
                voice.errorMessage?.let { voiceErr ->
                    Text(
                        text = voiceErr,
                        style = HerdallTextRoles.label,
                        color = palette.waiting,
                        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    )
                }
                Button(
                    onClick = {
                        voice.stop()
                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        onRequestBrake(pauseReason.trim().takeIf { it.isNotEmpty() })
                        pauseReason = ""
                    },
                    enabled = !isBusy && !session.brakePending,
                    shape = RoundedCornerShape(11.dp),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = palette.error,
                        contentColor = palette.onError,
                    ),
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.PauseCircle,
                        contentDescription = null,
                        modifier = Modifier.size(18.dp),
                    )
                    Spacer(Modifier.width(6.dp))
                    Text(
                        text = stringResource(R.string.steer_pause_turn),
                        style = HerdallTextRoles.body.copy(fontWeight = FontWeight.SemiBold),
                    )
                }
            }

            else -> {
                val isWhisper = activeMode == SteerSheetMode.NOTE_NOW
                val wireMode = if (isWhisper) SteeringMode.WHISPER else SteeringMode.TURN_END

                if (session.isCompletedState || session.status == SessionStatus.IDLE) {
                    Text(
                        text = stringResource(R.string.steer_idle_note_hint),
                        style = HerdallTextRoles.bodySmall,
                        color = palette.textSecondary,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .background(palette.surface)
                            .padding(12.dp),
                    )
                }

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    quickChips.forEach { chip ->
                        Surface(
                            shape = RoundedCornerShape(8.dp),
                            color = palette.surface,
                            border = BorderStroke(1.dp, palette.hairlineStrong),
                            onClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                noteText = chip
                            },
                            modifier = Modifier.heightIn(min = 38.dp),
                        ) {
                            Box(
                                modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                Text(
                                    text = chip,
                                    style = HerdallTextRoles.label.copy(fontWeight = FontWeight.Medium),
                                    color = palette.textSecondary,
                                    maxLines = 1,
                                )
                            }
                        }
                    }
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    OutlinedTextField(
                        value = noteText,
                        onValueChange = { if (it.length <= 500) noteText = it },
                        placeholder = {
                            Text(
                                text = stringResource(
                                    if (isWhisper) R.string.steer_placeholder_now
                                    else R.string.steer_placeholder_after_step
                                ),
                                style = HerdallTextRoles.bodySmall,
                                color = palette.textMuted,
                            )
                        },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    VoiceDictationButton(voice = voice, currentText = noteText)
                    if (inboxEnabled) {
                        Box(
                            modifier = Modifier
                                .size(48.dp)
                                .clip(RoundedCornerShape(8.dp))
                                .background(palette.surface)
                                .border(1.dp, palette.hairlineStrong, RoundedCornerShape(8.dp))
                                .clickable(enabled = !inboxBusy, role = Role.Button) {
                                    imagePickerLauncher.launch("image/*")
                                },
                            contentAlignment = Alignment.Center,
                        ) {
                            if (inboxBusy) {
                                CircularProgressIndicator(
                                    color = palette.antigravity,
                                    strokeWidth = 2.dp,
                                    modifier = Modifier.size(18.dp),
                                )
                            } else {
                                Icon(
                                    imageVector = Icons.Rounded.Image,
                                    contentDescription = stringResource(R.string.send_screenshot_to_agent),
                                    tint = palette.textSecondary,
                                    modifier = Modifier.size(20.dp),
                                )
                            }
                        }
                    }
                }

                voice.errorMessage?.let { voiceErr ->
                    Text(
                        text = voiceErr,
                        style = HerdallTextRoles.label,
                        color = palette.waiting,
                        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    )
                }

                Button(
                    onClick = {
                        voice.stop()
                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        onSendNote(wireMode, noteText.trim())
                        noteText = ""
                    },
                    enabled = !isBusy && noteText.isNotBlank(),
                    shape = RoundedCornerShape(11.dp),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = palette.antigravity,
                        contentColor = palette.onAccent,
                    ),
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp),
                ) {
                    Text(
                        text = stringResource(
                            if (isWhisper) R.string.steer_send_now else R.string.steer_queue_after_step
                        ),
                        style = HerdallTextRoles.body.copy(fontWeight = FontWeight.SemiBold),
                    )
                }
            }
        }

        if (canSteer && (session.pendingSteeringCount > 0 || session.brakePending) && activeMode != SteerSheetMode.HANDOFF) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(palette.waiting.copy(alpha = 0.09f))
                    .padding(horizontal = 12.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = if (session.brakePending) {
                        stringResource(R.string.steer_pause_pending_banner)
                    } else {
                        stringResource(R.string.steer_queued_notes_count, session.pendingSteeringCount)
                    },
                    style = HerdallTextRoles.label,
                    color = palette.waiting,
                    modifier = Modifier.weight(1f),
                )
                TextButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        onCancelQueued()
                    },
                    modifier = Modifier.heightIn(min = 48.dp),
                ) {
                    Text(
                        text = stringResource(R.string.steer_clear_queued),
                        style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                        color = palette.error,
                    )
                }
            }
        }
    }
}
