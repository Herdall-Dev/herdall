package dev.herdall.android.ui.preview

import android.annotation.SuppressLint
import android.os.Message
import android.view.ViewGroup
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.background
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.viewinterop.AndroidView
import java.io.ByteArrayInputStream
import android.graphics.Color as AndroidColor

/** The page width an HTML file is laid out for. */
internal enum class HtmlViewportMode(
    val metaContent: String,
) {
    MOBILE("width=device-width, initial-scale=1.0"),
    DESKTOP("width=1024, initial-scale=0.38"),
}

internal object SandboxedHtmlSanitizer {
    private val cspMetaRegex = Regex(
        """<meta\b[^>]*\bhttp-equiv\s*=\s*(?:"[^"]*content-security-policy[^"]*"|'[^']*content-security-policy[^']*'|content-security-policy\b)[^>]*>""",
        setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL),
    )
    private val baseTagRegex = Regex(
        """<base\b[^>]*>""",
        setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL),
    )
    private val viewportMetaRegex = Regex(
        """<meta\b[^>]*\bname\s*=\s*(?:"viewport"|'viewport'|viewport\b)[^>]*>""",
        setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL),
    )
    // Anchored at document start (\A): matches leading whitespace/BOM, comments, optional <!DOCTYPE>,
    // and optional <html>, followed by an optional real <head> tag. Prevents `<head>` inside
    // `<script>`, `<style>`, or attribute values from hijacking CSP injection.
    private val prologueRegex = Regex(
        """\A(?:[\s\uFEFF]|<!--[\s\S]*?-->)*(?:<!DOCTYPE\b[^>]*>(?:[\s]|<!--[\s\S]*?-->)*)?(?:<html\b[^>]*>(?:[\s]|<!--[\s\S]*?-->)*)?(<head\b[^>]*>)?""",
        setOf(RegexOption.IGNORE_CASE),
    )

    fun prepareHtml(
        rawHtml: String,
        jsEnabled: Boolean,
        viewport: HtmlViewportMode,
    ): String {
        var cleaned = cspMetaRegex.replace(rawHtml, "")
        cleaned = baseTagRegex.replace(cleaned, "")
        cleaned = viewportMetaRegex.replace(cleaned, "")

        val cspDirective = if (jsEnabled) {
            "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'"
        } else {
            "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'"
        }

        val injectedTags = buildString {
            append("""<meta http-equiv="Content-Security-Policy" content="$cspDirective">""")
            append('\n')
            append("""<meta name="viewport" content="${viewport.metaContent}">""")
        }

        val prologueMatch = prologueRegex.find(cleaned)
        val headGroup = prologueMatch?.groups?.get(1)
        if (headGroup != null) {
            val insertAt = headGroup.range.last + 1
            return cleaned.substring(0, insertAt) + "\n" + injectedTags + "\n" + cleaned.substring(insertAt)
        }

        val headBlock = "<head>\n$injectedTags\n</head>"
        val insertAt = if (prologueMatch != null) prologueMatch.range.last + 1 else 0
        return if (insertAt == 0) {
            "$headBlock\n$cleaned"
        } else {
            cleaned.substring(0, insertAt) + "\n" + headBlock + "\n" + cleaned.substring(insertAt)
        }
    }
}

private data class HtmlLoadKey(
    val rawHtml: String,
    val jsEnabled: Boolean,
    val viewportMode: HtmlViewportMode,
    val reloadNonce: Int,
)

