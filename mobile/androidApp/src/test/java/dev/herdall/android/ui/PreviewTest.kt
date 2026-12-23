package dev.herdall.android.ui

import dev.herdall.android.ui.inbox.Reach
import dev.herdall.android.ui.inbox.reachOf
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import dev.herdall.android.ui.preview.HtmlViewportMode
import dev.herdall.android.ui.preview.ImageFrame
import dev.herdall.android.ui.preview.ImageZoom
import dev.herdall.android.ui.preview.PreviewTab
import dev.herdall.android.ui.preview.SandboxedHtmlSanitizer
import dev.herdall.android.ui.preview.imageSampleSize
import dev.herdall.android.ui.preview.previewTabs
import dev.herdall.shared.model.ConnectionState
import dev.herdall.shared.model.FilePreviewResponse
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class PreviewTest {
    private fun file(name: String, vararg modes: String) = FilePreviewResponse(
        ok = true, path = name, displayName = name, availableModes = modes.toList(), activeMode = modes.first(),
    )

    @Test
    fun tabsFollowWhatTheComputerCanServe() {
        assertEquals(
            listOf(PreviewTab.PAGE, PreviewTab.DIFF, PreviewTab.SOURCE),
            previewTabs(file("README.md", "content", "diff")),
        )
        assertEquals(listOf(PreviewTab.DIFF, PreviewTab.SOURCE), previewTabs(file("main.rs", "diff", "content")))
        assertEquals(listOf(PreviewTab.DIFF), previewTabs(file("page.html", "diff")))
        assertEquals(emptyList(), previewTabs(FilePreviewResponse(ok = false, path = "x")))
    }

    @Test
    fun aHugeImageIsDecodedToAboutTwoScreens() {
        val screen = 1080L * 2400
        assertEquals(1, imageSampleSize(480, 270, screen))
        assertEquals(1, imageSampleSize(2160, 2400, screen))
        assertEquals(2, imageSampleSize(4000, 3000, screen))
        assertEquals(2, imageSampleSize(1080, 10_000, screen), "a long screenshot stays readable")
        assertEquals(8, imageSampleSize(10_000, 10_000, screen))
        assertEquals(8, imageSampleSize(65_535, 100, screen), "no side is too long to draw")
    }

    @Test
    fun zoomKeepsThePointUnderTheFingerAndTheImageOnTheScreen() {
        val frame = ImageFrame(Size(480f, 270f), Size(1000f, 2000f), density = 3f)
        assertEquals(1000f, frame.fitted.width, 0.01f)
        assertEquals(562.5f, frame.fitted.height, 0.01f)
        val finger = Offset(300f, 1000f)
        val close = ImageZoom().moved(2f, finger, Offset.Zero, frame)
        assertEquals(2f, close.scale)
        assertEquals(200f, close.offset.x, 0.01f)
        // Dragging stops at the edge, and pinching out ends with the whole image in the middle.
        assertEquals(500f, close.moved(1f, finger, Offset(9_000f, 9_000f), frame).offset.x, 0.01f)
        val whole = close.moved(0.01f, finger, Offset(40f, 40f), frame)
        assertEquals(1f, whole.scale)
        assertEquals(0f, whole.offset.getDistance(), 0.01f)
        assertEquals(frame.max, close.moved(1_000f, finger, Offset.Zero, frame).scale)
    }

    @Test
    fun aSmallIconIsNotBlownUpUntilItIsTapped() {
        val frame = ImageFrame(Size(32f, 32f), Size(1000f, 2000f), density = 3f)
        assertEquals(96f, frame.fitted.width, 0.01f)
        assertEquals(1000f / 96f, frame.close, 0.01f)
    }

    @Test
    fun aPageCannotBringItsOwnPolicyOrReachTheNetwork() {
        val html = """<html><head><meta http-equiv="Content-Security-Policy" content="default-src *"><base href="https://example.com/"></head><body>Hi</body></html>"""
        val safe = SandboxedHtmlSanitizer.prepareHtml(html, jsEnabled = false, viewport = HtmlViewportMode.MOBILE)
        assertFalse("default-src *" in safe)
        assertFalse("<base" in safe)
        assertTrue("default-src 'none'" in safe)
        assertFalse("script-src" in safe)
        val withScripts = SandboxedHtmlSanitizer.prepareHtml(html, jsEnabled = true, viewport = HtmlViewportMode.MOBILE)
        assertTrue("script-src 'unsafe-inline'" in withScripts)
        assertTrue("connect-src 'none'" in withScripts)
    }

    @Test
    fun aPolicyInsideAScriptIsNotMistakenForTheHead() {
        val safe = SandboxedHtmlSanitizer.prepareHtml(
            "<script>var a = '<head>'</script>", jsEnabled = true, viewport = HtmlViewportMode.MOBILE,
        )
        assertTrue(safe.trimStart().startsWith("<head>"))
        assertTrue(safe.indexOf("Content-Security-Policy") < safe.indexOf("<script>"))
    }

    @Test
    fun shortGapsAreConnectingAndLongOnesOffline() {
        assertEquals(Reach.CONNECTING, reachOf(ConnectionState.Reconnecting(1, null), isPaired = true, isDemo = false))
        assertEquals(Reach.OFFLINE, reachOf(ConnectionState.Reconnecting(5, null), isPaired = true, isDemo = false))
        assertEquals(Reach.OFFLINE, reachOf(ConnectionState.HostOffline("studio-mac"), isPaired = true, isDemo = false))
        assertEquals(Reach.UNPAIRED, reachOf(ConnectionState.Reconnecting(1, null), isPaired = false, isDemo = false))
        assertEquals(Reach.REVOKED, reachOf(ConnectionState.Revoked, isPaired = true, isDemo = false))
        assertEquals(Reach.ONLINE, reachOf(ConnectionState.Unpaired, isPaired = false, isDemo = true))
    }
}
