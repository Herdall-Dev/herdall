package dev.herdall.android.ui.session

import android.widget.Toast
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.OpenInNew
import androidx.compose.material.icons.outlined.ExpandLess
import androidx.compose.material.icons.outlined.ExpandMore
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.R
import dev.herdall.android.ui.common.Group
import dev.herdall.android.ui.common.GroupFooter
import dev.herdall.android.ui.common.GroupSegment
import dev.herdall.android.ui.common.QuietButton
import dev.herdall.android.ui.common.RowContent
import dev.herdall.android.ui.common.ScreenMargin
import dev.herdall.android.ui.common.SectionHeader
import dev.herdall.android.ui.common.StepMark
import dev.herdall.android.ui.common.StepState
import dev.herdall.android.ui.common.copyToClipboard
import dev.herdall.android.ui.common.isLargeText
import dev.herdall.android.ui.common.openExternalUrl
import dev.herdall.android.ui.theme.CodeTextStyle
import dev.herdall.android.ui.theme.herdallColors
import dev.herdall.shared.model.ActiveSubagent
import dev.herdall.shared.model.FileLineDelta
import dev.herdall.shared.model.InboxFormat
import dev.herdall.shared.model.PullRequestReviewState
import dev.herdall.shared.model.PulseOutcome
import dev.herdall.shared.model.RunNode
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SubagentStatus
import dev.herdall.shared.model.TouchedFileClass
import dev.herdall.shared.model.classifyTouchedPath

private const val STEPS_SHOWN = 12
private const val FILES_SHOWN = 6

// region Steps

private fun stepState(raw: String): StepState = when (raw.trim().lowercase()) {
    "done", "completed", "complete", "success", "ok" -> StepState.DONE
    "active", "running", "in_progress", "current" -> StepState.ACTIVE
    "error", "failed" -> StepState.FAILED
    else -> StepState.PENDING
}

private val SessionSnapshot.steps: List<RunNode>
    get() = planSteps.ifEmpty { run?.nodes.orEmpty() }

/** The plan: a check for what is done, bold for now, quiet for later. */
@Composable
internal fun StepsSection(session: SessionSnapshot, withHeader: Boolean = true) {
    val steps = session.steps
    val fraction = session.run?.effectiveProgressFraction
    if (steps.isEmpty() && fraction == null) return
    if (withHeader) SectionHeader(stringResource(R.string.session_steps)) else Spacer(Modifier.height(4.dp))
    if (fraction != null && steps.isEmpty()) {
        Column(Modifier.padding(horizontal = 20.dp, vertical = 8.dp)) {
            session.stepText?.let {
                Text(it, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(bottom = 8.dp))
            }
            LinearProgressIndicator(
                progress = { fraction },
                modifier = Modifier.fillMaxWidth(),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                trackColor = MaterialTheme.colorScheme.surfaceContainerHighest,
                drawStopIndicator = {},
            )
        }
        return
    }
    var all by rememberSaveable(session.sessionKey) { mutableStateOf(false) }
    val activeAt = steps.indexOfFirst { stepState(it.state) == StepState.ACTIVE }.coerceAtLeast(0)
    // A long plan opens around the current step, not at its start.
    val from = if (all || steps.size <= STEPS_SHOWN) 0 else (activeAt - 3).coerceIn(0, steps.size - STEPS_SHOWN)
    val shown = if (all) steps else steps.drop(from).take(STEPS_SHOWN)
    Column(Modifier.padding(horizontal = 20.dp)) {
        shown.forEach { StepRow(it) }
    }
    if (steps.size > STEPS_SHOWN) {
        QuietButton(
            if (all) stringResource(R.string.action_show_less) else stringResource(R.string.session_all_steps, steps.size),
            onClick = { all = !all },
            modifier = Modifier.padding(start = 8.dp),
        )
    }
}

@Composable
private fun StepRow(step: RunNode) {
    val state = stepState(step.state)
    val word = stringResource(
        when (state) {
            StepState.DONE -> R.string.step_done
            StepState.ACTIVE -> R.string.step_active
            StepState.FAILED -> R.string.step_failed
            StepState.PENDING -> R.string.step_pending
        },
    )
    Row(
        Modifier
            .fillMaxWidth()
            .padding(vertical = 7.dp)
            .clearAndSetSemantics { contentDescription = "$word: ${step.label}" },
    ) {
        StepMark(state, Modifier.padding(top = 2.dp))
        Spacer(Modifier.width(12.dp))
        Text(
            step.label,
            style = MaterialTheme.typography.bodyLarge.copy(
                fontWeight = if (state == StepState.ACTIVE) FontWeight.Medium else FontWeight.Normal,
            ),
            color = when (state) {
                StepState.PENDING -> MaterialTheme.colorScheme.onSurfaceVariant
                StepState.FAILED -> herdallColors.fail
                else -> MaterialTheme.colorScheme.onSurface
            },
        )
    }
}