@Composable
internal fun SandboxedHtmlWebView(
    rawHtml: String,
    jsEnabled: Boolean,
    viewportMode: HtmlViewportMode,
    reloadNonce: Int,
    onBlockedNavigation: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var lastLoadKey by remember { mutableStateOf<HtmlLoadKey?>(null) }
    val latestBlockedCallback = remember { mutableStateOf(onBlockedNavigation) }
    latestBlockedCallback.value = onBlockedNavigation

    AndroidView(
        modifier = modifier.background(Color.White),
        factory = { ctx ->
            WebView(ctx).apply {
                setBackgroundColor(AndroidColor.WHITE)
                applySandboxedSettings(jsEnabled = jsEnabled, viewportMode = viewportMode)

                webViewClient = object : WebViewClient() {
                    override fun shouldInterceptRequest(
                        view: WebView?,
                        request: WebResourceRequest?,
                    ): WebResourceResponse? {
                        // Newer WebViews ask about the document from `loadDataWithBaseURL` too, as a
                        // data: URL in the main frame. It is the text we just passed in; everything
                        // else stays blocked, and pages cannot navigate to data: URLs themselves.
                        if (request?.isForMainFrame == true && request.url.scheme == "data") return null
                        return WebResourceResponse(
                            "text/plain",
                            "utf-8",
                            403,
                            "Blocked",
                            emptyMap(),
                            ByteArrayInputStream(ByteArray(0)),
                        )
                    }

                    override fun shouldOverrideUrlLoading(
                        view: WebView?,
                        request: WebResourceRequest?,
                    ): Boolean {
                        latestBlockedCallback.value()
                        return true
                    }
                }

                webChromeClient = object : WebChromeClient() {
                    override fun onJsAlert(
                        view: WebView?,
                        url: String?,
                        message: String?,
                        result: JsResult?,
                    ): Boolean {
                        result?.cancel()
                        return true
                    }

                    override fun onJsConfirm(
                        view: WebView?,
                        url: String?,
                        message: String?,
                        result: JsResult?,
                    ): Boolean {
                        result?.cancel()
                        return true
                    }

                    override fun onJsPrompt(
                        view: WebView?,
                        url: String?,
                        message: String?,
                        defaultValue: String?,
                        result: JsPromptResult?,
                    ): Boolean {
                        result?.cancel()
                        return true
                    }

                    override fun onCreateWindow(
                        view: WebView?,
                        isDialog: Boolean,
                        isUserGesture: Boolean,
                        resultMsg: Message?,
                    ): Boolean {
                        latestBlockedCallback.value()
                        return false
                    }
                }
            }
        },
        update = { webView ->
            val nextKey = HtmlLoadKey(
                rawHtml = rawHtml,
                jsEnabled = jsEnabled,
                viewportMode = viewportMode,
                reloadNonce = reloadNonce,
            )
            if (lastLoadKey != nextKey) {
                lastLoadKey = nextKey
                webView.applySandboxedSettings(jsEnabled = jsEnabled, viewportMode = viewportMode)
                webView.stopLoading()
                val sanitizedHtml = SandboxedHtmlSanitizer.prepareHtml(
                    rawHtml = rawHtml,
                    jsEnabled = jsEnabled,
                    viewport = viewportMode,
                )
                webView.loadDataWithBaseURL(null, sanitizedHtml, "text/html", "utf-8", null)
            }
        },
        onRelease = { webView ->
            webView.stopLoading()
            webView.loadUrl("about:blank")
            webView.webViewClient = WebViewClient()
            webView.webChromeClient = null
            (webView.parent as? ViewGroup)?.removeView(webView)
            webView.removeAllViews()
            webView.destroy()
        },
    )
}

// JavaScript is OFF by default (`jsEnabled = false`) and requires an explicit user opt-in toggle.
// Even when enabled, the WebView enforces `blockNetworkLoads = true`, HTTP 403 for everything but
// the document itself in `shouldInterceptRequest`, no `addJavascriptInterface` bridges, and a strict inline-only CSP.
@SuppressLint("SetJavaScriptEnabled")
@Suppress("DEPRECATION")
private fun WebView.applySandboxedSettings(
    jsEnabled: Boolean,
    viewportMode: HtmlViewportMode,
) {
    settings.javaScriptEnabled = jsEnabled
    settings.blockNetworkLoads = true
    settings.domStorageEnabled = false
    settings.allowFileAccess = false
    settings.allowContentAccess = false
    settings.setGeolocationEnabled(false)
    settings.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
    settings.javaScriptCanOpenWindowsAutomatically = false
    settings.setSupportMultipleWindows(false)
    settings.cacheMode = WebSettings.LOAD_NO_CACHE
    settings.useWideViewPort = viewportMode == HtmlViewportMode.DESKTOP
    settings.loadWithOverviewMode = viewportMode == HtmlViewportMode.DESKTOP
    settings.builtInZoomControls = true
    settings.displayZoomControls = false
}
