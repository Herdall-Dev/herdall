package dev.herdall.android.ui.common

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import dev.herdall.android.ui.theme.CodeTextStyle
import dev.herdall.android.ui.theme.herdallColors

// region Parser

internal sealed interface MarkdownBlock {
    data class Heading(val level: Int, val text: String) : MarkdownBlock
    data class Paragraph(val text: String) : MarkdownBlock
    data class BulletList(val items: List<String>) : MarkdownBlock
    data class NumberedList(val items: List<Pair<String, String>>) : MarkdownBlock
    data class Blockquote(val lines: List<String>) : MarkdownBlock
    data object HorizontalRule : MarkdownBlock
    data class CodeBlock(val language: String?, val code: String) : MarkdownBlock
}

internal object MarkdownBlockParser {
    fun parse(source: String): List<MarkdownBlock> {
        val lines = source.replace("\r\n", "\n").split('\n')
        val blocks = mutableListOf<MarkdownBlock>()
        var idx = 0

        while (idx < lines.size) {
            val trimmed = lines[idx].trim()
            if (trimmed.isEmpty()) {
                idx++
                continue
            }

            // Fenced code block (``` or ~~~)
            if (trimmed.startsWith("```") || trimmed.startsWith("~~~")) {
                val fence = if (trimmed.startsWith("```")) "```" else "~~~"
                val langRaw = trimmed.drop(3).trim()
                val language = langRaw.ifEmpty { null }
                idx++
                val codeLines = mutableListOf<String>()
                while (idx < lines.size) {
                    val candidate = lines[idx]
                    if (candidate.trim().startsWith(fence)) {
                        idx++
                        break
                    }
                    codeLines.add(candidate)
                    idx++
                }
                blocks.add(MarkdownBlock.CodeBlock(language, codeLines.joinToString("\n")))
                continue
            }

            // Horizontal rule
            if (isHorizontalRule(trimmed)) {
                blocks.add(MarkdownBlock.HorizontalRule)
                idx++
                continue
            }

            // ATX Heading
            val heading = parseHeading(trimmed)
            if (heading != null) {
                blocks.add(MarkdownBlock.Heading(heading.first, heading.second))
                idx++
                continue
            }

            // Blockquote
            if (trimmed.startsWith(">")) {
                val quoteLines = mutableListOf<String>()
                while (idx < lines.size) {
                    val qTrim = lines[idx].trim()
                    if (!qTrim.startsWith(">")) break
                    var content = qTrim.drop(1)
                    if (content.startsWith(" ")) content = content.drop(1)
                    quoteLines.add(content)
                    idx++
                }
                blocks.add(MarkdownBlock.Blockquote(quoteLines))
                continue
            }

            // Bullet list
            val firstBullet = parseBullet(trimmed)
            if (firstBullet != null) {
                val items = mutableListOf(firstBullet)
                idx++
                while (idx < lines.size) {
                    val next = parseBullet(lines[idx].trim()) ?: break
                    items.add(next)
                    idx++
                }
                blocks.add(MarkdownBlock.BulletList(items))
                continue
            }

            // Numbered list
            val firstNum = parseNumbered(trimmed)
            if (firstNum != null) {
                val items = mutableListOf(firstNum)
                idx++
                while (idx < lines.size) {
                    val next = parseNumbered(lines[idx].trim()) ?: break
                    items.add(next)
                    idx++
                }
                blocks.add(MarkdownBlock.NumberedList(items))
                continue
            }

            // Paragraph
            val paraLines = mutableListOf(trimmed)
            idx++
            while (idx < lines.size) {
                val nextTrim = lines[idx].trim()
                if (
                    nextTrim.isEmpty() ||
                    nextTrim.startsWith("```") ||
                    nextTrim.startsWith("~~~") ||
                    isHorizontalRule(nextTrim) ||
                    parseHeading(nextTrim) != null ||
                    nextTrim.startsWith(">") ||
                    parseBullet(nextTrim) != null ||
                    parseNumbered(nextTrim) != null
                ) {
                    break
                }
                paraLines.add(nextTrim)
                idx++
            }
            val isTable = paraLines.all { it.startsWith("|") }
            blocks.add(MarkdownBlock.Paragraph(paraLines.joinToString(if (isTable) "\n" else " ")))
        }

        return blocks
    }

