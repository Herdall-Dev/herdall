package dev.herdall.android.ui.session

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.WarningAmber
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.herdall.android.R
import dev.herdall.android.ui.common.canPause
import dev.herdall.android.ui.common.canPreview
import dev.herdall.android.ui.common.ClockText
import dev.herdall.android.ui.common.CodeBox
import dev.herdall.android.ui.common.DiffBlock
import dev.herdall.android.ui.common.Group
import dev.herdall.android.ui.common.GroupSegment
import dev.herdall.android.ui.common.MarkdownText
import dev.herdall.android.ui.common.PillField
import dev.herdall.android.ui.common.QuietButton
import dev.herdall.android.ui.common.RowContent
import dev.herdall.android.ui.common.ScreenMargin
import dev.herdall.android.ui.common.SwitchSegment
import dev.herdall.android.ui.common.choice
import dev.herdall.android.ui.common.choiceGroup
import dev.herdall.android.ui.handoff.HandoffChoices
import dev.herdall.android.ui.handoff.LoadHandoff
import dev.herdall.android.ui.theme.herdallColors
import dev.herdall.shared.model.AdvisoryKind
import dev.herdall.shared.model.AnswerCapability
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.GatePromptKind
import dev.herdall.shared.model.GateQuestionItem
import dev.herdall.shared.model.GateRiskLevel
import dev.herdall.shared.model.PendingGateInfo
import dev.herdall.shared.model.ProactiveHandoffSignal
import dev.herdall.shared.model.SessionAdvisory
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.requestNoLongerOpenText

private val TextMargin = 20.dp

/** Exactly the content the state of the session needs; what is rarely needed comes last. */
@Composable
internal fun SessionBody(
    state: SessionActionsState,
    focusIsGone: Boolean,
    onOpenFile: (String) -> Unit,
    onOpenSession: (String) -> Unit,
) {
    val session = state.session
    Spacer(Modifier.height(16.dp))
    if (focusIsGone) Notice(requestNoLongerOpenText())
    when (session.status) {
        SessionStatus.WAITING_INPUT -> WaitingContent(state, onOpenFile)
        SessionStatus.ERROR -> FailedContent(state)
        SessionStatus.RUNNING -> WorkingContent(session)
        else -> FinishedContent(session)
    }
    SessionNotices(state, onOpenSession)
    FilesSection(session, state.capabilities.canPreview, onOpenFile)
    if (session.status == SessionStatus.WAITING_INPUT || session.status == SessionStatus.ERROR) {
        StepsSection(session)
        SubagentsSection(session, state.now)
    }
    AllowRulesSection(state.vm, session, state.now)
    AboutSection(session, state.capabilities.canPreview, onOpenFile)
}

@Composable
internal fun BodyText(text: String, modifier: Modifier = Modifier, color: Color = Color.Unspecified) {
    Text(
        text,
        style = MaterialTheme.typography.bodyLarge,
        color = color,
        modifier = modifier.padding(horizontal = TextMargin),
    )
}

@Composable
private fun BodyText(text: AnnotatedString, modifier: Modifier = Modifier) {
    Text(text, style = MaterialTheme.typography.bodyLarge, modifier = modifier.padding(horizontal = TextMargin))
}

// region Waiting

@Composable
private fun WaitingContent(state: SessionActionsState, onOpenFile: (String) -> Unit) {
    val gate = state.gate
    if (gate != null) RequestContent(state, gate, onOpenFile) else PassiveRequestContent(state.session)
    val answer = state.answer ?: return
    // While it can be answered here, the buttons say so.
    if (answer.canAnswerHere) return
    Spacer(Modifier.height(16.dp))
    BodyText(
        listOfNotNull(answer.sentence, answer.detail).joinToString("\n"),
        Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        color = if (answer.capability == AnswerCapability.TIMED_OUT) {
            Color.Unspecified
        } else {
            MaterialTheme.colorScheme.onSurfaceVariant
        },
    )
}

