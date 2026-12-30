package dev.herdall.android.ui.session

import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.annotation.StringRes
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SuggestionChip
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.R
import dev.herdall.android.ui.common.ActionHeight
import dev.herdall.android.ui.common.ActionShape
import dev.herdall.android.ui.common.MessageField
import dev.herdall.android.ui.common.PillField
import dev.herdall.android.ui.common.PrimaryButton
import dev.herdall.android.ui.common.QuietButton
import dev.herdall.android.ui.common.TonalButton
import dev.herdall.android.ui.common.VoiceDictationButton
import dev.herdall.android.ui.common.cloudPage
import dev.herdall.android.ui.common.isLargeText
import dev.herdall.android.ui.common.openExternalUrl
import dev.herdall.android.ui.common.rememberOnDeviceVoiceDictator
import dev.herdall.android.ui.handoff.HandoffActions
import dev.herdall.android.ui.inbox.Reach
import dev.herdall.android.ui.inbox.offlineLine
import dev.herdall.shared.model.AnswerState
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.GatePromptKind
import dev.herdall.shared.model.GateQuestionItem
import dev.herdall.shared.model.GateRiskLevel
import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.LimitAdvice
import dev.herdall.shared.model.MessageBox
import dev.herdall.shared.model.MessageBoxKind
import dev.herdall.shared.model.PendingGateInfo
import dev.herdall.shared.model.ProactiveHandoffSignal
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.SteeringMode
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** What the user set up for the open request and did not send yet. A new request starts empty. */
@Stable
internal class RequestDraft {
    /** "Allow edits in ... for 30 min". */
    var allowForSession by mutableStateOf(false)
    private val chosen = mutableStateMapOf<Int, Set<String>>()
    private val written = mutableStateMapOf<Int, String>()

    fun labels(index: Int): Set<String> = chosen[index].orEmpty()
    fun text(index: Int): String = written[index].orEmpty()

    fun toggle(index: Int, label: String, multi: Boolean) {
        val current = labels(index)
        chosen[index] = when {
            label in current -> current - label
            multi -> current + label
            else -> setOf(label)
        }
    }

    fun write(index: Int, text: String) {
        written[index] = text
    }

    /**
     * Question text to answer, or null while one is still open. Written text is one more answer where
     * several are allowed; otherwise it wins over the pick.
     */
    fun answers(questions: List<GateQuestionItem>): Map<String, String>? {
        val out = questions.mapIndexed { index, item ->
            val written = text(index).trim()
            val picks = item.options.map { it.label }.filter { it in labels(index) }
            val parts = if (item.multiSelect || written.isEmpty()) picks + written else listOf(written)
            item.question to parts.filter { it.isNotEmpty() }.joinToString(", ")
        }.toMap()
        return out.takeIf { it.isNotEmpty() && it.values.all(String::isNotEmpty) }
    }

    companion object {
        /** Turning the phone must not throw away half an answer. */
        val Saver: Saver<RequestDraft, Any> = listSaver(
            save = { draft ->
                listOf(
                    draft.allowForSession,
                    HashMap(draft.chosen.mapValues { ArrayList(it.value) }),
                    HashMap(draft.written),
                )
            },
            restore = { saved ->
                @Suppress("UNCHECKED_CAST")
                RequestDraft().apply {
                    allowForSession = saved[0] as Boolean
                    chosen.putAll((saved[1] as Map<Int, List<String>>).mapValues { it.value.toSet() })
                    written.putAll(saved[2] as Map<Int, String>)
                }
            },
        )
    }
}

/** One single-choice question is answered with one tap; everything else needs a send button. */
internal val PendingGateInfo.isOneTapQuestion: Boolean
    get() = questions.size == 1 && !questions.first().multiSelect