    private fun isHorizontalRule(trimmed: String): Boolean {
        val compact = trimmed.replace(" ", "")
        if (compact.length < 3) return false
        return compact.all { it == '-' } || compact.all { it == '*' } || compact.all { it == '_' }
    }

    private fun parseHeading(trimmed: String): Pair<Int, String>? {
        var hashes = 0
        while (hashes < trimmed.length && trimmed[hashes] == '#') {
            hashes++
        }
        if (hashes !in 1..6) return null
        if (hashes >= trimmed.length || trimmed[hashes] != ' ') return null
        val text = trimmed.substring(hashes + 1).trim()
        return if (text.isEmpty()) null else hashes to text
    }

    private fun parseBullet(trimmed: String): String? {
        if (trimmed.length < 2) return null
        val first = trimmed[0]
        if ((first == '-' || first == '*' || first == '+') && trimmed[1] == ' ') {
            return trimmed.substring(2).trim()
        }
        return null
    }

    private fun parseNumbered(trimmed: String): Pair<String, String>? {
        var i = 0
        while (i < trimmed.length && trimmed[i].isDigit()) i++
        if (i == 0 || i + 1 >= trimmed.length) return null
        val delim = trimmed[i]
        if ((delim != '.' && delim != ')') || trimmed[i + 1] != ' ') return null
        return trimmed.substring(0, i) to trimmed.substring(i + 2).trim()
    }
}

internal fun buildInlineMarkdown(raw: String, code: SpanStyle, link: SpanStyle): AnnotatedString = buildAnnotatedString {
    var i = 0
    val len = raw.length
    while (i < len) {
        when {
            // Inline code `...`
            raw[i] == '`' -> {
                val end = raw.indexOf('`', i + 1)
                if (end > i + 1) {
                    withStyle(
                        code,
                    ) {
                        append(raw.substring(i + 1, end))
                    }
                    i = end + 1
                } else {
                    append(raw[i])
                    i++
                }
            }
            // Bold + italic ***...***
            raw.startsWith("***", i) -> {
                val end = raw.indexOf("***", i + 3)
                if (end > i + 3) {
                    withStyle(SpanStyle(fontWeight = FontWeight.Bold, fontStyle = FontStyle.Italic)) {
                        append(raw.substring(i + 3, end))
                    }
                    i = end + 3
                } else {
                    append(raw[i])
                    i++
                }
            }
            // Bold **...** or __...__
            raw.startsWith("**", i) || raw.startsWith("__", i) -> {
                val marker = raw.substring(i, i + 2)
                val end = raw.indexOf(marker, i + 2)
                if (end > i + 2) {
                    withStyle(SpanStyle(fontWeight = FontWeight.Bold)) {
                        append(raw.substring(i + 2, end))
                    }
                    i = end + 2
                } else {
                    append(raw[i])
                    i++
                }
            }
            // Italic *...* or boundary-checked _..._ (preserves snake_case identifiers like last_outcome_detail)
            raw[i] == '*' -> {
                val end = raw.indexOf('*', i + 1)
                if (end > i + 1) {
                    withStyle(SpanStyle(fontStyle = FontStyle.Italic)) {
                        append(raw.substring(i + 1, end))
                    }
                    i = end + 1
                } else {
                    append(raw[i])
                    i++
                }
            }
            raw[i] == '_' && (i == 0 || !raw[i - 1].isLetterOrDigit()) -> {
                var end = raw.indexOf('_', i + 1)
                while (end > i + 1 && end + 1 < len && raw[end + 1].isLetterOrDigit()) {
                    end = raw.indexOf('_', end + 1)
                }
                if (end > i + 1) {
                    withStyle(SpanStyle(fontStyle = FontStyle.Italic)) {
                        append(raw.substring(i + 1, end))
                    }
                    i = end + 1
                } else {
                    append(raw[i])
                    i++
                }
            }
            // Markdown link [label](url) -> render label styled without external navigation
            raw[i] == '[' -> {
                val closeBracket = raw.indexOf(']', i + 1)
                if (closeBracket > i + 1 && closeBracket + 1 < len && raw[closeBracket + 1] == '(') {
                    val closeParen = raw.indexOf(')', closeBracket + 2)
                    if (closeParen > closeBracket + 2) {
                        withStyle(link) {
                            append(raw.substring(i + 1, closeBracket))
                        }
                        i = closeParen + 1
                        continue
                    }
                }
                append(raw[i])
                i++
            }
            else -> {
                append(raw[i])
                i++
            }
        }
    }
}

