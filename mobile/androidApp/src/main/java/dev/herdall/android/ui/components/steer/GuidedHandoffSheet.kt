package dev.herdall.android.ui.components.steer

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.PauseCircle
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.herdall.android.R
import dev.herdall.android.ui.components.quotaTone
import dev.herdall.android.ui.theme.HerdallTextRoles
import dev.herdall.android.ui.theme.LocalHerdallPalette
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.HandoffResponse
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus

/**
 * Guided 4-step handoff content (F06):
 * 1. Pause current agent (inline Safe Brake when still running)
 * 2. Choose backup agent
 * 3. Review secret-redacted brief (Copy + Share)
 * 4. Start on your computer in read-only Plan Mode (when supported)
 */
@Composable
fun GuidedHandoffContent(
    response: HandoffResponse?,
    liveSession: SessionSnapshot?,
    isBusy: Boolean,
    errorMessage: String?,
    canSteer: Boolean,
    steeringBusy: Boolean,
    remoteHandoffEnabled: Boolean = false,
    onSelectTarget: (AgentKind) -> Unit,
    onRequestBrake: (() -> Unit)? = null,
    onLaunchPlanMode: ((AgentKind) -> Unit)? = null,
    onRetry: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    val context = LocalContext.current
    val haptics = LocalHapticFeedback.current
    var copied by remember(response?.sessionKey, response?.recommendedTarget) { mutableStateOf(false) }

    val sourceIsRunning = liveSession?.let { it.status == SessionStatus.RUNNING }
        ?: (response?.sourceStillRunning == true)
    val sourceBrakePending = liveSession?.brakePending == true

    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        when {
            isBusy && response == null -> {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(palette.surface)
                        .padding(16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    CircularProgressIndicator(
                        color = palette.antigravity,
                        strokeWidth = 2.dp,
                        modifier = Modifier.size(18.dp),
                    )
                    Text(
                        text = stringResource(R.string.handoff_preparing),
                        style = HerdallTextRoles.bodySmall,
                        color = palette.textSecondary,
                    )
                }
            }

            errorMessage != null && response == null -> {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(palette.surface)
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(
                        text = errorMessage,
                        style = HerdallTextRoles.bodySmall,
                        color = palette.waiting,
                    )
                    if (onRetry != null) {
                        OutlinedButton(
                            onClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                onRetry()
                            },
                            shape = RoundedCornerShape(9.dp),
                            border = BorderStroke(1.dp, palette.antigravity.copy(alpha = 0.45f)),
                            modifier = Modifier.heightIn(min = 48.dp),
                        ) {
                            Text(
                                text = stringResource(R.string.common_retry),
                                style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                                color = palette.antigravity,
                            )
                        }
                    }
                }
            }

            response != null -> {
                // Step 1: Pause current agent (inline Safe Brake reuse when source is still running)
                if (sourceIsRunning || response.sourceStillRunning) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(palette.waiting.copy(alpha = 0.10f))
                            .border(1.dp, palette.waiting.copy(alpha = 0.32f), RoundedCornerShape(12.dp))
                            .padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Text(
                            text = stringResource(R.string.handoff_step1_title),
                            style = HerdallTextRoles.label.copy(fontWeight = FontWeight.Bold),
                            color = palette.waiting,
                        )
                        if (sourceBrakePending) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.PauseCircle,
                                    contentDescription = null,
                                    tint = palette.waiting,
                                    modifier = Modifier.size(18.dp),
                                )
                                Text(
                                    text = stringResource(R.string.handoff_step1_paused_pending),
                                    style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.Medium),
                                    color = palette.textPrimary,
                                )
                            }
                        } else if (sourceIsRunning) {
                            Text(
                                text = stringResource(R.string.handoff_step1_warning, response.sourceAgent.displayName),
                                style = HerdallTextRoles.bodySmall,
                                color = palette.textSecondary,
                            )
                            if (canSteer && onRequestBrake != null) {
                                Button(
                                    onClick = {
                                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                        onRequestBrake()
                                    },
                                    enabled = !steeringBusy,
                                    shape = RoundedCornerShape(10.dp),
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
                                        text = stringResource(R.string.handoff_step1_pause_cta, response.sourceAgent.displayName),
                                        style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.Bold),
                                    )
                                }
                            }
                        }
                        Text(
                            text = stringResource(R.string.handoff_step1_readonly_note),
                            style = HerdallTextRoles.caption,
                            color = palette.textMuted,
                        )
                    }
                }

                // Step 2: Choose backup agent
                if (response.candidates.isNotEmpty()) {
                    Text(
                        text = stringResource(R.string.handoff_step2_title),
                        style = HerdallTextRoles.label,
                        color = palette.textMuted,
                    )
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        response.candidates.forEach { cand ->
                            val isSelected = response.recommendedTarget == cand.agent
                            Surface(
                                shape = RoundedCornerShape(10.dp),
                                color = if (isSelected) palette.antigravity.copy(alpha = 0.14f) else palette.surface,
                                border = BorderStroke(
                                    1.dp,
                                    if (isSelected) palette.antigravity.copy(alpha = 0.45f) else palette.hairline,
                                ),
                                onClick = {
                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    onSelectTarget(cand.agent)
                                },
                                modifier = Modifier.semantics { selected = isSelected },
                            ) {
                                Row(
                                    modifier = Modifier
                                        .heightIn(min = 48.dp)
                                        .padding(horizontal = 12.dp, vertical = 10.dp),
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Text(
                                        text = cand.displayName,
                                        style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                                        color = if (isSelected) palette.antigravity else palette.textPrimary,
                                    )
                                    val pct = cand.bindingRemainingPct
                                    Text(
                                        text = when {
                                            cand.exhausted -> stringResource(R.string.handoff_step2_exhausted)
                                            pct != null -> "$pct%"
                                            else -> stringResource(R.string.handoff_step2_ready)
                                        },
                                        style = HerdallTextRoles.counter.copy(fontWeight = FontWeight.Bold),
                                        color = when {
                                            cand.exhausted -> palette.error
                                            pct != null -> quotaTone(pct, palette)
                                            else -> palette.textMuted
                                        },
                                    )
                                }
                            }
                        }
                    }
                }

                // Step 3: Review secret-redacted handoff brief
                Text(
                    text = stringResource(R.string.handoff_step3_title),
                    style = HerdallTextRoles.label,
                    color = palette.textMuted,
                )
                SelectionContainer {
                    Text(
                        text = response.briefMarkdown,
                        style = HerdallTextRoles.code,
                        color = palette.textPrimary,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(palette.surface)
                            .border(1.dp, palette.hairline, RoundedCornerShape(12.dp))
                            .padding(14.dp),
                    )
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Button(
                        onClick = {
                            val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                            cm?.setPrimaryClip(ClipData.newPlainText("Herdall Handoff Brief", response.briefMarkdown))
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            copied = true
                        },
                        shape = RoundedCornerShape(11.dp),
                        colors = ButtonDefaults.buttonColors(
                            containerColor = if (copied) palette.running else palette.antigravity,
                            contentColor = if (copied) palette.onRunning else palette.onAccent,
                        ),
                        modifier = Modifier
                            .weight(1f)
                            .heightIn(min = 48.dp),
                    ) {
                        Icon(
                            imageVector = if (copied) Icons.Rounded.Check else Icons.Rounded.ContentCopy,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(Modifier.width(6.dp))
                        Text(
                            text = stringResource(
                                if (copied) R.string.handoff_copied_brief else R.string.handoff_copy_brief
                            ),
                            style = HerdallTextRoles.body.copy(fontWeight = FontWeight.SemiBold),
                        )
                    }

                    val shareTitle = stringResource(R.string.handoff_share_brief)
                    OutlinedButton(
                        onClick = {
                            val sendIntent = Intent(Intent.ACTION_SEND).apply {
                                type = "text/plain"
                                putExtra(Intent.EXTRA_TEXT, response.briefMarkdown)
                            }
                            context.startActivity(Intent.createChooser(sendIntent, shareTitle))
                        },
                        shape = RoundedCornerShape(11.dp),
                        border = BorderStroke(1.dp, palette.hairlineStrong),
                        modifier = Modifier.heightIn(min = 48.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Share,
                            contentDescription = shareTitle,
                            tint = palette.textPrimary,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }

                // Step 4: Start on your computer in read-only Plan Mode
                val planTarget = response.recommendedTarget ?: response.candidates.firstOrNull()?.agent
                val supportsPlanLaunch = planTarget == AgentKind.CLAUDE ||
                    planTarget == AgentKind.CODEX ||
                    planTarget == AgentKind.GEMINI
                if (remoteHandoffEnabled && onLaunchPlanMode != null && planTarget != null && supportsPlanLaunch) {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(
                            text = stringResource(R.string.handoff_step4_title),
                            style = HerdallTextRoles.label,
                            color = palette.textMuted,
                        )
                        OutlinedButton(
                            onClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                onLaunchPlanMode(planTarget)
                            },
                            enabled = !isBusy,
                            shape = RoundedCornerShape(11.dp),
                            border = BorderStroke(1.dp, palette.antigravity.copy(alpha = 0.5f)),
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(min = 48.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.PlayArrow,
                                contentDescription = null,
                                tint = palette.antigravity,
                                modifier = Modifier.size(18.dp),
                            )
                            Spacer(Modifier.width(6.dp))
                            Text(
                                text = stringResource(R.string.handoff_launch_plan_cta, planTarget.displayName),
                                style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                                color = palette.antigravity,
                            )
                        }
                        Text(
                            text = stringResource(R.string.handoff_launch_plan_hint),
                            style = HerdallTextRoles.caption,
                            color = palette.textMuted,
                        )
                    }
                }
            }
        }
    }
}