@Stable
internal class SessionActionsState(
    val vm: HerdallAndroidViewModel,
    val session: SessionSnapshot,
    val gate: PendingGateInfo?,
    val answer: AnswerState?,
    val box: MessageBox,
    val sent: SentAnswer?,
    val capabilities: HostCapabilities,
    val reach: Reach,
    val hostName: String?,
    val now: Long,
    val decide: (PendingGateInfo, GateDecision, String?, Map<String, String>?, Boolean) -> Unit,
    val handoffSignal: ProactiveHandoffSignal?,
    /** What to do first after a usage limit; null while no limit stopped the session. */
    val limitAdvice: LimitAdvice?,
    val draft: RequestDraft,
) {
    /** A live request with buttons under it. */
    val canAnswer: Boolean
        get() = gate != null && sent == null && answer?.canAnswerHere == true

    /** The buttons stay visible without a connection, but they would only fail. */
    val isOnline: Boolean
        get() = reach == Reach.ONLINE

    /** The limit resets soon and the agent usually continues: a handoff is only the second choice. */
    val waitsForLimit: Boolean
        get() = limitAdvice?.isWait == true

    val showsHandoffInline: Boolean
        get() = session.isQuotaLimitError && !waitsForLimit && session.cloud == null

    @get:StringRes
    val onComputerLabel: Int
        get() = R.string.request_answer_on_computer
}

/**
 * Actions stay at the bottom while there is room for content above them. With very large text or in
 * a low window they move to the end of the content instead of covering it.
 */
@Composable
internal fun shouldPinActions(): Boolean {
    val configuration = LocalConfiguration.current
    return configuration.screenHeightDp / configuration.fontScale >= 420f
}

internal fun Modifier.bottomBarInsets(): Modifier = imePadding().navigationBarsPadding()

/** The bottom of a session: buttons, a text box, or one line that says why there is neither. */
@Composable
internal fun SessionActions(state: SessionActionsState, modifier: Modifier = Modifier) {
    Box(
        modifier.background(MaterialTheme.colorScheme.background),
        contentAlignment = Alignment.TopCenter,
    ) {
        Column(
            Modifier
                .widthIn(max = 720.dp)
                .fillMaxWidth()
                .padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 12.dp),
        ) {
            val sent = state.sent
            val gate = state.gate
            if (!state.isOnline) ReachLine(state)
            when {
                sent != null -> StatusText(sent.notice ?: stringResource(R.string.request_sending))
                // SECURITY: a press, a hold or an open confirmation ends with the request it was for.
                gate != null && state.canAnswer -> key(gate.gateId) {
                    if (gate.kind == GatePromptKind.QUESTION) QuestionActions(state, gate) else ApprovalActions(state, gate)
                }
                state.showsHandoffInline -> HandoffActions(state.vm, state.session)
                state.box.isAvailable -> SessionMessageBox(state)
                // While it waits for an answer or a limit, the sentence is part of the content above.
                state.session.status != SessionStatus.WAITING_INPUT && !state.waitsForLimit -> state.box.reason?.let { reason ->
                    Text(
                        reason,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 8.dp),
                    )
                }
            }
            state.session.cloudPage?.let { OpenAtItsService(state.session.plainAgentName, it) }
        }
    }
}

/** A cloud session is answered at its own service: in the app of [agent], or in the browser without it. */
@Composable
private fun OpenAtItsService(agent: String, url: String) {
    val context = LocalContext.current
    val failed = stringResource(R.string.cloud_open_failed)
    PrimaryButton(
        stringResource(R.string.cloud_open, agent),
        onClick = { if (!openExternalUrl(context, url)) Toast.makeText(context, failed, Toast.LENGTH_LONG).show() },
        modifier = Modifier.fillMaxWidth(),
    )
}

