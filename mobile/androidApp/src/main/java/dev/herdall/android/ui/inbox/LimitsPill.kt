package dev.herdall.android.ui.inbox

import android.content.Context
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import dev.herdall.android.R
import dev.herdall.android.ui.common.ClockText
import dev.herdall.android.ui.common.Group
import dev.herdall.android.ui.common.GroupSegment
import dev.herdall.android.ui.common.SectionHeader
import dev.herdall.android.ui.theme.herdallColors
import dev.herdall.shared.model.LimitSummary

private val PillPadding = 24.dp

/** "Claude **24% left** until 16:40", "Codex **82%**". Only the first one says "left". */
private fun line(
    context: Context,
    limits: List<LimitSummary>,
    now: Long,
    withReset: Boolean,
    low: Color,
): AnnotatedString = buildAnnotatedString {
    limits.forEachIndexed { index, limit ->
        if (index > 0) append("    ")
        append(limit.agentName)
        append(" ")
        val whole = if (index == 0) limit.barLine else limit.shortBarLine
        val style = SpanStyle(fontWeight = FontWeight.SemiBold, color = if (limit.isLow) low else Color.Unspecified)
        withStyle(style) { append(whole.removePrefix(limit.agentName).trim()) }
        val resetsAt = limit.resetsAtMs
        if (withReset && limit.isLow && resetsAt != null && resetsAt > now) {
            append(" ")
            append(context.getString(R.string.limits_until, ClockText.shortReset(context, resetsAt, now)))
        }
    }
}

/** What is left on the accounts, always in reach of the thumb. Says as much as the width allows. */
@Composable
internal fun LimitsPill(limits: List<LimitSummary>, now: Long, onOpen: () -> Unit) {
    val context = LocalContext.current
    val low = herdallColors.askText
    val style = MaterialTheme.typography.bodyMedium.copy(fontFeatureSettings = "tnum")
    val measurer = rememberTextMeasurer()
    val spoken = limits.joinToString(". ") { it.accessibilityLabel }
    val label = stringResource(R.string.limits_title)
    BoxWithConstraints(contentAlignment = Alignment.Center) {
        val room = with(LocalDensity.current) { (maxWidth - PillPadding * 2).roundToPx() }
        val text = remember(limits, now / 60_000L, room, low, style) {
            val two = limits.take(2)
            listOf(
                line(context, two, now, withReset = true, low = low),
                line(context, two, now, withReset = false, low = low),
                line(context, limits.take(1), now, withReset = false, low = low),
            ).let { all -> all.firstOrNull { measurer.measure(it, style).size.width <= room } ?: all.last() }
        }
        Surface(
            onClick = onOpen,
            shape = CircleShape,
            color = MaterialTheme.colorScheme.surfaceContainerHighest,
            shadowElevation = 3.dp,
            modifier = Modifier.semantics(mergeDescendants = true) { contentDescription = "$label. $spoken" },
        ) {
            Text(text, style = style, maxLines = 1, modifier = Modifier.padding(horizontal = PillPadding, vertical = 17.dp))
        }
    }
}

/** With very large text a floating bar would cover the list, so the limits become its last row. */
@Composable
internal fun LimitsRow(limits: List<LimitSummary>, onOpen: () -> Unit) {
    Column {
        SectionHeader(stringResource(R.string.limits_title))
        Group {
            GroupSegment(0, 1, onClick = onOpen) {
                Column(
                    Modifier
                        .fillMaxWidth()
                        .padding(16.dp),
                ) {
                    limits.forEach {
                        Text(
                            it.barLine,
                            style = MaterialTheme.typography.bodyLarge,
                            color = if (it.isLow) herdallColors.askText else MaterialTheme.colorScheme.onSurface,
                        )
                    }
                }
            }
        }
    }
}
