package dev.herdall.android.ui.handoff

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.R
import dev.herdall.android.ui.common.ClockText
import dev.herdall.android.ui.common.canPause
import dev.herdall.android.ui.common.Group
import dev.herdall.android.ui.common.GroupFooter
import dev.herdall.android.ui.common.GroupSegment
import dev.herdall.android.ui.common.MarkdownText
import dev.herdall.android.ui.common.PrimaryButton
import dev.herdall.android.ui.common.QuietButton
import dev.herdall.android.ui.common.RowContent
import dev.herdall.android.ui.common.SectionHeader
import dev.herdall.android.ui.common.TonalButton
import dev.herdall.android.ui.common.choice
import dev.herdall.android.ui.common.choiceGroup
import dev.herdall.android.ui.common.copyToClipboard
import dev.herdall.android.ui.common.rememberNow
import dev.herdall.android.ui.common.shareText
import dev.herdall.android.ui.theme.herdallColors
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.HandoffChoice
import dev.herdall.shared.model.HandoffResponse
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import kotlinx.coroutines.delay

/** The handoff of one session as the screens need it. */
private class HandoffView(
    val response: HandoffResponse?,
    val choices: List<HandoffChoice>,
    val target: HandoffChoice?,
    /** [target] inside "Copy brief for ...". */
    val targetName: String,
    /** The brief for [target] is here. A brief names the agent it is for. */
    val isReady: Boolean,
    val isBusy: Boolean,
    /** The error is about the plan of another agent, not about the brief. */
    val isPlan: Boolean,
    val error: String?,
)

@Composable
private fun rememberHandoff(vm: HerdallAndroidViewModel, sessionKey: String): HandoffView {
    val response by vm.handoffState.collectAsStateWithLifecycle()
    val busy by vm.handoffBusy.collectAsStateWithLifecycle()
    val error by vm.handoffError.collectAsStateWithLifecycle()
    val attempt by vm.handoffAttempt.collectAsStateWithLifecycle()
    val picked by vm.handoffTarget.collectAsStateWithLifecycle()
    val mission by vm.missionState.collectAsStateWithLifecycle()
    return remember(response, busy, error, attempt, picked, mission.quotas, sessionKey) {
        val mine = response?.takeIf { it.sessionKey == sessionKey }
        val choices = mine?.let { mission.handoffChoices(it, System.currentTimeMillis()) }.orEmpty()
        val wanted = picked ?: mine?.recommendedTarget
        val target = choices.firstOrNull { it.agent == wanted } ?: choices.firstOrNull { !it.isExhausted }
        HandoffView(
            response = mine,
            choices = choices,
            target = target,
            targetName = target?.let { mine?.nameInSentence(it.agent) }.orEmpty(),
            // The brief names who continues, so it must be the one for the picked agent.
            isReady = mine != null && !busy && target != null && mine.isBriefFor(target.agent),
            isBusy = busy,
            isPlan = attempt?.isPlan == true,
            // What went wrong with another session says nothing about this one.
            error = error?.takeIf { attempt?.sessionKey == sessionKey },
        )
    }
}

private val PLAN_TARGETS = setOf(AgentKind.CLAUDE, AgentKind.CODEX, AgentKind.GEMINI)