/** The same words as above the list, so greyed out buttons have a reason. */
@Composable
private fun ReachLine(state: SessionActionsState) {
    val host = state.hostName?.ifBlank { null } ?: stringResource(R.string.your_computer)
    val paired by state.vm.pairedHost.collectAsStateWithLifecycle()
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .padding(start = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            when (state.reach) {
                Reach.OFFLINE -> offlineLine(host, isCloud = paired?.isCloud == true)
                Reach.REVOKED, Reach.UNPAIRED -> stringResource(R.string.session_phone_removed)
                else -> stringResource(R.string.inbox_connecting, host)
            },
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier
                .weight(1f)
                .semantics { liveRegion = LiveRegionMode.Polite },
        )
        if (state.reach == Reach.OFFLINE) {
            QuietButton(stringResource(R.string.action_retry), onClick = state.vm::retryNow)
        }
    }
}

@Composable
private fun StatusText(text: String) {
    Box(
        Modifier
            .fillMaxWidth()
            .heightIn(min = ActionHeight),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text,
            style = MaterialTheme.typography.titleMedium,
            textAlign = TextAlign.Center,
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Assertive },
        )
    }
}

/** "Answer here for 0:47" and, while the daemon allows it, "More time". */
@Composable
private fun AnswerWindow(state: SessionActionsState, gate: PendingGateInfo) {
    if (gate.expiresAtMs <= 0L) return
    val busy by state.vm.gateExtendBusyIds.collectAsStateWithLifecycle()
    val spoken = gate.countdownAccessibilityLabel(state.now)
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .padding(start = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            gate.answerWindowLabel(state.now),
            style = MaterialTheme.typography.bodyMedium.copy(fontFeatureSettings = "tnum"),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier
                .weight(1f)
                .semantics { contentDescription = spoken },
        )
        if (gate.isExtendable) {
            QuietButton(
                stringResource(R.string.request_more_time),
                onClick = { state.vm.extendGate(gate.gateId, gate.payloadDigest) },
                enabled = gate.gateId !in busy && state.isOnline,
            )
        }
    }
}

/** Two buttons next to each other, or below each other with the main one first for large text. */
@Composable
internal fun ActionPair(first: @Composable (Modifier) -> Unit, main: @Composable (Modifier) -> Unit) {
    if (isLargeText()) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            main(Modifier.fillMaxWidth())
            first(Modifier.fillMaxWidth())
        }
    } else {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            first(Modifier.weight(1f))
            main(Modifier.weight(1f))
        }
    }
}

@Composable
private fun ApprovalActions(state: SessionActionsState, gate: PendingGateInfo) {
    var denying by rememberSaveable(gate.gateId) { mutableStateOf(false) }
    val isPlan = gate.kind == GatePromptKind.PLAN_APPROVAL
    if (denying) {
        DenyReason(
            state = state,
            gate = gate,
            isPlan = isPlan,
            onBack = { denying = false },
        )
        return
    }
    AnswerWindow(state, gate)
    ActionPair(
        first = {
            TonalButton(
                stringResource(if (isPlan) R.string.request_change_plan else R.string.request_deny),
                onClick = { denying = true },
                modifier = it,
                enabled = state.isOnline,
            )
        },
        main = {
            if (gate.riskLevel == GateRiskLevel.HIGH) {
                HoldToAllowButton(gate, it, state.isOnline) { state.decide(gate, GateDecision.ALLOW, null, null, false) }
            } else {
                PrimaryButton(
                    stringResource(if (isPlan) R.string.request_approve_plan else R.string.request_allow),
                    onClick = { state.decide(gate, GateDecision.ALLOW, null, null, state.draft.allowForSession) },
                    modifier = it,
                    enabled = state.isOnline,
                )
            }
        },
    )
    QuietButton(
        stringResource(state.onComputerLabel),
        onClick = { state.decide(gate, GateDecision.DEFER_LOCAL, null, null, false) },
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 4.dp),
        enabled = state.isOnline,
    )
}

private const val HOLD_MS = 850

/**
 * High risk needs a press of 0.85 s. A tap, a keyboard and TalkBack open a dialog instead, so the
 * action never depends on being able to hold. The caller keys this by request: the scope of the hold
 * and the dialog go away with the request they are about.
 */