@Composable
private fun RequestContent(state: SessionActionsState, gate: PendingGateInfo, onOpenFile: (String) -> Unit) {
    if (state.session.waiting?.escalatedFromSubagentId != null) {
        BodyText(stringResource(R.string.request_from_subagent), color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(8.dp))
    }
    when (gate.kind) {
        GatePromptKind.QUESTION -> {
            // SECURITY: a finger on an option of the last question must not pick one of this question.
            key(gate.gateId) { Questions(state, gate) }
            return
        }
        GatePromptKind.PLAN_APPROVAL -> {
            BodyText(state.session.inboxLine)
            Spacer(Modifier.height(16.dp))
            gate.planPreview?.takeIf { it.isNotBlank() }?.let {
                MarkdownText(it, Modifier.padding(horizontal = TextMargin))
            }
        }
        GatePromptKind.FILE_EDIT -> {
            BodyText(withCodePath(state.session.inboxLine, gate.targetPath))
            Spacer(Modifier.height(16.dp))
            val diff = gate.diffPreview?.takeIf { it.isNotBlank() }
            if (diff != null) {
                DiffBlock(diff, Modifier.padding(horizontal = ScreenMargin))
            } else if (gate.commandPreview.isNotBlank()) {
                CodeBox(gate.commandPreview.trim(), Modifier.padding(horizontal = ScreenMargin), wrap = true)
            }
        }
        GatePromptKind.COMMAND, GatePromptKind.GENERIC -> {
            BodyText(
                if (gate.kind == GatePromptKind.COMMAND) {
                    stringResource(R.string.request_wants_to_run)
                } else {
                    state.session.inboxLine
                },
            )
            Spacer(Modifier.height(16.dp))
            if (gate.commandPreview.isNotBlank()) {
                CodeBox(gate.commandPreview.trim(), Modifier.padding(horizontal = ScreenMargin), wrap = true)
            }
            gate.diffPreview?.takeIf { it.isNotBlank() }?.let {
                Spacer(Modifier.height(8.dp))
                DiffBlock(it, Modifier.padding(horizontal = ScreenMargin))
            }
        }
    }
    RiskText(gate)
    val path = gate.targetPath
    if (path != null && state.capabilities.canPreview) {
        QuietButton(
            stringResource(R.string.request_show_file),
            onClick = { onOpenFile(path) },
            modifier = Modifier.padding(start = 8.dp, top = 4.dp),
        )
    }
    val rule = gate.sessionRuleSuggestion?.trim()?.takeIf { it.isNotEmpty() }
    if (rule != null && state.canAnswer && gate.riskLevel != GateRiskLevel.HIGH) {
        Spacer(Modifier.height(16.dp))
        Group {
            SwitchSegment(
                index = 0,
                count = 1,
                title = allowForNowLabel(rule),
                checked = state.draft.allowForSession,
                onCheckedChange = { state.draft.allowForSession = it },
            )
        }
    }
}

@Composable
private fun RiskText(gate: PendingGateInfo) {
    val reasons = gate.riskReasons.joinToString(" ") { it.asSentence() }
    if (gate.riskLevel != GateRiskLevel.HIGH && reasons.isBlank()) return
    Spacer(Modifier.height(16.dp))
    if (gate.riskLevel != GateRiskLevel.HIGH) {
        BodyText(reasons, color = MaterialTheme.colorScheme.onSurfaceVariant)
        return
    }
    val fail = herdallColors.fail
    val word = stringResource(R.string.request_high_risk)
    BodyText(
        buildAnnotatedString {
            withStyle(SpanStyle(color = fail, fontWeight = FontWeight.Medium)) { append(word) }
            if (reasons.isNotBlank()) append(" $reasons")
        },
    )
}

/** Sets the path inside the sentence in the code font. */
@Composable
private fun withCodePath(line: String, path: String?): AnnotatedString {
    val name = path?.trim()?.substringAfterLast('/')?.takeIf { it.isNotEmpty() }
    val nameAt = name?.let { line.indexOf(it) } ?: -1
    if (name == null || nameAt < 0) return AnnotatedString(line)
    val start = line.lastIndexOf(' ', nameAt) + 1
    val end = nameAt + name.length
    return buildAnnotatedString {
        append(line.substring(0, start))
        withStyle(SpanStyle(fontFamily = FontFamily.Monospace, fontSize = 15.sp)) { append(line.substring(start, end)) }
        append(line.substring(end))
    }
}