// endregion

@Composable
private fun rememberInline(text: String): AnnotatedString {
    val scheme = MaterialTheme.colorScheme
    val link = herdallColors.link
    return remember(text, scheme, link) {
        buildInlineMarkdown(
            raw = text,
            code = SpanStyle(fontFamily = FontFamily.Monospace, background = scheme.surfaceContainerHighest),
            link = SpanStyle(color = link),
        )
    }
}

@Composable
private fun Inline(text: String, style: TextStyle, modifier: Modifier = Modifier, color: Color = Color.Unspecified) {
    Text(rememberInline(text), style = style, color = color, modifier = modifier)
}

/** Text an agent wrote, as selectable Markdown. Links are shown but never opened. */
@Composable
fun MarkdownText(source: String, modifier: Modifier = Modifier) {
    // Parsed once per text: the screens around it redraw every second for their countdown.
    val blocks = remember(source) { MarkdownBlockParser.parse(source) }
    val body = MaterialTheme.typography.bodyLarge
    SelectionContainer(modifier) {
        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            blocks.forEach { block ->
                when (block) {
                    is MarkdownBlock.Heading -> Inline(
                        block.text,
                        if (block.level <= 2) MaterialTheme.typography.titleLarge else MaterialTheme.typography.titleMedium,
                        Modifier.semantics { heading() },
                    )
                    is MarkdownBlock.Paragraph ->
                        if (block.text.startsWith("|")) CodeBox(block.text) else Inline(block.text, body)
                    is MarkdownBlock.BulletList -> Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        block.items.forEach { ListLine("\u2022", it, body) }
                    }
                    is MarkdownBlock.NumberedList -> Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        block.items.forEach { (number, text) -> ListLine("$number.", text, body) }
                    }
                    is MarkdownBlock.Blockquote -> Row(
                        Modifier.height(IntrinsicSize.Min),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Box(
                            Modifier
                                .width(3.dp)
                                .fillMaxHeight()
                                .background(MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(2.dp)),
                        )
                        Column(Modifier.weight(1f)) {
                            block.lines.forEach {
                                Inline(it, body, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }
                    }
                    MarkdownBlock.HorizontalRule -> HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                    is MarkdownBlock.CodeBlock -> CodeBox(block.code)
                }
            }
        }
    }
}

@Composable
private fun ListLine(marker: String, text: String, style: TextStyle) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(marker, style = style, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Inline(text, style, Modifier.weight(1f))
    }
}

/** A command or a piece of code. Long commands wrap so nothing of a request is hidden. */
@Composable
fun CodeBox(code: String, modifier: Modifier = Modifier, wrap: Boolean = false) {
    Surface(modifier.fillMaxWidth(), shape = RoundedCornerShape(16.dp), color = herdallColors.card) {
        Text(
            text = code,
            style = CodeTextStyle,
            color = MaterialTheme.colorScheme.onSurface,
            softWrap = wrap,
            modifier = Modifier
                .then(if (wrap) Modifier else Modifier.horizontalScroll(rememberScrollState()))
                .padding(16.dp),
        )
    }
}
