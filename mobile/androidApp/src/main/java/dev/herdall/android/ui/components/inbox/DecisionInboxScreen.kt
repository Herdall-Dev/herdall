package dev.herdall.android.ui.components.inbox

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.LaptopMac
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.PushPin
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.herdall.android.R
import dev.herdall.android.ui.components.CatchUpDigestBanner
import dev.herdall.android.ui.components.HostPowerStatusStrip
import dev.herdall.android.ui.components.InstrumentIdleFlightLog
import dev.herdall.android.ui.components.InstrumentStatusIcon
import dev.herdall.android.ui.components.RepositorySectionHeader
import dev.herdall.android.ui.components.SessionAgentInlineGlyph
import dev.herdall.android.ui.components.agentColor
import dev.herdall.android.ui.components.statusColor
import dev.herdall.android.ui.theme.HerdallTextRoles
import dev.herdall.android.ui.theme.LocalHerdallPalette
import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.CatchUpDigest
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.GateRiskLevel
import dev.herdall.shared.model.InboxItem
import dev.herdall.shared.model.InboxTier
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PendingGateInfo
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.WaitReason
import dev.herdall.shared.model.deferActionLabel
import dev.herdall.shared.model.waitingReasonLabel

/**
 * Phase 2 list-first Decision Inbox home tab (F02, F04, C1, C6).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DecisionInboxContent(
    mission: MissionControlUiState,
    seenOutcomes: Map<String, Long>,
    nowMs: Long,
    hostTitle: String,
    pairedHosts: List<PairedHostConfig> = emptyList(),
    activeHostId: String? = null,
    onSwitchHost: (String) -> Unit = {},
    canApproveRemote: Boolean,
    showApprovalCardsPref: Boolean,
    showHandoffPromptsPref: Boolean,
    gateBusyIds: Set<String>,
    catchUpDigest: CatchUpDigest?,
    onDismissCatchUpDigest: () -> Unit,
    onSelectSession: (String) -> Unit,
    onMarkOutcomeSeen: (SessionSnapshot) -> Unit,
    onInlineDecide: (PendingGateInfo, GateDecision) -> Unit,
    onRequestHandoff: (String, AgentKind?) -> Unit,
    onDismissAllErrors: () -> Unit,
    onSwitchToSessions: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    var showRecentExpanded by remember { mutableStateOf(false) }
    var showClearErrorsConfirm by remember { mutableStateOf(false) }

    val inboxItems = remember(mission, seenOutcomes, nowMs) {
        mission.inboxItems(seenOutcomes = seenOutcomes, nowMs = nowMs)
    }
    val waitingItems = remember(inboxItems) { inboxItems.filter { it.tier == InboxTier.WAITING_DECISION } }
    val errorItems = remember(inboxItems) { inboxItems.filter { it.tier == InboxTier.ERROR_OR_HANDOFF } }
    val outcomeItems = remember(inboxItems) { inboxItems.filter { it.tier == InboxTier.UNSEEN_OUTCOME } }
    val running = remember(mission) { mission.runningSessions }
    val recent = remember(mission, seenOutcomes) { mission.recentCompletedSessions(seenOutcomes) }
    val activeRunCount = running.size + waitingItems.size

    if (showClearErrorsConfirm) {
        AlertDialog(
            onDismissRequest = { showClearErrorsConfirm = false },
            containerColor = palette.surfaceElevated,
            title = { Text(stringResource(R.string.action_clear_all_errors), color = palette.textPrimary) },
            confirmButton = {
                TextButton(
                    onClick = {
                        showClearErrorsConfirm = false
                        onDismissAllErrors()
                    },
                ) {
                    Text(stringResource(R.string.action_clear_all_errors), color = palette.error)
                }
            },
            dismissButton = {
                TextButton(onClick = { showClearErrorsConfirm = false }) {
                    Text(stringResource(R.string.common_cancel), color = palette.textSecondary)
                }
            },
        )
    }

    LazyColumn(
        modifier = modifier
            .fillMaxSize()
            .background(palette.canvas),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (pairedHosts.size > 1) {
            item(key = "host_switcher") {
                InboxHostSwitcherStrip(
                    hosts = pairedHosts,
                    activeHostId = activeHostId,
                    onSelectHost = onSwitchHost,
                )
            }
        }

        if (catchUpDigest != null) {
            item(key = "catchup_digest") {
                CatchUpDigestBanner(digest = catchUpDigest, onDismiss = onDismissCatchUpDigest)
            }
        }

        val hostPower = mission.host.power
        if (hostPower != null && (hostPower.awakeGuardActive || (!hostPower.onAc && activeRunCount > 0))) {
            item(key = "host_power") {
                HostPowerStatusStrip(
                    hostName = hostTitle,
                    power = hostPower,
                    hasActiveRuns = activeRunCount > 0,
                )
            }
        }

        if (inboxItems.isEmpty() && (running.isNotEmpty() || recent.isNotEmpty())) {
            item(key = "inbox_clear") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(16.dp))
                        .background(palette.surface)
                        .border(1.dp, palette.running.copy(alpha = 0.34f), RoundedCornerShape(16.dp))
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.CheckCircle,
                            contentDescription = null,
                            tint = palette.running,
                            modifier = Modifier.size(18.dp),
                        )
                        Text(
                            text = stringResource(R.string.inbox_clear_title),
                            style = HerdallTextRoles.subheadline.copy(fontWeight = FontWeight.Bold),
                            color = palette.textPrimary,
                        )
                    }
                    Text(
                        text = stringResource(R.string.inbox_clear_subtitle),
                        style = HerdallTextRoles.bodySmall,
                        color = palette.textSecondary,
                    )
                    if (running.isNotEmpty()) {
                        OutlinedButton(
                            onClick = onSwitchToSessions,
                            shape = RoundedCornerShape(9.dp),
                            border = BorderStroke(1.dp, palette.antigravity.copy(alpha = 0.4f)),
                            modifier = Modifier.heightIn(min = 48.dp),
                        ) {
                            Text(
                                text = stringResource(R.string.inbox_clear_cta),
                                style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                                color = palette.antigravity,
                            )
                        }
                    }
                }
            }
        }

        if (waitingItems.isNotEmpty()) {
            item(key = "hdr_waiting") {
                TierSectionHeader(title = stringResource(R.string.inbox_tier_waiting), count = waitingItems.size)
            }
            items(waitingItems, key = { "w:${it.session.sessionKey}" }) { item ->
                val gate = item.session.waiting?.gate
                val isBusy = gate?.gateId?.let { it in gateBusyIds } == true
                val canDefer = gate != null && gate.remoteAllowed && !isBusy && canApproveRemote
                val deferLabel = deferActionLabel()
                if (canDefer && gate != null) {
                    val dismissState = rememberSwipeToDismissBoxState(
                        confirmValueChange = { value ->
                            if (value == SwipeToDismissBoxValue.EndToStart) {
                                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                onInlineDecide(gate, GateDecision.DEFER_LOCAL)
                            }
                            false
                        },
                    )
                    SwipeToDismissBox(
                        state = dismissState,
                        enableDismissFromStartToEnd = false,
                        enableDismissFromEndToStart = true,
                        backgroundContent = {
                            Row(
                                modifier = Modifier
                                    .fillMaxSize()
                                    .clip(RoundedCornerShape(16.dp))
                                    .background(palette.waiting.copy(alpha = 0.16f))
                                    .border(1.dp, palette.waiting.copy(alpha = 0.40f), RoundedCornerShape(16.dp))
                                    .padding(horizontal = 16.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.End,
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.LaptopMac,
                                    contentDescription = null,
                                    tint = palette.waiting,
                                    modifier = Modifier.size(16.dp),
                                )
                                Spacer(Modifier.width(6.dp))
                                Text(
                                    text = deferLabel,
                                    style = HerdallTextRoles.label.copy(fontWeight = FontWeight.Bold),
                                    color = palette.waiting,
                                )
                            }
                        },
                    ) {
                        InboxWaitingCard(
                            item = item,
                            nowMs = nowMs,
                            allowInlineLowRisk = item.inlineLowRiskEligible && showApprovalCardsPref && canApproveRemote,
                            isBusy = isBusy,
                            deferAccessibilityAction = CustomAccessibilityAction(label = deferLabel) {
                                onInlineDecide(gate, GateDecision.DEFER_LOCAL)
                                true
                            },
                            onOpen = { onSelectSession(item.session.sessionKey) },
                            onInlineDecide = onInlineDecide,
                        )
                    }
                } else {
                    InboxWaitingCard(
                        item = item,
                        nowMs = nowMs,
                        allowInlineLowRisk = item.inlineLowRiskEligible && showApprovalCardsPref && canApproveRemote,
                        isBusy = isBusy,
                        deferAccessibilityAction = null,
                        onOpen = { onSelectSession(item.session.sessionKey) },
                        onInlineDecide = onInlineDecide,
                    )
                }
            }
        }

        if (errorItems.isNotEmpty()) {
            item(key = "hdr_errors") {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    TierSectionHeader(title = stringResource(R.string.inbox_tier_errors), count = errorItems.size)
                    if (mission.dismissibleErrorSessions.isNotEmpty()) {
                        TextButton(onClick = { showClearErrorsConfirm = true }) {
                            Text(
                                text = stringResource(R.string.action_clear_all_errors),
                                style = HerdallTextRoles.label.copy(fontWeight = FontWeight.SemiBold),
                                color = palette.error,
                            )
                        }
                    }
                }
            }
            items(errorItems, key = { "e:${it.session.sessionKey}" }) { item ->
                InboxErrorCard(
                    session = item.session,
                    showHandoff = showHandoffPromptsPref && !item.session.isCustomRun,
                    onOpen = { onSelectSession(item.session.sessionKey) },
                    onHandoff = { onRequestHandoff(item.session.sessionKey, null) },
                )
            }
        }

        if (outcomeItems.isNotEmpty()) {
            item(key = "hdr_outcomes") {
                TierSectionHeader(title = stringResource(R.string.inbox_tier_outcomes), count = outcomeItems.size)
            }
            items(outcomeItems, key = { "o:${it.session.sessionKey}" }) { item ->
                InboxOutcomeRow(
                    session = item.session,
                    onOpen = {
                        onMarkOutcomeSeen(item.session)
                        onSelectSession(item.session.sessionKey)
                    },
                )
            }
        }

        if (running.isNotEmpty()) {
            item(key = "hdr_running") {
                TierSectionHeader(title = stringResource(R.string.inbox_tier_running), count = running.size)
            }
            items(running, key = { "r:${it.sessionKey}" }) { session ->
                InboxCompactSessionRow(
                    session = session,
                    onOpen = { onSelectSession(session.sessionKey) },
                )
            }
        }

        if (recent.isNotEmpty()) {
            val expanded = showRecentExpanded || (inboxItems.isEmpty() && running.isEmpty())
            item(key = "hdr_recent") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .clickable {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            showRecentExpanded = !showRecentExpanded
                        },
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    TierSectionHeader(title = stringResource(R.string.inbox_tier_recent), count = recent.size)
                    Icon(
                        imageVector = if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                        contentDescription = null,
                        tint = palette.textMuted,
                    )
                }
            }
            if (expanded) {
                items(recent, key = { "d:${it.sessionKey}" }) { session ->
                    InboxCompactSessionRow(
                        session = session,
                        onOpen = { onSelectSession(session.sessionKey) },
                    )
                }
            }
        }
    }
}

@Composable
private fun TierSectionHeader(title: String, count: Int) {
    val palette = LocalHerdallPalette.current
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        modifier = Modifier.padding(top = 4.dp),
    ) {
        Text(
            text = title.uppercase(),
            style = HerdallTextRoles.label.copy(fontWeight = FontWeight.Bold, letterSpacing = 0.6.sp),
            color = palette.textMuted,
        )
        Text(
            text = count.toString(),
            style = HerdallTextRoles.counter.copy(fontWeight = FontWeight.Bold),
            color = palette.textPrimary,
            modifier = Modifier
                .clip(CircleShape)
                .background(palette.surfaceElevated)
                .padding(horizontal = 7.dp, vertical = 2.dp),
        )
    }
}

@Composable
private fun InboxHostSwitcherStrip(
    hosts: List<PairedHostConfig>,
    activeHostId: String?,
    onSelectHost: (String) -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        hosts.forEach { host ->
            val isActive = host.hostId == activeHostId
            val switchA11y = stringResource(R.string.inbox_switch_host_a11y, host.hostName)
            Row(
                modifier = Modifier
                    .heightIn(min = 48.dp)
                    .clip(CircleShape)
                    .background(
                        if (isActive) palette.antigravity.copy(alpha = palette.pillTintAlpha)
                        else palette.surface,
                    )
                    .border(
                        width = 1.dp,
                        color = if (isActive) palette.antigravity.copy(alpha = 0.45f) else palette.hairlineStrong,
                        shape = CircleShape,
                    )
                    .clickable(role = Role.Tab) {
                        if (!isActive) {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            onSelectHost(host.hostId)
                        }
                    }
                    .semantics {
                        selected = isActive
                        contentDescription = if (isActive) host.hostName else switchA11y
                    }
                    .padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(7.dp)
                        .clip(CircleShape)
                        .background(if (isActive) palette.running else palette.textMuted.copy(alpha = 0.45f)),
                )
                Text(
                    text = host.hostName,
                    style = HerdallTextRoles.bodySmall.copy(
                        fontWeight = if (isActive) FontWeight.Bold else FontWeight.Medium,
                    ),
                    color = if (isActive) palette.antigravity else palette.textSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun InboxWaitingCard(
    item: InboxItem,
    nowMs: Long,
    allowInlineLowRisk: Boolean,
    isBusy: Boolean,
    deferAccessibilityAction: CustomAccessibilityAction?,
    onOpen: () -> Unit,
    onInlineDecide: (PendingGateInfo, GateDecision) -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    val session = item.session
    val gate = session.waiting?.gate
    val riskColor = when (gate?.riskLevel) {
        GateRiskLevel.LOW -> palette.running
        GateRiskLevel.HIGH -> palette.error
        else -> palette.waiting
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .then(
                if (deferAccessibilityAction != null) {
                    Modifier.semantics { customActions = listOf(deferAccessibilityAction) }
                } else {
                    Modifier
                },
            )
            .clip(RoundedCornerShape(16.dp))
            .background(palette.surface)
            .border(1.dp, palette.waiting.copy(alpha = 0.38f), RoundedCornerShape(16.dp))
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(onClick = onOpen),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                SessionAgentInlineGlyph(
                    session = session,
                    tint = agentColor(session.agent, palette),
                    size = 15.dp,
                )
                Text(
                    text = session.displayTitle,
                    style = HerdallTextRoles.subheadline.copy(fontWeight = FontWeight.Bold),
                    color = palette.textPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                if (gate != null) {
                    Text(
                        text = gate.riskLevel.badgeLabel,
                        style = HerdallTextRoles.counter,
                        fontWeight = FontWeight.Bold,
                        fontFamily = FontFamily.Monospace,
                        color = riskColor,
                        modifier = Modifier
                            .clip(RoundedCornerShape(6.dp))
                            .background(riskColor.copy(alpha = palette.pillTintAlpha))
                            .padding(horizontal = 7.dp, vertical = 2.dp),
                    )
                }
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(
                    text = "${session.repoGroupTitle} · ${waitingReasonLabel(session.waiting?.reason ?: WaitReason.UNKNOWN)}",
                    style = HerdallTextRoles.label,
                    color = palette.textSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                if (gate != null && gate.expiresAtMs > 0L) {
                    Text(
                        text = gate.countdownLabel(nowMs),
                        style = HerdallTextRoles.counter.copy(fontWeight = FontWeight.Bold),
                        color = palette.waiting,
                    )
                }
            }

            val preview = gate?.commandPreview?.trim()?.takeIf { it.isNotEmpty() }
                ?: session.waiting?.messagePreview?.trim()?.takeIf { it.isNotEmpty() }
                ?: session.stageCaptionLine
            if (preview.isNotEmpty()) {
                Text(
                    text = preview,
                    style = HerdallTextRoles.code,
                    color = palette.textPrimary,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(8.dp))
                        .background(palette.inset)
                        .padding(horizontal = 10.dp, vertical = 7.dp),
                )
            }
        }

        // Strictly in-app LOW-risk inline Allow/Deny (Lock Screen Red Line untouched)
        if (allowInlineLowRisk && gate != null) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Button(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        onInlineDecide(gate, GateDecision.ALLOW)
                    },
                    enabled = !isBusy,
                    shape = RoundedCornerShape(10.dp),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = palette.running,
                        contentColor = palette.onRunning,
                    ),
                    modifier = Modifier
                        .weight(1f)
                        .heightIn(min = 48.dp),
                ) {
                    Text(
                        text = stringResource(R.string.action_allow),
                        style = HerdallTextRoles.body.copy(fontWeight = FontWeight.Bold),
                    )
                }
                OutlinedButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        onInlineDecide(gate, GateDecision.DENY)
                    },
                    enabled = !isBusy,
                    shape = RoundedCornerShape(10.dp),
                    border = BorderStroke(1.dp, palette.error.copy(alpha = 0.38f)),
                    modifier = Modifier
                        .weight(1f)
                        .heightIn(min = 48.dp),
                ) {
                    Text(
                        text = stringResource(R.string.action_deny),
                        style = HerdallTextRoles.body.copy(fontWeight = FontWeight.SemiBold),
                        color = palette.error,
                    )
                }
            }
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Lock,
                    contentDescription = null,
                    tint = palette.textMuted,
                    modifier = Modifier.size(12.dp),
                )
                Text(
                    text = stringResource(R.string.inbox_low_risk_in_app_note),
                    style = HerdallTextRoles.label,
                    color = palette.textMuted,
                )
            }
        }
    }
}

@Composable
private fun InboxErrorCard(
    session: SessionSnapshot,
    showHandoff: Boolean,
    onOpen: () -> Unit,
    onHandoff: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(palette.surface)
            .border(1.dp, palette.error.copy(alpha = 0.36f), RoundedCornerShape(16.dp))
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(onClick = onOpen),
            verticalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                SessionAgentInlineGlyph(session = session, tint = agentColor(session.agent, palette), size = 15.dp)
                Text(
                    text = session.displayTitle,
                    style = HerdallTextRoles.subheadline.copy(fontWeight = FontWeight.Bold),
                    color = palette.textPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Text(
                    text = stringResource(R.string.notif_verb_error).uppercase(),
                    style = HerdallTextRoles.counter,
                    fontWeight = FontWeight.Bold,
                    fontFamily = FontFamily.Monospace,
                    color = palette.error,
                    modifier = Modifier
                        .clip(RoundedCornerShape(6.dp))
                        .background(palette.error.copy(alpha = palette.pillTintAlpha))
                        .padding(horizontal = 7.dp, vertical = 2.dp),
                )
            }
            Text(
                text = session.lastError?.takeIf { it.isNotBlank() } ?: session.stageCaptionLine,
                style = HerdallTextRoles.bodySmall,
                color = palette.textSecondary,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (showHandoff) {
                Button(
                    onClick = onHandoff,
                    shape = RoundedCornerShape(10.dp),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = palette.antigravity,
                        contentColor = palette.onAccent,
                    ),
                    modifier = Modifier
                        .weight(1f)
                        .heightIn(min = 48.dp),
                ) {
                    Text(
                        text = stringResource(R.string.action_handoff),
                        style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.Bold),
                    )
                }
            }
            OutlinedButton(
                onClick = onOpen,
                shape = RoundedCornerShape(10.dp),
                border = BorderStroke(1.dp, palette.hairlineStrong),
                modifier = Modifier.heightIn(min = 48.dp),
            ) {
                Text(
                    text = stringResource(R.string.action_log),
                    style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                    color = palette.textPrimary,
                )
            }
        }
    }
}

@Composable
private fun InboxOutcomeRow(
    session: SessionSnapshot,
    onOpen: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(palette.surface)
            .border(1.dp, palette.antigravity.copy(alpha = 0.34f), RoundedCornerShape(16.dp))
            .clickable(onClick = onOpen)
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            SessionAgentInlineGlyph(session = session, tint = agentColor(session.agent, palette), size = 15.dp)
            Text(
                text = session.displayTitle,
                style = HerdallTextRoles.subheadline.copy(fontWeight = FontWeight.Bold),
                color = palette.textPrimary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            Text(
                text = "NEW",
                style = HerdallTextRoles.label,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
                color = palette.antigravity,
                modifier = Modifier
                    .clip(RoundedCornerShape(5.dp))
                    .background(palette.antigravity.copy(alpha = palette.pillTintAlpha))
                    .padding(horizontal = 6.dp, vertical = 2.dp),
            )
        }
        session.lastOutcomePreview?.takeIf { it.isNotBlank() }?.let { preview ->
            Text(
                text = preview,
                style = HerdallTextRoles.bodySmall,
                color = palette.textSecondary,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        session.outcomeClosingQuestion?.takeIf { it.isNotBlank() }?.let { question ->
            Text(
                text = question,
                style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                color = palette.textPrimary,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(8.dp))
                    .background(palette.antigravity.copy(alpha = 0.09f))
                    .padding(horizontal = 10.dp, vertical = 6.dp),
            )
        }
    }
}

@Composable
private fun InboxCompactSessionRow(
    session: SessionSnapshot,
    onOpen: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val tone = if (session.isCompletedState) palette.running else statusColor(session.status, palette)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(palette.surface)
            .border(1.dp, palette.hairline, RoundedCornerShape(14.dp))
            .clickable(onClick = onOpen)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        SessionAgentInlineGlyph(session = session, tint = agentColor(session.agent, palette), size = 15.dp)
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                Text(
                    text = session.displayTitle,
                    style = HerdallTextRoles.subheadline,
                    color = palette.textPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                if (session.pinned) {
                    Icon(
                        imageVector = Icons.Rounded.PushPin,
                        contentDescription = null,
                        tint = palette.antigravity,
                        modifier = Modifier.size(13.dp),
                    )
                }
            }
            Text(
                text = session.stageCaptionLine,
                style = HerdallTextRoles.bodySmall,
                color = palette.textSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        val ctxPct = session.usage?.contextUsedPct
        if (ctxPct != null && ctxPct >= 75) {
            Text(
                text = "CTX $ctxPct%",
                style = HerdallTextRoles.label,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
                color = palette.waiting,
                modifier = Modifier
                    .clip(RoundedCornerShape(5.dp))
                    .background(palette.waiting.copy(alpha = palette.pillTintAlpha))
                    .padding(horizontal = 6.dp, vertical = 2.dp),
            )
        } else {
            InstrumentStatusIcon(
                status = session.status,
                isCompleted = session.isCompletedState,
                color = tone,
                size = 13.dp,
            )
        }
    }
}

private enum class SessionListFilter {
    ALL,
    WAITING,
    RUNNING,
    COMPLETED,
}

@Composable
fun SessionsTabContent(
    mission: MissionControlUiState,
    onSelectSession: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    var filter by remember { mutableStateOf(SessionListFilter.ALL) }

    val groups = remember(mission, filter) {
        mission.groupedByProject.mapNotNull { group ->
            val matching = group.sessions.filter { s ->
                when (filter) {
                    SessionListFilter.ALL -> true
                    SessionListFilter.WAITING -> s.status == SessionStatus.WAITING_INPUT || s.status == SessionStatus.ERROR
                    SessionListFilter.RUNNING -> s.status == SessionStatus.RUNNING
                    SessionListFilter.COMPLETED -> s.isCompletedState || s.status == SessionStatus.IDLE || s.status == SessionStatus.ENDED
                }
            }
            if (matching.isEmpty()) null else group.copy(sessions = matching)
        }
    }

    LazyColumn(
        modifier = modifier
            .fillMaxSize()
            .background(palette.canvas),
        contentPadding = PaddingValues(vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item(key = "filter_chips") {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                SessionListFilter.entries.forEach { item ->
                    val selected = filter == item
                    val labelRes = when (item) {
                        SessionListFilter.ALL -> R.string.sessions_filter_all
                        SessionListFilter.WAITING -> R.string.sessions_filter_waiting
                        SessionListFilter.RUNNING -> R.string.sessions_filter_running
                        SessionListFilter.COMPLETED -> R.string.sessions_filter_completed
                    }
                    OutlinedButton(
                        onClick = { filter = item },
                        shape = CircleShape,
                        border = BorderStroke(
                            1.dp,
                            if (selected) palette.antigravity.copy(alpha = 0.5f) else palette.hairlineStrong,
                        ),
                        colors = ButtonDefaults.outlinedButtonColors(
                            containerColor = if (selected) palette.antigravity.copy(alpha = palette.pillTintAlpha) else palette.surface,
                            contentColor = if (selected) palette.antigravity else palette.textSecondary,
                        ),
                        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                        modifier = Modifier.heightIn(min = 48.dp),
                    ) {
                        Text(
                            text = stringResource(labelRes),
                            style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                        )
                    }
                }
            }
        }

        if (groups.isEmpty()) {
            item(key = "empty_filter") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp)
                        .clip(RoundedCornerShape(14.dp))
                        .background(palette.surface)
                        .padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = stringResource(R.string.sessions_empty_filter_title),
                        style = HerdallTextRoles.subheadline,
                        color = palette.textPrimary,
                    )
                    if (filter != SessionListFilter.ALL) {
                        TextButton(onClick = { filter = SessionListFilter.ALL }) {
                            Text(
                                text = stringResource(R.string.sessions_empty_filter_cta),
                                color = palette.antigravity,
                            )
                        }
                    }
                }
            }
        } else {
            groups.forEach { group ->
                item(key = "repo:${group.groupKey}") {
                    RepositorySectionHeader(
                        group = group,
                        modifier = Modifier.padding(horizontal = 16.dp),
                    )
                }
                items(group.sessions, key = { "s:${it.sessionKey}" }) { session ->
                    InboxCompactSessionRow(
                        session = session,
                        onOpen = { onSelectSession(session.sessionKey) },
                    )
                    Spacer(Modifier.width(0.dp))
                }
            }
        }
    }
}

@Composable
fun ActivityTabContent(
    mission: MissionControlUiState,
    nowMs: Long,
    modifier: Modifier = Modifier,
) {
    val activeCount = mission.runningSessions.size + mission.pendingDecisionSessions.size
    InstrumentIdleFlightLog(
        flightLog = mission.flightLog,
        quotas = mission.quotas,
        nowMs = nowMs,
        activeRunCount = activeCount,
        modifier = modifier.fillMaxSize(),
    )
}