@Composable
private fun HoldToAllowButton(gate: PendingGateInfo, modifier: Modifier, enabled: Boolean, onAllow: () -> Unit) {
    var confirming by remember { mutableStateOf(false) }
    val progress = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val allow by rememberUpdatedState(onAllow)
    val primary = MaterialTheme.colorScheme.primary
    // The filled part is darker, so the label keeps its contrast on both.
    val filled = lerp(primary, Color.Black, 0.28f)
    val hint = stringResource(R.string.request_hold_hint)
    Box(
        modifier
            .heightIn(min = ActionHeight)
            .clip(ActionShape)
            // Without a connection it looks like the disabled Material buttons next to it.
            .background(if (enabled) primary else MaterialTheme.colorScheme.onSurface.copy(alpha = 0.12f))
            .drawBehind { drawRect(filled, size = Size(size.width * progress.value, size.height)) }
            .pointerInput(enabled) {
                if (!enabled) return@pointerInput
                awaitEachGesture {
                    awaitFirstDown()
                    val startedAt = System.currentTimeMillis()
                    var done = false
                    val job: Job = scope.launch {
                        progress.animateTo(1f, tween(HOLD_MS, easing = LinearEasing))
                        // Animations can be switched off; the time to hold cannot.
                        delay((HOLD_MS - (System.currentTimeMillis() - startedAt)).coerceAtLeast(0L))
                        done = true
                        allow()
                    }
                    val up = waitForUpOrCancellation()
                    if (!done) {
                        job.cancel()
                        scope.launch { progress.animateTo(0f, tween(160)) }
                        if (up != null) confirming = true
                    }
                }
            }
            .onKeyEvent { event ->
                val isPress = event.key == Key.Enter || event.key == Key.Spacebar || event.key == Key.DirectionCenter
                if (isPress && enabled && event.type == KeyEventType.KeyUp) confirming = true
                isPress
            }
            .focusable()
            .semantics(mergeDescendants = true) {
                role = Role.Button
                if (!enabled) disabled()
                onClick(label = hint) {
                    confirming = enabled
                    enabled
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        Text(
            stringResource(R.string.request_hold_to_allow),
            style = MaterialTheme.typography.labelLarge,
            color = if (enabled) {
                MaterialTheme.colorScheme.onPrimary
            } else {
                MaterialTheme.colorScheme.onSurface.copy(alpha = 0.38f)
            },
            textAlign = TextAlign.Center,
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 12.dp),
        )
    }
    if (confirming) {
        AlertDialog(
            onDismissRequest = { confirming = false },
            title = { Text(stringResource(R.string.request_confirm_title)) },
            text = {
                Text(
                    listOf(gate.commandPreview.trim(), gate.riskReasons.joinToString(" ") { it.asSentence() })
                        .filter { it.isNotEmpty() }
                        .joinToString("\n\n"),
                )
            },
            confirmButton = {
                QuietButton(
                    stringResource(R.string.request_allow),
                    onClick = {
                        confirming = false
                        allow()
                    },
                )
            },
            dismissButton = {
                QuietButton(stringResource(R.string.action_cancel), onClick = { confirming = false })
            },
        )
    }
}

internal fun String.asSentence(): String =
    trim().let { if (it.isEmpty() || it.last() in ".!?\u2026") it else "$it." }

private fun suggestionsFor(kind: GatePromptKind): List<Int> = when (kind) {
    GatePromptKind.COMMAND ->
        listOf(R.string.suggest_read_only, R.string.suggest_tests, R.string.suggest_no_push, R.string.suggest_explain)
    GatePromptKind.FILE_EDIT ->
        listOf(R.string.suggest_small, R.string.suggest_explain, R.string.suggest_unrelated, R.string.suggest_add_tests)
    GatePromptKind.PLAN_APPROVAL ->
        listOf(R.string.suggest_simplify, R.string.suggest_split, R.string.suggest_keep_api, R.string.suggest_summarize)
    GatePromptKind.QUESTION, GatePromptKind.GENERIC ->
        listOf(R.string.suggest_safest, R.string.suggest_explain, R.string.suggest_read_only)
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun DenyReason(
    state: SessionActionsState,
    gate: PendingGateInfo,
    isPlan: Boolean,
    onBack: () -> Unit,
) {
    var reason by rememberSaveable(gate.gateId) { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    val voice = rememberOnDeviceVoiceDictator(gate.gateId) { reason = it }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    BackHandler(onBack = onBack)
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            if (isPlan) {
                stringResource(R.string.request_deny_plan_title)
            } else {
                stringResource(R.string.request_deny_title, state.session.plainAgentName)
            },
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier
                .padding(horizontal = 4.dp)
                .semantics { heading() },
        )
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            suggestionsFor(gate.kind).forEach { res ->
                val text = stringResource(res)
                SuggestionChip(
                    onClick = { reason = text },
                    label = { Text(text, style = MaterialTheme.typography.bodyMedium) },
                    modifier = Modifier.heightIn(min = 40.dp),
                )
            }
        }
        voice.errorMessage?.let {
            Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        PillField(
            value = reason,
            onValueChange = { reason = it },
            placeholder = stringResource(R.string.request_optional),
            focusRequester = focus,
            trailing = { VoiceDictationButton(voice, reason) },
            modifier = Modifier.fillMaxWidth(),
        )
        ActionPair(
            first = { TonalButton(stringResource(R.string.action_back), onBack, it) },
            main = {
                PrimaryButton(
                    stringResource(if (isPlan) R.string.request_change_plan else R.string.request_deny),
                    onClick = {
                        voice.stop()
                        state.decide(gate, GateDecision.DENY, reason.trim().ifEmpty { null }, null, false)
                    },
                    modifier = it,
                    enabled = state.isOnline,
                    destructive = !isPlan,
                )
            },
        )
    }
}

@Composable
private fun QuestionActions(state: SessionActionsState, gate: PendingGateInfo) {
    AnswerWindow(state, gate)
    val picked = if (gate.isOneTapQuestion) null else state.draft.answers(gate.questions)
    if (state.box.kind == MessageBoxKind.ANSWER) {
        // Where several answers are allowed the text is one of them, so one button sends them all.
        val send = { answer: String ->
            state.decide(gate, GateDecision.ALLOW, null, mapOf(gate.questions.first().question to answer), false)
        }
        MessageField(
            value = state.draft.text(0),
            onValueChange = { state.draft.write(0, it) },
            placeholder = state.box.placeholder,
            owner = gate.gateId,
            enabled = state.isOnline,
            onSend = send.takeIf { gate.isOneTapQuestion },
        )
        if (gate.isOneTapQuestion) return
        Spacer(Modifier.height(8.dp))
    }
    PrimaryButton(
        stringResource(if (gate.questions.size > 1) R.string.request_send_answers else R.string.request_send_answer),
        onClick = { picked?.let { state.decide(gate, GateDecision.ALLOW, null, it, false) } },
        enabled = picked != null && state.isOnline,
        modifier = Modifier.fillMaxWidth(),
    )
}

/** Note, or reply: the same box. What was typed waits in the view model until it arrived. */
@Composable
internal fun SessionMessageBox(
    state: SessionActionsState,
    box: MessageBox = state.box,
    onSent: () -> Unit = {},
) {
    val vm = state.vm
    val key = state.session.sessionKey
    val busy by vm.steeringBusy.collectAsStateWithLifecycle()
    val draft = vm.messageDraft(key)
    var confirmation by remember(key) { mutableStateOf<String?>(null) }
    LaunchedEffect(confirmation) {
        if (confirmation != null) {
            delay(6_000L)
            confirmation = null
        }
    }
    val hint = if (draft?.isNowReply(box.kind) == true) {
        stringResource(R.string.session_note_is_reply, state.session.plainAgentName)
    } else {
        confirmation
    }
    Column {
        hint?.let {
            Text(
                it,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier
                    .padding(start = 8.dp, end = 8.dp, bottom = 8.dp)
                    .semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
        MessageField(
            value = draft?.text.orEmpty(),
            onValueChange = { vm.editMessage(key, it, box.kind) },
            placeholder = if (box.isAvailable) {
                box.placeholder
            } else {
                stringResource(R.string.session_note_placeholder, state.session.plainAgentName)
            },
            owner = key,
            busy = busy,
            enabled = state.isOnline,
            onSend = { message ->
                confirmation = null
                // A reply makes the session work again and turns this into a note box; it still was a reply.
                val done = box.noteConfirmation.takeIf { box.kind != MessageBoxKind.REPLY }
                vm.sendMessage(key, box, message) {
                    confirmation = done
                    onSent()
                }
            },
        )
    }
}

/** Pausing is rare enough to ask, and the agent can use to know why. */
@Composable
internal fun PauseDialog(sessionKey: String, onPause: (String?) -> Unit, onDismiss: () -> Unit) {
    var reason by rememberSaveable(sessionKey) { mutableStateOf("") }
    val voice = rememberOnDeviceVoiceDictator(sessionKey) { reason = it.take(MAX_PAUSE_REASON) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.pause_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                voice.errorMessage?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
                PillField(
                    value = reason,
                    onValueChange = { reason = it.take(MAX_PAUSE_REASON) },
                    placeholder = stringResource(R.string.pause_reason),
                    trailing = { VoiceDictationButton(voice, reason) },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            QuietButton(
                stringResource(R.string.pause_confirm),
                onClick = {
                    voice.stop()
                    onDismiss()
                    onPause(reason.trim().ifEmpty { null })
                },
            )
        },
        dismissButton = { QuietButton(stringResource(R.string.action_cancel), onClick = onDismiss) },
    )
}

private const val MAX_PAUSE_REASON = 500

/**
 * A note for an agent that waits right now: the bottom belongs to the request, so it opens here.
 * It is also where a note can be told to wait for the end of the turn.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
internal fun NoteSheet(state: SessionActionsState, onDismiss: () -> Unit) {
    var atTurnEnd by rememberSaveable(state.session.sessionKey) { mutableStateOf(false) }
    val mode = if (atTurnEnd && state.session.canChooseNoteTime) SteeringMode.TURN_END else state.box.noteMode
    // The box on the page speaks of the next step; here the time is a choice of its own.
    val box = state.box.copy(
        placeholder = stringResource(R.string.session_note_placeholder, state.session.plainAgentName),
        noteMode = mode,
        noteConfirmation = mode?.let { state.session.noteConfirmation(it) },
    )
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        modifier = Modifier.statusBarsPadding(),
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .padding(start = 16.dp, end = 16.dp, bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                stringResource(R.string.menu_write_note),
                style = MaterialTheme.typography.titleLarge,
                modifier = Modifier
                    .padding(horizontal = 4.dp)
                    .semantics { heading() },
            )
            if (state.session.canChooseNoteTime) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.selectableGroup(),
                ) {
                    NoteTimeChip(R.string.note_next_step, isSelected = !atTurnEnd) { atTurnEnd = false }
                    NoteTimeChip(R.string.note_turn_end, isSelected = atTurnEnd) { atTurnEnd = true }
                }
            }
            box.noteConfirmation?.let {
                Text(
                    it,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 4.dp),
                )
            }
            SessionMessageBox(state, box, onSent = onDismiss)
        }
    }
}

@Composable
private fun NoteTimeChip(@StringRes label: Int, isSelected: Boolean, onClick: () -> Unit) {
    FilterChip(
        selected = isSelected,
        onClick = onClick,
        label = { Text(stringResource(label)) },
        leadingIcon = if (isSelected) {
            { Icon(Icons.Outlined.Check, contentDescription = null, Modifier.size(FilterChipDefaults.IconSize)) }
        } else {
            null
        },
        modifier = Modifier.semantics { role = Role.RadioButton },
    )
}
