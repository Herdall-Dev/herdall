package dev.herdall.android.ui.components

import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * Lays [items] out left to right at their natural single-line widths and moves an item to the next
 * line when it no longer fits beside the previous one (the Compose counterpart of the iOS
 * `ViewThatFits { HStack; VStack }` readings). An item that starts a line is measured against the
 * full width, so long text inside it truncates or wraps on its own instead of squeezing a
 * neighbour to zero width, and nothing is clipped mid-glyph at large font scales.
 *
 * [separator] (for example a muted "·") is drawn only between items that share a line, never at
 * the start or end of a line. With [alignLastItemToEnd], a last item that shares its line with
 * earlier items sits flush against the end edge (a `SpaceBetween` row while everything fits).
 */
@Composable
fun SeparatedFlowRow(
    items: List<@Composable () -> Unit>,
    modifier: Modifier = Modifier,
    spacing: Dp = 6.dp,
    lineSpacing: Dp = 3.dp,
    alignLastItemToEnd: Boolean = false,
    separator: (@Composable () -> Unit)? = null,
) {
    Layout(
        modifier = modifier,
        content = {
            items.forEachIndexed { index, item ->
                if (index > 0 && separator != null) {
                    Box(Modifier.layoutId(SeparatorSlot)) { separator() }
                }
                Box(Modifier.layoutId(ItemSlot)) { item() }
            }
        },
    ) { measurables, constraints ->
        val itemMeasurables = measurables.filter { it.layoutId == ItemSlot }
        if (itemMeasurables.isEmpty()) {
            return@Layout layout(constraints.minWidth, constraints.minHeight) {}
        }
        val separatorMeasurables = measurables.filter { it.layoutId == SeparatorSlot }
        val gap = spacing.roundToPx()
        val lineGap = lineSpacing.roundToPx()
        val bounded = constraints.hasBoundedWidth
        val lineWidth = if (bounded) constraints.maxWidth else Constraints.Infinity

        // Separators are tiny fixed glyphs: measure them unconstrained; separatorPlaceables[i - 1]
        // precedes item i.
        val separatorPlaceables = separatorMeasurables.map { it.measure(Constraints()) }
        val separatorWidth = separatorPlaceables.maxOfOrNull { it.width }
        val intrinsic = itemMeasurables.map { it.maxIntrinsicWidth(Constraints.Infinity).coerceAtMost(lineWidth) }
        val slots = separatedFlowSlots(intrinsic, separatorWidth, gap, lineWidth)

        val itemPlaceables = itemMeasurables.mapIndexed { i, m ->
            val available = if (bounded) (lineWidth - slots[i].x).coerceAtLeast(0) else Constraints.Infinity
            m.measure(Constraints(maxWidth = available))
        }

        val lineCount = slots.last().line + 1
        val lineHeights = IntArray(lineCount)
        slots.forEachIndexed { i, slot ->
            var h = itemPlaceables[i].height
            if (slot.separatorX != null) {
                separatorPlaceables.getOrNull(i - 1)?.let { h = maxOf(h, it.height) }
            }
            lineHeights[slot.line] = maxOf(lineHeights[slot.line], h)
        }
        val lineTops = IntArray(lineCount)
        for (line in 1 until lineCount) {
            lineTops[line] = lineTops[line - 1] + lineHeights[line - 1] + lineGap
        }

        val lastIndex = itemPlaceables.lastIndex
        val justifyLast = alignLastItemToEnd && bounded && lastIndex > 0 &&
            slots[lastIndex].line == slots[lastIndex - 1].line
        val xs = IntArray(itemPlaceables.size) { slots[it].x }
        if (justifyLast) {
            xs[lastIndex] = maxOf(slots[lastIndex].x, lineWidth - itemPlaceables[lastIndex].width)
        }

        val contentWidth = itemPlaceables.indices.maxOf { xs[it] + itemPlaceables[it].width }
        val width = if (alignLastItemToEnd && bounded) {
            lineWidth
        } else {
            contentWidth.coerceIn(constraints.minWidth, constraints.maxWidth)
        }
        val height = (lineTops[lineCount - 1] + lineHeights[lineCount - 1]).coerceAtLeast(constraints.minHeight)

        layout(width, height) {
            slots.forEachIndexed { i, slot ->
                val top = lineTops[slot.line]
                val lineHeight = lineHeights[slot.line]
                if (slot.separatorX != null) {
                    separatorPlaceables.getOrNull(i - 1)?.let { sep ->
                        val sepX = if (i == lastIndex && justifyLast) xs[i] - gap - sep.width else slot.separatorX
                        sep.placeRelative(sepX, top + (lineHeight - sep.height) / 2)
                    }
                }
                val p = itemPlaceables[i]
                p.placeRelative(xs[i], top + (lineHeight - p.height) / 2)
            }
        }
    }
}

private object ItemSlot
private object SeparatorSlot

/** Where one item of a [SeparatedFlowRow] goes: its line, its start x, and its separator's x (if any). */
internal data class FlowSlot(val line: Int, val x: Int, val separatorX: Int?)

/**
 * Greedy line breaking for [SeparatedFlowRow]. Each item keeps its natural width ([widths], already
 * capped at [lineWidth]); an item joins the current line when it fits after `gap`, the optional
 * separator and another `gap`, otherwise it starts a new line at x = 0 with no separator.
 */
internal fun separatedFlowSlots(
    widths: List<Int>,
    separatorWidth: Int?,
    gap: Int,
    lineWidth: Int,
): List<FlowSlot> {
    val slots = ArrayList<FlowSlot>(widths.size)
    var line = 0
    var cursor = 0L
    widths.forEachIndexed { index, width ->
        if (index == 0) {
            slots += FlowSlot(line = 0, x = 0, separatorX = null)
            cursor = width.toLong()
            return@forEachIndexed
        }
        val separatorX = cursor + gap
        val itemX = if (separatorWidth != null) separatorX + separatorWidth + gap else separatorX
        if (itemX + width <= lineWidth) {
            slots += FlowSlot(
                line = line,
                x = itemX.toInt(),
                separatorX = if (separatorWidth != null) separatorX.toInt() else null,
            )
            cursor = itemX + width
        } else {
            line += 1
            slots += FlowSlot(line = line, x = 0, separatorX = null)
            cursor = width.toLong()
        }
    }
    return slots
}