/**
 * Standalone ModalBottomSheet content wrapper for Guided Handoff (hosted at MainActivity root so it
 * opens reliably from both Inbox and SessionWorkspaceScreen).
 */
@Composable
fun GuidedHandoffSheetContent(
    response: HandoffResponse?,
    liveSession: SessionSnapshot?,
    isBusy: Boolean,
    errorMessage: String?,
    canSteer: Boolean,
    steeringBusy: Boolean,
    remoteHandoffEnabled: Boolean = false,
    onSelectTarget: (AgentKind) -> Unit,
    onRequestBrake: (() -> Unit)? = null,
    onLaunchPlanMode: ((AgentKind) -> Unit)? = null,
    onRetry: (() -> Unit)? = null,
    onClose: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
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
                text = stringResource(R.string.handoff_title),
                style = HerdallTextRoles.headline,
                color = palette.textPrimary,
            )
            TextButton(
                onClick = onClose,
                modifier = Modifier.heightIn(min = 48.dp),
            ) {
                Text(
                    text = stringResource(R.string.common_done),
                    style = HerdallTextRoles.body.copy(fontWeight = FontWeight.SemiBold),
                    color = palette.antigravity,
                )
            }
        }

        GuidedHandoffContent(
            response = response,
            liveSession = liveSession,
            isBusy = isBusy,
            errorMessage = errorMessage,
            canSteer = canSteer,
            steeringBusy = steeringBusy,
            remoteHandoffEnabled = remoteHandoffEnabled,
            onSelectTarget = onSelectTarget,
            onRequestBrake = onRequestBrake,
            onLaunchPlanMode = onLaunchPlanMode,
            onRetry = onRetry,
        )
    }
}
