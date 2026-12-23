package dev.herdall.android.ui.limits

import android.text.format.DateFormat
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.R
import dev.herdall.android.ui.common.ClockText
import dev.herdall.android.ui.common.Group
import dev.herdall.android.ui.common.GroupFooter
import dev.herdall.android.ui.common.GroupSegment
import dev.herdall.android.ui.common.RowContent
import dev.herdall.android.ui.common.SectionHeader
import dev.herdall.android.ui.common.SubScreenList
import dev.herdall.android.ui.common.isLargeText
import dev.herdall.android.ui.common.rememberNow
import dev.herdall.android.ui.settings.QuietValue
import dev.herdall.android.ui.theme.herdallColors
import dev.herdall.shared.model.DailyFlightDay
import dev.herdall.shared.model.DailyFlightLog
import dev.herdall.shared.model.InboxFormat
import dev.herdall.shared.model.LimitWindow
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Locale

/** What is left on every account, then what the agents did this week. */
@Composable
internal fun LimitsScreen(vm: HerdallAndroidViewModel, onBack: () -> Unit) {
    val mission by vm.missionState.collectAsStateWithLifecycle()
    val now = rememberNow(20_000L)
    val limits = mission.limitSummaries(now)
    val log = mission.flightLog
    SubScreenList(stringResource(R.string.limits_title), onBack) {
        if (limits.isEmpty()) {
            item {
                Column(Modifier.padding(horizontal = 32.dp, vertical = 24.dp)) {
                    Text(stringResource(R.string.limits_empty_title), style = MaterialTheme.typography.headlineSmall)
                    Spacer(Modifier.height(8.dp))
                    Text(
                        stringResource(R.string.limits_empty_text),
                        style = MaterialTheme.typography.bodyLarge,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        limits.forEach { limit ->
            item(key = limit.agent.name) {
                SectionHeader(limit.agentName) { limit.staleText?.let { QuietValue(it) } }
                Group {
                    limit.windows.forEachIndexed { index, window ->
                        GroupSegment(index, limit.windows.size) { LimitWindowRow(window, now) }
                    }
                }
            }
        }
        if (limits.isNotEmpty()) item { GroupFooter(stringResource(R.string.limits_footer)) }
        if (log.hasHistory || log.todayMissions > 0) item { WeekSection(log) }
    }
}

@Composable
private fun LimitWindowRow(window: LimitWindow, now: Long) {
    val context = LocalContext.current
    val colors = herdallColors
    val resets = window.resetsAtMs?.takeIf { it > now }?.let { ClockText.resetLine(context, it, now) }
    Column(
        Modifier
            .padding(horizontal = 16.dp, vertical = 14.dp)
            .semantics(mergeDescendants = true) {},
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(window.title, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
            Text(
                window.leftLine,
                style = MaterialTheme.typography.bodyLarge.copy(
                    fontWeight = FontWeight.SemiBold,
                    fontFeatureSettings = "tnum",
                ),
                color = if (window.isLow) colors.askText else MaterialTheme.colorScheme.onSurface,
            )
        }
        Spacer(Modifier.height(10.dp))
        LinearProgressIndicator(
            progress = { window.percentLeft / 100f },
            modifier = Modifier
                .fillMaxWidth()
                .height(6.dp)
                // The number next to it already says it.
                .clearAndSetSemantics {},
            color = if (window.isLow) colors.ask else MaterialTheme.colorScheme.onSurfaceVariant,
            trackColor = MaterialTheme.colorScheme.surfaceContainerHighest,
            gapSize = 0.dp,
            drawStopIndicator = {},
        )
        if (resets != null) {
            Spacer(Modifier.height(8.dp))
            Text(resets, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

// region Week

@Composable
private fun WeekSection(log: DailyFlightLog) {
    SectionHeader(stringResource(R.string.week_title))
    val today = buildList {
        add(R.string.week_finished to log.todayMissions.toString())
        if (log.todayActiveMs >= 60_000L) add(R.string.about_worked to InboxFormat.duration(log.todayActiveMs))
        if (log.todayEdits > 0) add(R.string.about_edits to log.todayEdits.toString())
        if (log.todayCommands > 0) add(R.string.about_commands to log.todayCommands.toString())
        if (log.todayRepos > 0) add(R.string.week_repos to log.todayRepos.toString())
    }
    val hasDays = log.last7Days.isNotEmpty()
    if (hasDays) {
        Group {
            GroupSegment(0, 1) {
                Column(Modifier.padding(16.dp)) {
                    Text(
                        pluralStringResource(R.plurals.week_total, log.weekTotalMissions, log.weekTotalMissions),
                        style = MaterialTheme.typography.bodyLarge,
                    )
                    Spacer(Modifier.height(12.dp))
                    DayBars(log.last7Days)
                }
            }
        }
    }
    SectionHeader(stringResource(R.string.week_today))
    Group {
        today.forEachIndexed { index, (name, value) ->
            GroupSegment(index, today.size) {
                RowContent(
                    stringResource(name),
                    modifier = Modifier.semantics(mergeDescendants = true) {},
                    trailing = { QuietValue(value) },
                )
            }
        }
    }
}

/** The last entry is today; the names come from the calendar so they are in the phone's language. */
@Composable
private fun DayBars(days: List<DailyFlightDay>) {
    val locale = LocalConfiguration.current.locales[0] ?: Locale.getDefault()
    val short = SimpleDateFormat(DateFormat.getBestDateTimePattern(locale, "EEE"), locale)
    val long = SimpleDateFormat(DateFormat.getBestDateTimePattern(locale, "EEEE"), locale)
    val most = days.maxOf { it.missions }.coerceAtLeast(1)
    val compact = isLargeText()
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Bottom) {
        days.forEachIndexed { index, day ->
            val date = Calendar.getInstance().apply { add(Calendar.DAY_OF_YEAR, index - days.lastIndex) }.time
            val isToday = index == days.lastIndex
            val spoken = "${long.format(date)}, " + pluralStringResource(R.plurals.week_total, day.missions, day.missions)
            Column(
                Modifier
                    .weight(1f)
                    .clearAndSetSemantics { contentDescription = spoken },
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                if (!compact) {
                    Text(
                        if (day.missions > 0) day.missions.toString() else "",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Spacer(Modifier.height(4.dp))
                Box(
                    Modifier
                        .fillMaxWidth()
                        .height(if (day.missions == 0) 3.dp else (56f * day.missions / most).coerceAtLeast(8f).dp)
                        .background(
                            when {
                                day.missions == 0 -> MaterialTheme.colorScheme.surfaceContainerHighest
                                isToday -> MaterialTheme.colorScheme.primary
                                else -> MaterialTheme.colorScheme.onSurfaceVariant
                            },
                            RoundedCornerShape(4.dp),
                        ),
                )
                Spacer(Modifier.height(6.dp))
                Text(
                    if (compact) short.format(date).take(1) else short.format(date),
                    style = MaterialTheme.typography.labelSmall,
                    color = if (isToday) {
                        MaterialTheme.colorScheme.onSurface
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
                    fontWeight = if (isToday) FontWeight.SemiBold else FontWeight.Normal,
                    maxLines = 1,
                    textAlign = TextAlign.Center,
                )
            }
        }
    }
}

// endregion
