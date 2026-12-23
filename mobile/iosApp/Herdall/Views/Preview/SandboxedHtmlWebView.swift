import SwiftUI
import WebKit

// A page from a session, offline: no network, no navigation, no dialogs, and no scripts unless the
// reader switches them on for this page.

enum HtmlViewportMode: String, Equatable {
    case mobile
    case desktop

    var metaContent: String {
        switch self {
        case .mobile: return "width=device-width, initial-scale=1.0"
        case .desktop: return "width=1024, initial-scale=0.38"
        }
    }
}

private enum SandboxedHtmlSanitizer {
    static let blockNetworkRuleListId = "dev.herdall.ios.filepreview.blockNetwork.v1"
    static let blockNetworkRuleListJson = """
    [
      {
        "trigger": { "url-filter": "^https?://.*" },
        "action": { "type": "block" }
      },
      {
        "trigger": { "url-filter": "^wss?://.*" },
        "action": { "type": "block" }
      }
    ]
    """

    static func prepareHtml(_ rawHtml: String, jsEnabled: Bool, viewport: HtmlViewportMode) -> String {
        var cleaned = rawHtml
        // Strip any untrusted Content-Security-Policy meta tags (case-insensitive)
        cleaned = stripRegex(
            #"<meta\b[^>]*\bhttp-equiv\s*=\s*(?:"[^"]*content-security-policy[^"]*"|'[^']*content-security-policy[^']*'|content-security-policy\b)[^>]*>"#,
            from: cleaned
        )
        // Strip any <base ...> tags (case-insensitive)
        cleaned = stripRegex(#"<base\b[^>]*>"#, from: cleaned)
        // Strip existing viewport meta tags so our Mobile 1:1 / Fit Desktop toggle is authoritative
        cleaned = stripRegex(
            #"<meta\b[^>]*\bname\s*=\s*(?:"viewport"|'viewport'|viewport\b)[^>]*>"#,
            from: cleaned
        )

        let cspDirective: String
        if jsEnabled {
            cspDirective = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'"
        } else {
            cspDirective = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'"
        }

        let injectedTags = """
        <meta http-equiv="Content-Security-Policy" content="\(cspDirective)">
        <meta name="viewport" content="\(viewport.metaContent)">
        """

        // Skip HTML comments so an attacker cannot hide a decoy `<!-- <head> -->` before the real `<head>`.
        if let headRegex = try? NSRegularExpression(
            pattern: #"<!--[\s\S]*?-->|(<head\b[^>]*>)"#,
            options: [.caseInsensitive]
        ) {
            let fullRange = NSRange(cleaned.startIndex..., in: cleaned)
            for match in headRegex.matches(in: cleaned, range: fullRange) {
                let captureRange = match.range(at: 1)
                if captureRange.location != NSNotFound,
                   captureRange.length > 0,
                   let range = Range(captureRange, in: cleaned) {
                    var result = cleaned
                    result.insert(contentsOf: "\n" + injectedTags + "\n", at: range.upperBound)
                    return result
                }
            }
        }

        let headBlock = "<head>\n" + injectedTags + "\n</head>"
        if let doctypeRegex = try? NSRegularExpression(
            pattern: #"<!--[\s\S]*?-->|(<!DOCTYPE\b[^>]*>)"#,
            options: [.caseInsensitive]
        ) {
            let fullRange = NSRange(cleaned.startIndex..., in: cleaned)
            for match in doctypeRegex.matches(in: cleaned, range: fullRange) {
                let captureRange = match.range(at: 1)
                if captureRange.location != NSNotFound,
                   captureRange.length > 0,
                   let range = Range(captureRange, in: cleaned) {
                    var result = cleaned
                    result.insert(contentsOf: "\n" + headBlock + "\n", at: range.upperBound)
                    return result
                }
            }
        }

        return headBlock + "\n" + cleaned
    }

    private static func stripRegex(_ pattern: String, from input: String) -> String {
        guard let regex = try? NSRegularExpression(pattern: pattern, options: [.caseInsensitive, .dotMatchesLineSeparators]) else {
            return input
        }
        let range = NSRange(input.startIndex..., in: input)
        return regex.stringByReplacingMatches(in: input, options: [], range: range, withTemplate: "")
    }
}

struct SandboxedHtmlWebView: UIViewRepresentable {
    let rawHtml: String
    let jsEnabled: Bool
    let viewportMode: HtmlViewportMode
    let reloadNonce: Int
    let onBlockedNavigation: () -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(onBlockedNavigation: onBlockedNavigation)
    }