/** "Continue with": who can take over, with what is left on the account. */
@Composable
internal fun HandoffChoices(vm: HerdallAndroidViewModel, sessionKey: String) {
    val view = rememberHandoff(vm, sessionKey)
    if (view.choices.isEmpty()) {
        if (view.error != null) {
            Column(Modifier.padding(horizontal = 20.dp, vertical = 8.dp)) {
                Text(
                    view.error,
                    style = MaterialTheme.typography.bodyLarge,
                    modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                )
                TonalButton(
                    stringResource(R.string.action_retry),
                    onClick = { vm.requestHandoff(sessionKey) },
                    modifier = Modifier.padding(top = 12.dp),
                )
            }
        } else {
            Row(
                Modifier.padding(horizontal = 20.dp, vertical = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
                Text(
                    stringResource(R.string.handoff_preparing),
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        return
    }
    SectionHeader(stringResource(R.string.handoff_continue_with))
    Group(Modifier.choiceGroup()) {
        view.choices.forEachIndexed { index, choice ->
            val selected = choice.agent == view.target?.agent
            GroupSegment(index, view.choices.size) {
                RowContent(
                    title = choice.name,
                    modifier = Modifier.choice(selected) { vm.requestHandoff(sessionKey, choice.agent) },
                    leading = { RadioButton(selected = selected, onClick = null) },
                    trailing = {
                        Text(
                            choice.limitLine,
                            style = MaterialTheme.typography.bodyMedium,
                            color = if (choice.isLow) {
                                herdallColors.askText
                            } else {
                                MaterialTheme.colorScheme.onSurfaceVariant
                            },
                        )
                    },
                )
            }
        }
    }
    GroupFooter(stringResource(R.string.handoff_brief_footer))
}

/** Copy the brief, or let the chosen agent write a plan. Both leave the files alone. */
@Composable
internal fun HandoffActions(vm: HerdallAndroidViewModel, session: SessionSnapshot, onDone: () -> Unit = {}) {
    val view = rememberHandoff(vm, session.sessionKey)
    val capabilities by vm.hostCapabilities.collectAsStateWithLifecycle()
    // Without choices the error is already there instead of them.
    if (view.error != null && view.choices.isNotEmpty()) {
        HandoffError(view.error, onRetry = { vm.requestHandoff(session.sessionKey, view.target?.agent) }.takeIf { !view.isPlan })
    }
    val target = view.target ?: return
    val context = LocalContext.current
    var copied by remember(target.agent) { mutableStateOf(false) }
    LaunchedEffect(copied) {
        if (copied) {
            delay(3_000L)
            copied = false
        }
    }
    val label = stringResource(R.string.handoff_brief_label)
    Column {
        PrimaryButton(
            stringResource(if (copied) R.string.handoff_brief_copied else R.string.handoff_copy_brief, view.targetName),
            onClick = {
                view.response?.briefMarkdown?.let {
                    copyToClipboard(context, label, it)
                    copied = true
                }
            },
            enabled = view.isReady,
            modifier = Modifier
                .fillMaxWidth()
                .semantics { liveRegion = LiveRegionMode.Polite },
        )
        if (capabilities.remoteHandoffEnabled && target.agent in PLAN_TARGETS) {
            QuietButton(
                if (view.isBusy && view.isPlan) {
                    stringResource(R.string.request_sending)
                } else {
                    stringResource(R.string.handoff_ask_plan, view.targetName)
                },
                onClick = { vm.launchRemotePlanHandoff(session.sessionKey, target.agent, onLaunched = onDone) },
                enabled = !view.isBusy && !target.isExhausted,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 4.dp),
            )
        }
    }
}

/** Above the buttons, because it says why they did not do what they say. */
@Composable
private fun HandoffError(text: String, onRetry: (() -> Unit)?) {
    Row(
        Modifier
            .fillMaxWidth()
            .padding(start = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text,
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier
                .weight(1f)
                .semantics { liveRegion = LiveRegionMode.Polite },
        )
        if (onRetry != null) QuietButton(stringResource(R.string.action_retry), onRetry)
    }
}

/** Loads the brief for a session that shows its handoff in place. */
@Composable
internal fun LoadHandoff(vm: HerdallAndroidViewModel, sessionKey: String) {
    val response by vm.handoffState.collectAsStateWithLifecycle()
    val error by vm.handoffError.collectAsStateWithLifecycle()
    val attempt by vm.handoffAttempt.collectAsStateWithLifecycle()
    val busy by vm.handoffBusy.collectAsStateWithLifecycle()
    val failedHere = error != null && attempt?.sessionKey == sessionKey
    LaunchedEffect(sessionKey, response?.sessionKey, failedHere, busy) {
        if (!busy && !failedHere && response?.sessionKey != sessionKey) vm.requestHandoff(sessionKey)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun HandoffSheet(vm: HerdallAndroidViewModel, session: SessionSnapshot) {
    val capabilities by vm.hostCapabilities.collectAsStateWithLifecycle()
    val view = rememberHandoff(vm, session.sessionKey)
    val mission by vm.missionState.collectAsStateWithLifecycle()
    val now = rememberNow(20_000L)
    val context = LocalContext.current
    var showBrief by remember { mutableStateOf(false) }
    ModalBottomSheet(
        onDismissRequest = vm::closeHandoff,
        modifier = Modifier.statusBarsPadding(),
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
    ) {
        Column(Modifier.verticalScroll(rememberScrollState())) {
            Text(
                stringResource(R.string.handoff_title),
                style = MaterialTheme.typography.headlineSmall,
                modifier = Modifier
                    .padding(horizontal = 20.dp)
                    .semantics { heading() },
            )
            Text(
                session.repoBranchLine,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 20.dp),
            )
            if (session.status == SessionStatus.RUNNING) {
                Spacer(Modifier.height(16.dp))
                Text(
                    stringResource(
                        if (session.brakePending) R.string.session_pauses else R.string.handoff_still_working,
                        session.plainAgentName,
                    ),
                    style = MaterialTheme.typography.bodyLarge,
                    modifier = Modifier.padding(horizontal = 20.dp),
                )
                if (capabilities.canPause && !session.brakePending) {
                    TonalButton(
                        stringResource(R.string.menu_pause),
                        onClick = { vm.requestSafeBrake(session.sessionKey) },
                        modifier = Modifier.padding(start = 16.dp, top = 12.dp),
                    )
                }
            }
            val warning = session.limitAdvice(mission.quotas, now)
                ?.let { ClockText.limitHandoffWarning(context, it, now) }
            if (warning != null) {
                Spacer(Modifier.height(16.dp))
                Text(
                    warning,
                    style = MaterialTheme.typography.bodyLarge,
                    modifier = Modifier.padding(horizontal = 20.dp),
                )
            }
            HandoffChoices(vm, session.sessionKey)
            Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                HandoffActions(vm, session, onDone = vm::closeHandoff)
            }
            val brief = view.response?.briefMarkdown?.takeIf { it.isNotBlank() }
            if (brief != null) {
                val title = stringResource(R.string.handoff_share_brief)
                Row(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .padding(horizontal = 8.dp),
                    horizontalArrangement = Arrangement.Center,
                ) {
                    QuietButton(
                        stringResource(if (showBrief) R.string.handoff_hide_brief else R.string.handoff_show_brief),
                        onClick = { showBrief = !showBrief },
                        enabled = view.isReady,
                    )
                    QuietButton(title, onClick = { shareText(context, title, brief) }, enabled = view.isReady)
                }
                if (showBrief && view.isReady) MarkdownText(brief, Modifier.padding(horizontal = 20.dp, vertical = 8.dp))
            }
            Spacer(Modifier.height(16.dp))
        }
    }
}
