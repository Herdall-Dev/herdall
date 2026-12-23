package dev.herdall.android.ui.common

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import dev.herdall.android.ui.theme.CodeTextStyle
import dev.herdall.android.ui.theme.herdallColors

internal enum class DiffLineKind { ADDED, REMOVED, PLACE, CONTEXT }

internal data class DiffLine(val kind: DiffLineKind, val text: String)

/**
 * Splits a unified diff into lines to show. The file header lines say nothing the screen does not
 * already say, and "@@" lines only separate places, so the first one is left out.
 */
internal fun parseDiffLines(diff: String): List<DiffLine> {
    val out = mutableListOf<DiffLine>()
    var inHeader = true
    for (raw in diff.replace("\r\n", "\n").trimEnd('\n').split('\n')) {
        if (raw.startsWith("@@")) {
            inHeader = false
            if (out.isNotEmpty()) out += DiffLine(DiffLineKind.PLACE, "\u2026")
            continue
        }
        val isFileHeader = raw.startsWith("diff --git ") || raw.startsWith("index ") ||
            raw.startsWith("new file mode") || raw.startsWith("deleted file mode") ||
            (inHeader && (raw.startsWith("--- ") || raw.startsWith("+++ ")))
        if (isFileHeader) {
            inHeader = true
            continue
        }
        when {
            raw.startsWith("+") -> out += DiffLine(DiffLineKind.ADDED, "+ " + raw.drop(1))
            raw.startsWith("-") -> out += DiffLine(DiffLineKind.REMOVED, "\u2212 " + raw.drop(1))
            raw.startsWith("\\") -> Unit
            else -> out += DiffLine(DiffLineKind.CONTEXT, "  " + raw.removePrefix(" "))
        }
        if (inHeader && raw.isNotBlank()) inHeader = false
    }
    return out
}

/** A change, one coloured line per changed line, with "+" and "−" in front so colour is not alone. */
@Composable
fun DiffBlock(diff: String, modifier: Modifier = Modifier, wrap: Boolean = false) {
    val lines = remember(diff) { parseDiffLines(diff) }
    val colors = herdallColors
    BoxWithConstraints(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(colors.card),
    ) {
        val fullWidth = maxWidth
        val inner = if (wrap) {
            Modifier.fillMaxWidth()
        } else {
            Modifier
                .horizontalScroll(rememberScrollState())
                .widthIn(min = fullWidth)
                .width(IntrinsicSize.Max)
        }
        Column(inner) {
            lines.forEachIndexed { index, line ->
                Text(
                    text = line.text,
                    style = CodeTextStyle,
                    softWrap = wrap,
                    color = if (line.kind == DiffLineKind.PLACE) {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    } else {
                        MaterialTheme.colorScheme.onSurface
                    },
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(
                            when (line.kind) {
                                DiffLineKind.ADDED -> colors.addedBackground
                                DiffLineKind.REMOVED -> colors.removedBackground
                                else -> Color.Transparent
                            },
                        )
                        .padding(
                            start = 12.dp,
                            end = 12.dp,
                            top = if (index == 0) 4.dp else 0.dp,
                            bottom = if (index == lines.lastIndex) 4.dp else 0.dp,
                        ),
                )
            }
        }
    }
}