// endregion

// region Subagents

@Composable
internal fun SubagentsSection(session: SessionSnapshot, now: Long) {
    val agents = session.activeSubagents
    if (agents.isEmpty()) return
    SectionHeader(stringResource(R.string.session_subagents))
    Group {
        agents.forEachIndexed { index, agent ->
            GroupSegment(index, agents.size) { SubagentRow(agent, now) }
        }
    }
}

@Composable
private fun SubagentRow(agent: ActiveSubagent, now: Long) {
    val state = when (agent.status) {
        SubagentStatus.RUNNING -> StepState.ACTIVE
        SubagentStatus.DONE -> StepState.DONE
        SubagentStatus.ERROR -> StepState.FAILED
        else -> StepState.PENDING
    }
    RowContent(
        title = agent.displayLabel,
        detail = agent.cleanActivity,
        leading = { StepMark(state) },
        trailing = {
            Text(
                InboxFormat.timeLabel(agent.startedAtMs, if (agent.isActive) now else agent.updatedAtMs ?: agent.startedAtMs),
                style = MaterialTheme.typography.bodyMedium.copy(fontFeatureSettings = "tnum"),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        },
    )
}

// endregion

// region Files

/** The path below the repository, or name and folder for files somewhere else. */
private fun SessionSnapshot.shownPath(raw: String): String {
    val clean = raw.trim().replace('\\', '/')
    val roots = listOfNotNull(cwd, projectRoot, repoRoot).map { it.trim().replace('\\', '/').trimEnd('/') }
        .filter { it.isNotEmpty() }
        .sortedByDescending { it.length }
    roots.firstOrNull { clean.startsWith("$it/") }?.let { return clean.removePrefix("$it/") }
    if (!clean.startsWith("/") && !clean.startsWith("~")) return clean
    val file = classifyTouchedPath(raw)
    return listOfNotNull(file.directory?.takeIf { it.isNotBlank() }, file.fileName).joinToString("/")
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun FilesSection(session: SessionSnapshot, canPreview: Boolean, onOpenFile: (String) -> Unit) {
    val files = remember(session.filesTouched, session.activePlanPath) {
        session.prioritizedShowcaseFiles.filterNot { it == session.activePlanPath }
    }
    if (files.isEmpty()) return
    val context = LocalContext.current
    var all by rememberSaveable(session.sessionKey) { mutableStateOf(false) }
    val shown = if (all || files.size <= FILES_SHOWN + 1) files else files.take(FILES_SHOWN)
    val copyLabel = stringResource(R.string.action_copy_path)
    val copied = stringResource(R.string.copied)
    val count = shown.size + if (shown.size < files.size || all) 1 else 0
    SectionHeader(stringResource(R.string.session_changed_files))
    Group {
        shown.forEachIndexed { index, raw ->
            val path = session.shownPath(raw)
            fun copy() {
                copyToClipboard(context, copyLabel, raw)
                Toast.makeText(context, copied, Toast.LENGTH_SHORT).show()
            }
            GroupSegment(index, count) {
                FileRow(
                    path = path,
                    delta = session.fileDeltas[raw],
                    modifier = Modifier.combinedClickable(
                        onClickLabel = if (canPreview) stringResource(R.string.request_show_file) else copyLabel,
                        onLongClickLabel = copyLabel,
                        onLongClick = ::copy,
                        onClick = { if (canPreview) onOpenFile(raw) else copy() },
                    ),
                )
            }
        }
        if (count > shown.size) {
            GroupSegment(count - 1, count, onClick = { all = !all }) {
                RowContent(
                    if (all) stringResource(R.string.action_show_less) else stringResource(R.string.session_all_files, files.size),
                    titleColor = herdallColors.link,
                )
            }
        }
    }
    // No switch opens the files of a cloud machine.
    if (!canPreview && session.cloud == null) GroupFooter(stringResource(R.string.session_preview_off))
}

@Composable
private fun FileRow(path: String, delta: FileLineDelta?, modifier: Modifier) {
    val numbers = MaterialTheme.typography.bodyMedium.copy(fontFeatureSettings = "tnum")
    val added = delta?.added ?: 0
    val removed = delta?.removed ?: 0
    val spoken = if (delta != null) {
        "$path. " + stringResource(R.string.lines_spoken, added, removed)
    } else {
        path
    }
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = 52.dp)
            .padding(horizontal = 16.dp, vertical = 10.dp)
            .semantics(mergeDescendants = true) { contentDescription = spoken },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(
            path,
            style = CodeTextStyle,
            // The file name is at the end, so the start gives way. Large text gets every line it needs.
            maxLines = if (isLargeText()) Int.MAX_VALUE else 1,
            overflow = if (isLargeText()) TextOverflow.Clip else TextOverflow.StartEllipsis,
            modifier = Modifier
                .weight(1f)
                .clearAndSetSemantics {},
        )
        if (added > 0) {
            Text("+$added", style = numbers, color = herdallColors.added, modifier = Modifier.clearAndSetSemantics {})
        }
        if (removed > 0) {
            Text(
                "\u2212$removed",
                style = numbers,
                color = herdallColors.fail,
                modifier = Modifier.clearAndSetSemantics {},
            )
        }
    }
}

