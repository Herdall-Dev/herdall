package dev.herdall.android.ui.activity

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.R
import dev.herdall.android.ui.common.ClockText
import dev.herdall.android.ui.common.GroupGap
import dev.herdall.android.ui.common.GroupSegment
import dev.herdall.android.ui.common.ScreenMargin
import dev.herdall.android.ui.common.SectionHeader
import dev.herdall.android.ui.common.StepMark
import dev.herdall.android.ui.common.StepState
import dev.herdall.android.ui.common.SubScreenList
import dev.herdall.android.ui.common.rememberNow
import dev.herdall.android.ui.theme.herdallColors
import dev.herdall.shared.model.CanonicalEvent
import dev.herdall.shared.model.InboxFormat
import dev.herdall.shared.model.Milestone

/** What happened in a session: a short summary first, then every event, newest first. */
@Composable
internal fun ActivityLogScreen(vm: HerdallAndroidViewModel, sessionKey: String, onBack: () -> Unit) {
    val detail by vm.detailState.collectAsStateWithLifecycle()
    val now = rememberNow(20_000L)
    var failedOnly by rememberSaveable { mutableStateOf(false) }
    val mine = detail?.takeIf { it.session.sessionKey == sessionKey }
    val milestones = remember(mine?.milestones, failedOnly) {
        mine?.milestones.orEmpty().filter { !failedOnly || !it.ok }.asReversed()
    }
    val events = remember(mine?.events, failedOnly) {
        mine?.events.orEmpty().filter { !failedOnly || it.isError }.sortedByDescending { it.timestampMs }
    }
    val hasFailures = mine != null && (mine.events.any { it.isError } || mine.milestones.any { !it.ok })

    SubScreenList(stringResource(R.string.menu_activity_log), onBack) {
        if (hasFailures) {
            item {
                Row(Modifier.padding(horizontal = ScreenMargin * 2, vertical = 4.dp)) {
                    FilterChip(
                        selected = failedOnly,
                        onClick = { failedOnly = !failedOnly },
                        label = { Text(stringResource(R.string.log_failed_only)) },
                    )
                }
            }
        }
        if (mine == null || (milestones.isEmpty() && events.isEmpty())) {
            item {
                Text(
                    stringResource(if (mine == null) R.string.session_loading else R.string.log_empty),
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(ScreenMargin * 2),
                )
            }
        }
        if (milestones.isNotEmpty()) {
            item { SectionHeader(stringResource(R.string.log_summary)) }
            itemsIndexed(milestones) { index, item ->
                LogSegment(index, milestones.size) { MilestoneRow(item, now) }
            }
        }
        if (events.isNotEmpty()) {
            item { SectionHeader(stringResource(R.string.log_events)) }
            itemsIndexed(events) { index, item ->
                LogSegment(index, events.size) { EventRow(item, now) }
            }
        }
    }
}

@Composable
private fun LogSegment(index: Int, count: Int, content: @Composable () -> Unit) {
    Column(Modifier.padding(start = ScreenMargin, end = ScreenMargin, bottom = GroupGap)) {
        GroupSegment(index, count, content = content)
    }
}

@Composable
private fun LogRow(title: String, detail: String?, meta: String, isError: Boolean) {
    Row(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 12.dp)
            .semantics(mergeDescendants = true) {},
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (isError) StepMark(StepState.FAILED)
        Column(Modifier.weight(1f)) {
            SelectionContainer {
                Text(
                    if (isError) "${stringResource(R.string.step_failed)}: $title" else title,
                    style = MaterialTheme.typography.bodyLarge,
                    color = if (isError) herdallColors.fail else MaterialTheme.colorScheme.onSurface,
                )
            }
            if (!detail.isNullOrBlank()) {
                Text(
                    detail,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Spacer(Modifier.height(2.dp))
            Text(
                meta,
                style = MaterialTheme.typography.bodyMedium.copy(fontFeatureSettings = "tnum"),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun MilestoneRow(item: Milestone, now: Long) {
    val context = LocalContext.current
    val meta = listOfNotNull(
        item.startedAtMs.takeIf { it > 0L }?.let { ClockText.logTime(context, it, now) },
        (item.endedAtMs - item.startedAtMs).takeIf { item.startedAtMs > 0L && it >= 1_000L }?.let(InboxFormat::duration),
        item.count.takeIf { it > 1 }?.let { stringResource(R.string.log_times, it) },
    ).joinToString(" · ")
    LogRow(item.title, item.detail, meta, isError = !item.ok)
}

@Composable
private fun EventRow(item: CanonicalEvent, now: Long) {
    val context = LocalContext.current
    val meta = listOfNotNull(
        ClockText.logTime(context, item.timestampMs, now),
        item.durationMs?.takeIf { it >= 1_000L }?.let(InboxFormat::duration),
    ).joinToString(" · ")
    LogRow(eventTitle(item), null, meta, isError = item.isError)
}

/** The fixed sentences of the shared model in the phone's language; everything else is quoted. */
@Composable
private fun eventTitle(item: CanonicalEvent): String {
    val line = item.summaryLine
    val res = when (line) {
        "Session started" -> R.string.event_session_started
        "New turn started" -> R.string.event_turn_started
        "Turn finished" -> R.string.event_turn_finished
        "Session ended" -> R.string.event_session_ended
        "Waiting for input" -> R.string.event_waiting
        "Subagent finished" -> R.string.event_subagent_finished
        "Subagent failed" -> R.string.event_subagent_failed
        else -> null
    }
    return when {
        res != null -> stringResource(res)
        item.kindType == "waiting_for_input" ->
            "${stringResource(R.string.event_waiting)}: ${line.removePrefix("Waiting: ")}"
        item.kindType == "subagent_started" ->
            stringResource(R.string.event_subagent_started, line.removePrefix("Subagent: "))
        else -> line
    }
}
