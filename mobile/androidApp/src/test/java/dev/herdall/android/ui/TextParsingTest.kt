package dev.herdall.android.ui

import androidx.compose.ui.text.SpanStyle
import dev.herdall.android.ui.common.DiffLineKind
import dev.herdall.android.ui.common.MarkdownBlock
import dev.herdall.android.ui.common.MarkdownBlockParser
import dev.herdall.android.ui.common.buildInlineMarkdown
import dev.herdall.android.ui.common.parseDiffLines
import dev.herdall.android.ui.session.RuleKind
import dev.herdall.android.ui.session.parseRule
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class TextParsingTest {
    @Test
    fun diffLinesHaveASignAndNoFileHeader() {
        val lines = parseDiffLines(
            """
            --- a/src/login.ts
            +++ b/src/login.ts
            @@ -1,2 +1,2 @@
             const app = start()
            -const user = signIn()
            +const user = await signIn()
            \\ No newline at end of file
            """.trimIndent(),
        )
        assertEquals(1, lines.count { it.kind == DiffLineKind.ADDED })
        assertEquals("+ const user = await signIn()", lines.single { it.kind == DiffLineKind.ADDED }.text)
        assertEquals("\u2212 const user = signIn()", lines.single { it.kind == DiffLineKind.REMOVED }.text)
        assertTrue(lines.none { "a/src/login.ts" in it.text || "No newline" in it.text })
    }

    @Test
    fun aRemovedLineThatLooksLikeAHeaderStaysInTheDiff() {
        val lines = parseDiffLines("@@ -1 +1 @@\n--- old rule\n+++ new rule")
        assertEquals(1, lines.count { it.kind == DiffLineKind.REMOVED })
        assertEquals(1, lines.count { it.kind == DiffLineKind.ADDED })
    }

    @Test
    fun rulesNameTheirTarget() {
        assertEquals(RuleKind.COMMAND to "cargo test", parseRule("cargo test*"))
        assertEquals(RuleKind.FOLDER to "src/routes", parseRule("Edit src/routes/*"))
        assertEquals(RuleKind.FILE to "README.md", parseRule("Edit README.md"))
    }

    @Test
    fun markdownKeepsCodeAndLists() {
        val blocks = MarkdownBlockParser.parse("# Title\n\nText with `code`.\n\n- one\n- two\n\n```sh\nls -la\n```")
        assertEquals(MarkdownBlock.Heading(1, "Title"), blocks[0])
        assertEquals(MarkdownBlock.BulletList(listOf("one", "two")), blocks.filterIsInstance<MarkdownBlock.BulletList>().single())
        assertEquals("ls -la", blocks.filterIsInstance<MarkdownBlock.CodeBlock>().single().code.trim())
    }

    @Test
    fun linksInAgentTextAreShownButNeverOpen() {
        val web = buildInlineMarkdown("See [the page](https://example.com).", SpanStyle(), SpanStyle())
        assertEquals("See the page.", web.text)
        assertTrue(web.getLinkAnnotations(0, web.length).isEmpty())
        assertEquals("__init__.py and a*b", buildInlineMarkdown("`__init__.py` and a*b", SpanStyle(), SpanStyle()).text)
    }
}