// endregion

// region Allow rules

internal enum class RuleKind { COMMAND, FOLDER, FILE }

// Rules come as "cargo test*", "Edit src/routes/*" or "Edit README.md".
internal fun parseRule(rule: String): Pair<RuleKind, String> {
    val target = rule.trim().removePrefix("Edit ").trim()
    return when {
        !rule.trim().startsWith("Edit ") -> RuleKind.COMMAND to target.trimEnd('*').trim()
        target.endsWith("/*") -> RuleKind.FOLDER to target.removeSuffix("/*")
        else -> RuleKind.FILE to target
    }
}

/** "Allow edits in src/routes for 30 min" for the rule the computer offers. */
@Composable
internal fun allowForNowLabel(rule: String): String {
    val (kind, target) = parseRule(rule)
    return stringResource(
        when (kind) {
            RuleKind.COMMAND -> R.string.rule_allow_command
            RuleKind.FOLDER -> R.string.rule_allow_folder
            RuleKind.FILE -> R.string.rule_allow_file
        },
        target,
    )
}

@Composable
private fun ruleTitle(rule: String): String {
    val (kind, target) = parseRule(rule)
    return stringResource(
        when (kind) {
            RuleKind.COMMAND -> R.string.rule_command
            RuleKind.FOLDER -> R.string.rule_folder
            RuleKind.FILE -> R.string.rule_file
        },
        target,
    )
}

@Composable
internal fun AllowRulesSection(vm: HerdallAndroidViewModel, session: SessionSnapshot, now: Long) {
    val rules = session.visibleAllowRules(now)
    if (rules.isEmpty()) return
    val busy by vm.ruleRevokeBusyKeys.collectAsStateWithLifecycle()
    val key = session.sessionKey
    val allBusy = "$key:*" in busy
    SectionHeader(stringResource(R.string.rules_title)) {
        if (rules.size > 1) {
            QuietButton(
                stringResource(R.string.rules_stop_all),
                onClick = { vm.revokeSessionRule(key) },
                enabled = !allBusy,
            )
        }
    }
    Group {
        rules.forEachIndexed { index, rule ->
            GroupSegment(index, rules.size) {
                RowContent(
                    title = ruleTitle(rule.pattern),
                    detail = rule.remainingMinutes(now).let { pluralStringResource(R.plurals.rules_minutes_left, it, it) },
                    trailing = {
                        QuietButton(
                            stringResource(R.string.rules_stop),
                            onClick = { vm.revokeSessionRule(key, rule.pattern) },
                            enabled = !allBusy && "$key:${rule.pattern}" !in busy,
                        )
                    },
                )
            }
        }
    }
}

// endregion

// region About

private class Fact(val name: String, val value: String, val onClick: (() -> Unit)? = null, val isWeb: Boolean = false)