/** A request that cannot be answered from here: what it is about, without a single button. */
@Composable
private fun PassiveRequestContent(session: SessionSnapshot) {
    val waiting = session.waiting
    if (waiting != null && waiting.questions.isNotEmpty()) {
        waiting.questions.forEachIndexed { index, item ->
            if (index > 0) Spacer(Modifier.height(16.dp))
            QuestionText(item)
            if (item.options.isNotEmpty()) {
                Group {
                    item.options.forEachIndexed { at, option ->
                        GroupSegment(at, item.options.size) { RowContent(option.label, detail = option.detail) }
                    }
                }
            }
        }
        return
    }
    val code = waiting?.passiveApprovalCodePreview.takeIf { waiting?.hasPassiveApprovalDetail == true }
    if (code == null) {
        BodyText(session.inboxLine)
        return
    }
    // The line already names a file; a command gets its own box so all of it can be read.
    val isCommand = session.inboxLine.isNotEmpty() && code.contains(' ')
    BodyText(if (isCommand) stringResource(R.string.request_wants_to_run) else session.inboxLine)
    if (isCommand) {
        Spacer(Modifier.height(16.dp))
        CodeBox(code, Modifier.padding(horizontal = ScreenMargin), wrap = true)
    }
    waiting?.passiveApprovalCaption?.let {
        Spacer(Modifier.height(12.dp))
        BodyText(it, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun QuestionText(item: GateQuestionItem) {
    Text(
        item.question,
        style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Normal),
        modifier = Modifier
            .padding(start = TextMargin, end = TextMargin, bottom = 16.dp)
            .semantics { heading() },
    )
}

@Composable
private fun Questions(state: SessionActionsState, gate: PendingGateInfo) {
    gate.questions.forEachIndexed { index, item ->
        if (index > 0) Spacer(Modifier.height(24.dp))
        // With several questions the topic tells them apart; a single one speaks for itself.
        item.header?.trim()?.takeIf { it.isNotEmpty() && gate.questions.size > 1 }?.let {
            Text(
                it,
                style = MaterialTheme.typography.titleSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(start = TextMargin, end = TextMargin, bottom = 4.dp),
            )
        }
        QuestionText(item)
        if (item.multiSelect) {
            BodyText(
                stringResource(R.string.request_choose_some),
                Modifier.padding(bottom = 8.dp),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Group(Modifier.choiceGroup()) {
            item.options.forEachIndexed { at, option ->
                val picked = option.label in state.draft.labels(index)
                when {
                    gate.isOneTapQuestion -> GroupSegment(
                        at,
                        item.options.size,
                        enabled = state.canAnswer && state.isOnline,
                        onClick = {
                            state.decide(gate, GateDecision.ALLOW, null, mapOf(item.question to option.label), false)
                        },
                    ) { RowContent(option.label, detail = option.detail) }
                    else -> GroupSegment(at, item.options.size) {
                        RowContent(
                            option.label,
                            detail = option.detail,
                            modifier = Modifier.choice(
                                picked,
                                if (item.multiSelect) Role.Checkbox else Role.RadioButton,
                            ) { if (state.canAnswer) state.draft.toggle(index, option.label, item.multiSelect) },
                            leading = {
                                if (item.multiSelect) {
                                    Checkbox(checked = picked, onCheckedChange = null)
                                } else {
                                    RadioButton(selected = picked, onClick = null)
                                }
                            },
                        )
                    }
                }
            }
        }
        // One question has the box at the bottom; several need one each.
        if (gate.questions.size > 1 && state.canAnswer) {
            PillField(
                value = state.draft.text(index),
                onValueChange = { state.draft.write(index, it) },
                placeholder = stringResource(
                    if (item.options.isEmpty()) R.string.request_your_answer else R.string.request_another_answer,
                ),
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = ScreenMargin, end = ScreenMargin, top = 8.dp),
            )
        }
    }
}

// endregion

// region Failed, working, finished

@Composable
private fun FailedContent(state: SessionActionsState) {
    val session = state.session
    if (session.isQuotaLimitError) {
        val files = session.repoFilesTouchedCount
        BodyText(
            listOfNotNull(
                stringResource(R.string.session_hit_limit, session.plainAgentName),
                if (files > 0) pluralStringResource(R.plurals.session_files_changed, files, files) else null,
            ).joinToString(" "),
        )
        val context = LocalContext.current
        state.limitAdvice?.let { ClockText.limitSentence(context, it, state.now) }?.let {
            Spacer(Modifier.height(12.dp))
            BodyText(it)
        }
        // The work is on the cloud machine, so nobody here can take it over.
        if (session.cloud != null) return
        Spacer(Modifier.height(4.dp))
        if (state.waitsForLimit) {
            QuietButton(
                stringResource(R.string.menu_handoff),
                onClick = { state.vm.openHandoff(session.sessionKey) },
                modifier = Modifier.padding(horizontal = 8.dp),
                enabled = state.isOnline,
            )
        } else {
            LoadHandoff(state.vm, session.sessionKey)
            HandoffChoices(state.vm, session.sessionKey)
        }
        return
    }
    val error = session.lastError?.trim()?.takeIf { it.isNotEmpty() }
    BodyText(error ?: session.inboxLine)
    session.lastOutcomeDetail?.trim()?.takeIf { it.isNotEmpty() && it != error }?.let {
        Spacer(Modifier.height(16.dp))
        MarkdownText(it, Modifier.padding(horizontal = TextMargin))
    }
}

@Composable
private fun WorkingContent(session: SessionSnapshot) {
    val hasSteps = session.planSteps.isNotEmpty() || session.run?.nodes?.isNotEmpty() == true
    if (!hasSteps && session.activeSubagents.isEmpty()) BodyText(session.inboxLine)
    session.run?.pulse?.trim()?.takeIf { it.isNotEmpty() && it != session.inboxLine }?.let { BodyText(it) }
    StepsSection(session, withHeader = false)
    SubagentsSection(session, now = System.currentTimeMillis())
}

@Composable
private fun FinishedContent(session: SessionSnapshot) {
    val message = session.lastOutcomeDetail?.trim()?.takeIf { it.isNotEmpty() }
        ?: session.lastOutcomePreview?.trim()?.takeIf { it.isNotEmpty() }
    if (message != null) MarkdownText(message, Modifier.padding(horizontal = TextMargin)) else BodyText(session.inboxLine)
    StepsSection(session.takeIf { it.isCustomRun || it.hasFailedSteps } ?: return)
}

// endregion

// region Notices

@Composable
private fun Notice(text: String, isWarning: Boolean = false, action: @Composable (() -> Unit)? = null) {
    Column(Modifier.padding(bottom = 12.dp)) {
        Row(Modifier.padding(horizontal = TextMargin)) {
            Icon(
                if (isWarning) Icons.Outlined.WarningAmber else Icons.Outlined.Info,
                contentDescription = null,
                tint = if (isWarning) herdallColors.askText else MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier
                    .padding(top = 2.dp)
                    .size(20.dp),
            )
            Spacer(Modifier.width(12.dp))
            Text(text, style = MaterialTheme.typography.bodyLarge)
        }
        if (action != null) Row(Modifier.padding(start = 40.dp)) { action() }
    }
}

@Composable
private fun SessionNotices(state: SessionActionsState, onOpenSession: (String) -> Unit) {
    val session = state.session
    val vm = state.vm
    val posture = session.approvalPostureNotice
    val resume = session.quotaAutoResumeLine(state.now)
    val notes = session.pendingSteeringCount
    // An open request comes first, and with a reached limit another agent is already on offer.
    val handoff = state.handoffSignal?.takeIf {
        it != ProactiveHandoffSignal.QUOTA_EXHAUSTED && session.status != SessionStatus.WAITING_INPUT
    }
    val advisories = session.advisories
    val hasAny = posture != null || resume != null || notes > 0 || session.brakePending ||
        handoff != null || advisories.isNotEmpty()
    if (!hasAny) return
    Spacer(Modifier.height(20.dp))
    if (session.brakePending) Notice(stringResource(R.string.session_pauses))
    if (notes > 0) {
        Notice(pluralStringResource(R.plurals.session_notes_waiting, notes, notes)) {
            QuietButton(stringResource(R.string.session_clear_notes), onClick = { vm.cancelSteering(session.sessionKey) })
        }
    }
    resume?.let { Notice(it) }
    posture?.let { Notice(it) }
    advisories.forEach { advisory ->
        Notice(advisoryText(advisory), isWarning = true) {
            val other = advisory.relatedSessions.firstOrNull { it != session.sessionKey }
            if (other != null) {
                QuietButton(stringResource(R.string.session_open_other), onClick = { onOpenSession(other) })
            }
            val canPause = state.capabilities.canPause && session.status == SessionStatus.RUNNING && !session.brakePending
            if (canPause) {
                QuietButton(stringResource(R.string.menu_pause), onClick = { vm.requestSafeBrake(session.sessionKey) })
            }
        }
    }
    // The advisory above already says what is wrong; only a limit or a full context needs a line.
    val handoffText = when (handoff) {
        ProactiveHandoffSignal.LOW_RUNWAY -> stringResource(R.string.session_low_limit, session.plainAgentName)
        ProactiveHandoffSignal.CONTEXT_ROT -> stringResource(R.string.session_context_full)
        ProactiveHandoffSignal.FIX_LOOP, ProactiveHandoffSignal.TOOL_STALL -> stringResource(R.string.session_try_another)
        else -> null
    }
    if (handoffText != null) {
        val label = if (handoff == ProactiveHandoffSignal.LOW_RUNWAY) R.string.menu_handoff else R.string.handoff_title
        Notice(handoffText) {
            QuietButton(stringResource(label), onClick = { vm.openHandoff(session.sessionKey) })
        }
    }
}

@Composable
private fun advisoryText(advisory: SessionAdvisory): String {
    val title = stringResource(
        when (advisory.kind) {
            AdvisoryKind.FILE_COLLISION -> R.string.advisory_file_collision
            AdvisoryKind.REPO_CONCURRENT_EDIT -> R.string.advisory_same_repo
            AdvisoryKind.FIX_LOOP -> R.string.advisory_fix_loop
            AdvisoryKind.TOOL_STALL -> R.string.advisory_tool_stall
            AdvisoryKind.CONTEXT_ROT -> R.string.advisory_context
        },
    )
    val detail = advisory.detail?.trim()?.takeIf { it.isNotEmpty() } ?: advisory.targetPath
    return if (detail == null) title else "$title\n$detail"
}

// endregion