    func makeUIView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.defaultWebpagePreferences.allowsContentJavaScript = jsEnabled
        config.preferences.javaScriptCanOpenWindowsAutomatically = false
        config.allowsInlineMediaPlayback = false

        let webView = WKWebView(frame: .zero, configuration: config)
        webView.navigationDelegate = context.coordinator
        webView.uiDelegate = context.coordinator
        webView.isOpaque = true
        webView.backgroundColor = .white
        webView.scrollView.backgroundColor = .white
        return webView
    }

    struct LoadKey: Equatable {
        let rawHtml: String
        let jsEnabled: Bool
        let viewportMode: HtmlViewportMode
        let reloadNonce: Int
    }

    func updateUIView(_ webView: WKWebView, context: Context) {
        context.coordinator.onBlockedNavigation = onBlockedNavigation
        let key = LoadKey(
            rawHtml: rawHtml,
            jsEnabled: jsEnabled,
            viewportMode: viewportMode,
            reloadNonce: reloadNonce
        )
        guard context.coordinator.lastLoadKey != key else { return }
        context.coordinator.lastLoadKey = key

        let sanitized = SandboxedHtmlSanitizer.prepareHtml(
            rawHtml,
            jsEnabled: jsEnabled,
            viewport: viewportMode
        )
        context.coordinator.loadSandboxedHtml(sanitized, in: webView)
    }

    @MainActor
    final class Coordinator: NSObject, WKNavigationDelegate, WKUIDelegate {
        var onBlockedNavigation: () -> Void
        var lastLoadKey: LoadKey? = nil
        private var awaitingInitialLoad: Bool = false
        private var loadGeneration: Int = 0

        init(onBlockedNavigation: @escaping () -> Void) {
            self.onBlockedNavigation = onBlockedNavigation
        }

        func loadSandboxedHtml(_ sanitizedHtml: String, in webView: WKWebView) {
            loadGeneration += 1
            let expectedGeneration = loadGeneration

            webView.stopLoading()
            awaitingInitialLoad = false
            webView.configuration.userContentController.removeAllContentRuleLists()

            WKContentRuleListStore.default().compileContentRuleList(
                forIdentifier: SandboxedHtmlSanitizer.blockNetworkRuleListId,
                encodedContentRuleList: SandboxedHtmlSanitizer.blockNetworkRuleListJson
            ) { [weak self, weak webView] ruleList, _ in
                Task { @MainActor in
                    guard let self, let webView, self.loadGeneration == expectedGeneration else { return }
                    if let ruleList {
                        webView.configuration.userContentController.add(ruleList)
                    }
                    self.awaitingInitialLoad = true
                    webView.loadHTMLString(sanitizedHtml, baseURL: nil)
                }
            }
        }

        // MARK: - WKNavigationDelegate

        func webView(
            _ webView: WKWebView,
            decidePolicyFor navigationAction: WKNavigationAction,
            decisionHandler: @escaping @MainActor (WKNavigationActionPolicy) -> Void
        ) {
            let urlString = navigationAction.request.url?.absoluteString
            if awaitingInitialLoad &&
                navigationAction.targetFrame?.isMainFrame == true &&
                navigationAction.navigationType == .other &&
                (urlString == "about:blank" || urlString == nil) {
                awaitingInitialLoad = false
                decisionHandler(.allow)
                return
            }
            decisionHandler(.cancel)
            onBlockedNavigation()
        }

        // MARK: - WKUIDelegate (Deny all dialogs & popups)

        func webView(
            _ webView: WKWebView,
            runJavaScriptAlertPanelWithMessage message: String,
            initiatedByFrame frame: WKFrameInfo,
            completionHandler: @escaping @MainActor () -> Void
        ) {
            completionHandler()
        }

        func webView(
            _ webView: WKWebView,
            runJavaScriptConfirmPanelWithMessage message: String,
            initiatedByFrame frame: WKFrameInfo,
            completionHandler: @escaping @MainActor (Bool) -> Void
        ) {
            completionHandler(false)
        }

        func webView(
            _ webView: WKWebView,
            runJavaScriptTextInputPanelWithPrompt prompt: String,
            defaultText: String?,
            initiatedByFrame frame: WKFrameInfo,
            completionHandler: @escaping @MainActor (String?) -> Void
        ) {
            completionHandler(nil)
        }

        func webView(
            _ webView: WKWebView,
            createWebViewWith configuration: WKWebViewConfiguration,
            for navigationAction: WKNavigationAction,
            windowFeatures: WKWindowFeatures
        ) -> WKWebView? {
            onBlockedNavigation()
            return nil
        }
    }
}