/** Facts one looks up now and then. Closed until somebody asks, except for links. */
@Composable
internal fun AboutSection(session: SessionSnapshot, canPreview: Boolean, onOpenFile: (String) -> Unit) {
    val context = LocalContext.current
    val review = when (session.visiblePullRequest?.reviewStateKind) {
        PullRequestReviewState.APPROVED -> stringResource(R.string.review_approved)
        PullRequestReviewState.CHANGES_REQUESTED -> stringResource(R.string.review_changes)
        PullRequestReviewState.PENDING -> stringResource(R.string.review_pending)
        PullRequestReviewState.DRAFT -> stringResource(R.string.review_draft)
        PullRequestReviewState.UNKNOWN, null -> ""
    }
    val links = buildList {
        session.visiblePullRequest?.let { pr ->
            val url = pr.openableUrl
            add(
                Fact(
                    name = pr.chipText ?: "#${pr.number}",
                    value = review,
                    onClick = url?.let { { openExternalUrl(context, it) } },
                    isWeb = true,
                ),
            )
        }
        val plan = session.activePlanPath
        val planName = session.activePlanDisplayName
        if (plan != null && planName != null) {
            val canOpen = canPreview && classifyTouchedPath(plan).fileClass != TouchedFileClass.MEMORY
            add(Fact(stringResource(R.string.about_plan), planName, if (canOpen) ({ onOpenFile(plan) }) else null))
        }
    }
    val usage = session.usage
    val facts = buildList {
        val rhythm = session.effectiveRhythm
        session.sessionGoalText?.let { add(Fact(stringResource(R.string.about_goal), it)) }
        session.distinctLatestRequest?.let { add(Fact(stringResource(R.string.about_latest), it)) }
        add(Fact(stringResource(R.string.about_agent), session.harnessDisplayName))
        session.shortModelName?.let { add(Fact(stringResource(R.string.about_model), it)) }
        usage?.contextUsedPct?.let {
            add(Fact(stringResource(R.string.about_context), stringResource(R.string.about_context_used, it)))
        }
        usage?.formattedTokensSummary?.let { add(Fact(stringResource(R.string.about_tokens), it)) }
        usage?.formattedCost?.let { add(Fact(stringResource(R.string.about_cost), it)) }
        session.lineTotals?.takeIf { it.added > 0 || it.removed > 0 }?.let {
            add(Fact(stringResource(R.string.about_lines), it.displayText))
        }
        session.activeMs.takeIf { it >= 60_000L }?.let {
            add(Fact(stringResource(R.string.about_worked), InboxFormat.duration(it)))
        }
        session.digest?.stats?.let { stats ->
            if (stats.reads > 0) add(Fact(stringResource(R.string.about_reads), stats.reads.toString()))
            if (stats.edits > 0) add(Fact(stringResource(R.string.about_edits), stats.edits.toString()))
            if (stats.commands > 0) add(Fact(stringResource(R.string.about_commands), stats.commands.toString()))
        }
        session.run?.metrics?.forEach { (name, value) -> add(Fact(name, value)) }
        if (rhythm.isNotEmpty()) {
            val good = rhythm.count { it == PulseOutcome.OK }
            add(Fact(stringResource(R.string.about_recent), stringResource(R.string.about_good_of, good, rhythm.size)))
        }
    }
    if (links.isNotEmpty()) {
        Spacer(Modifier.height(16.dp))
        Group {
            links.forEachIndexed { index, link ->
                GroupSegment(index, links.size, onClick = link.onClick) {
                    RowContent(
                        title = link.name,
                        detail = link.value,
                        trailing = if (link.isWeb && link.onClick != null) {
                            {
                                Icon(
                                    Icons.AutoMirrored.Outlined.OpenInNew,
                                    contentDescription = null,
                                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        } else {
                            null
                        },
                    )
                }
            }
        }
    }
    var open by rememberSaveable(session.sessionKey) { mutableStateOf(false) }
    Spacer(Modifier.height(16.dp))
    Group {
        val count = if (open) facts.size + 1 else 1
        GroupSegment(0, count, onClick = { open = !open }) {
            RowContent(
                stringResource(R.string.about_title),
                trailing = {
                    Icon(
                        if (open) Icons.Outlined.ExpandLess else Icons.Outlined.ExpandMore,
                        stringResource(if (open) R.string.action_show_less else R.string.action_show_more),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                },
            )
        }
        if (open) {
            facts.forEachIndexed { index, fact ->
                GroupSegment(index + 1, count) { FactRow(fact) }
            }
        }
    }
}

/** Short values stand at the right; a sentence gets its own line. */
@Composable
private fun FactRow(fact: Fact) {
    if (fact.value.length > 28) {
        Column(Modifier.padding(horizontal = ScreenMargin, vertical = 12.dp)) {
            Text(
                fact.name,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Text(fact.value, style = MaterialTheme.typography.bodyLarge)
        }
    } else {
        RowContent(
            fact.name,
            modifier = Modifier.semantics(mergeDescendants = true) {},
            trailing = {
                Text(
                    fact.value,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            },
        )
    }
}

// endregion
