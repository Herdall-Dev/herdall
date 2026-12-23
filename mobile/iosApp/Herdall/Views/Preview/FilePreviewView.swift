import HerdallShared
import SwiftUI

/// One file of a session: the page, the change, the source or the picture. Read only, and loaded each time.
struct FilePreviewView: View {
    let sessionKey: String
    let path: String

    @Environment(HerdallAppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var response: FilePreviewResponse?
    @State private var picture: Picture?
    /// The computer sent an image that this phone cannot decode.
    @State private var isDamaged = false
    @State private var tab: Tab?
    /// Of the file itself; the change is always sent as "diff".
    @State private var language: String?
    @State private var attempt = 0
    @State private var wraps = false
    @State private var isWide = false
    /// A page starts without scripts every time it is opened.
    @State private var runsScripts = false
    @State private var reloads = 0

    private enum Tab: Hashable {
        case page, changes, source

        var title: String {
            switch self {
            case .page: L10n.previewPage
            case .changes: L10n.previewChanges
            case .source: L10n.previewSource
            }
        }
    }

    private struct Request: Equatable {
        let mode: String
        let attempt: Int
    }

    private var name: String {
        let sent = response?.displayName ?? ""
        return sent.isEmpty ? HerdallModelsKt.classifyTouchedPath(raw: path).fileName : sent
    }

    private var isHtml: Bool { isKind(["html", "htm"], language: "html") }
    private var isMarkdown: Bool { isKind(["md", "markdown", "mdx"], language: "markdown") }

    private var mode: String {
        switch tab {
        case nil: "auto"
        case .changes: "diff"
        case .page, .source: "content"
        }
    }

    /// The text that belongs to the selected tab, once it is there.
    private var text: String? {
        guard let response, response.ok, picture == nil else { return nil }
        guard tab == nil || response.activeMode.lowercased() == mode else { return nil }
        return response.content ?? ""
    }

    /// The views the computer can serve for this file.
    private var tabs: [Tab] {
        guard let response, response.ok, picture == nil else { return [] }
        let modes = Set((response.availableModes + [response.activeMode]).map { $0.lowercased() })
        var result: [Tab] = []
        if isHtml || isMarkdown, modes.contains("content") { result.append(.page) }
        if modes.contains("diff") { result.append(.changes) }
        if modes.contains("content") { result.append(.source) }
        return result
    }

    var body: some View {
        content
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .topBar { header }
            // Over a picture, which would move if the bar took room from it.
            .floatingBar(legacyBackground: .clear) { if picture == nil { ToastArea().padding(.bottom, 8) } }
            .overlay(alignment: .bottom) { if picture != nil { ToastArea().padding(.bottom, 8) } }
            .background(Color(tab == .page && isMarkdown ? .systemGroupedBackground : .systemBackground))
            .navigationTitle(name)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { tools }
            .task(id: Request(mode: mode, attempt: attempt)) { await load() }
    }

    // MARK: - Bars

    /// The folder, and how large a picture is.
    private var place: String {
        [HerdallModelsKt.classifyTouchedPath(raw: path).directory, picture?.dimensions]
            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " \u{00B7} ")
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 8) {
            if !place.isEmpty {
                Text(place)
                    .lineLimit(typeSize.isAccessibilitySize ? 3 : 1)
                    .truncationMode(.head)
                    .padding(.horizontal, 4)
            }
            if tabs.count > 1 {
                Picker(L10n.previewView, selection: $tab) {
                    ForEach(tabs, id: \.self) { Text($0.title).tag(Optional($0)) }
                }
                .pickerStyle(.segmented)
            }
            if response?.ok == true, response?.truncated == true {
                Text(L10n.previewTruncated).fixedSize(horizontal: false, vertical: true).padding(.horizontal, 4)
            }
        }
        .font(.footnote)
        .foregroundStyle(Color.quietText)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal)
        .padding(.bottom, 8)
    }

    @ToolbarContentBuilder
    private var tools: some ToolbarContent {
        if let picture {
            ToolbarItem(placement: .topBarTrailing) {
                Button(L10n.previewCopy, systemImage: "doc.on.doc") {
                    picture.copy()
                    HerdallHaptics.tick()
                    model.confirm(L10n.detailCopied)
                }
            }
        }
        if let text, !text.isEmpty {
            ToolbarItemGroup(placement: .topBarTrailing) {
                Button(L10n.previewCopy, systemImage: "doc.on.doc") {
                    UIPasteboard.general.string = text
                    HerdallHaptics.tick()
                    model.confirm(L10n.detailCopied)
                }
                if tab != .page {
                    Menu(L10n.menuMore, systemImage: "ellipsis") {
                        Toggle(L10n.previewWrap, systemImage: "text.append", isOn: $wraps)
                    }
                } else if isHtml {
                    Menu(L10n.menuMore, systemImage: "ellipsis") {
                        Button(L10n.previewReload, systemImage: "arrow.clockwise") { reloads += 1 }
                        Toggle(L10n.previewWide, systemImage: "desktopcomputer", isOn: $isWide)
                        Toggle(L10n.previewScripts, systemImage: "curlybraces", isOn: $runsScripts)
                    }
                }
            }
        }
    }

    // MARK: - Content

    @ViewBuilder
    private var content: some View {
        if isDamaged {
            problem(PreviewImageError.shared.DAMAGED)
        } else if let response, !response.ok {
            problem(response.errorCode?.lowercased())
        } else if let picture {
            PictureView(picture: picture, name: name)
        } else if let text {
            if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                ContentUnavailableView(
                    tab == .changes ? L10n.previewNoChanges : L10n.previewEmpty, systemImage: "doc"
                )
            } else if tab == .page, isHtml {
                SandboxedHtmlWebView(
                    rawHtml: text, jsEnabled: runsScripts, viewportMode: isWide ? .desktop : .mobile,
                    reloadNonce: reloads
                ) {
                    if model.confirmation == nil { model.confirm(L10n.previewLinkBlocked, symbol: "hand.raised") }
                }
                // The script switch is part of the web view's configuration, so it needs a new one.
                .id(runsScripts)
            } else if tab == .page {
                ScrollView {
                    OutcomeText(markdown: text)
                        .padding(.horizontal, 20)
                        .padding(.vertical, 8)
                        .frame(maxWidth: 720)
                        .frame(maxWidth: .infinity)
                }
            } else if tab == .changes {
                ScrollView { DiffLines(text: text, wraps: wraps).padding(.vertical, 8) }
            } else {
                source(text)
            }
        } else {
            ProgressView().accessibilityLabel(L10n.detailLoading)
        }
    }

    private func source(_ text: String) -> some View {
        let wrapped = wraps || typeSize.isAccessibilitySize
        let code = Text(verbatim: text)
            .font(.footnote.monospaced())
            .lineSpacing(3)
            .textSelection(.enabled)
            .fixedSize(horizontal: !wrapped, vertical: true)
            .padding(.horizontal)
            .padding(.vertical, 8)
        return ScrollView {
            if wrapped {
                code.frame(maxWidth: .infinity, alignment: .leading)
            } else {
                ScrollView(.horizontal) { code }.scrollBounceBehavior(.basedOnSize, axes: .horizontal)
            }
        }
    }

    private func problem(_ code: String?) -> some View {
        let shown = Problem(code)
        return ContentUnavailableView {
            Label(shown.title, systemImage: shown.symbol)
        } description: {
            Text(shown.text)
        } actions: {
            if shown.canRetry {
                Button(L10n.commonRetry) {
                    response = nil
                    attempt += 1
                }
                .buttonStyle(.bordered)
            }
        }
    }

    private struct Problem {
        let title: String
        let text: String
        let symbol: String
        var canRetry = false

        init(_ code: String?) {
            switch code {
            case "disabled": (title, text, symbol) = (L10n.previewOffTitle, L10n.detailPreviewOff, "eye.slash")
            case "tcc_blocked": (title, text, symbol) = (L10n.previewFolderTitle, L10n.previewFolderText, "lock")
            case "blocked_sensitive": (title, text, symbol) = (L10n.previewSecretTitle, L10n.previewSecretText, "key")
            case "binary_file": (title, text, symbol) = (L10n.previewBinaryTitle, L10n.previewBinaryText, "doc")
            case "not_allowlisted": (title, text, symbol) = (L10n.previewScopeTitle, L10n.previewScopeText, "lock.doc")
            case "not_found":
                (title, text, symbol) = (L10n.previewMissingTitle, L10n.previewMissingText, "questionmark.folder")
            case "unsupported_daemon":
                (title, text, symbol) = (L10n.previewUpdateTitle, L10n.previewUpdateText, "arrow.down.circle")
            case "image_too_large":
                (title, text, symbol) = (L10n.previewLargeTitle, L10n.previewLargeText, "photo")
            case PreviewImageError.shared.TOO_MANY_PIXELS:
                (title, text, symbol) = (L10n.previewLargeTitle, L10n.previewPixelsText, "photo")
            case PreviewImageError.shared.DAMAGED:
                (title, text, symbol) = (L10n.previewDamagedTitle, L10n.previewDamagedText, "photo.badge.exclamationmark")
            case "session_not_found": (title, text, symbol) = (L10n.requestGone, "", "tray")
            case "device_revoked":
                (title, text, symbol) = (L10n.agentsRevokedTitle, L10n.agentsRevokedText, "iphone.slash")
            case "permission_denied":
                (title, text, symbol) = (L10n.previewUnreadableTitle, L10n.previewBinaryText, "lock.doc")
            case "io_error":
                (title, text, symbol) = (L10n.previewUnreadableTitle, L10n.previewBinaryText, "doc")
                canRetry = true
            case "file_changed":
                (title, text, symbol) = (L10n.previewChangedTitle, L10n.previewChangedText, "arrow.triangle.2.circlepath")
                canRetry = true
            case "too_many_requests":
                (title, text, symbol) = (L10n.previewBusyTitle, L10n.previewBusyText, "clock")
                canRetry = true
            case "timeout":
                (title, text, symbol) = (L10n.previewTimeoutTitle, L10n.previewTimeoutText, "clock")
                canRetry = true
            default:
                (title, text, symbol) = (L10n.previewOfflineTitle, L10n.previewOfflineText, "wifi.slash")
                canRetry = true
            }
        }
    }

    // MARK: - Loading

    private func load() async {
        if let response, response.ok, response.activeMode.lowercased() == mode { return }
        let loaded = await model.fetchFilePreview(sessionKey: sessionKey, path: path, mode: mode)
        guard !Task.isCancelled else { return }
        if let image = loaded.image {
            let decoded = await Picture.decode(image)
            guard !Task.isCancelled else { return }
            picture = decoded
            isDamaged = decoded == nil
            response = loaded.response
            return
        }
        let result = loaded.response
        response = result
        if result.activeMode.lowercased() == "content" { language = result.language?.lowercased() }
        guard tab == nil, result.ok else { return }
        tab = if result.activeMode.lowercased() == "diff" {
            .changes
        } else if isHtml || isMarkdown {
            .page
        } else {
            .source
        }
    }

    private func isKind(_ extensions: [String], language: String) -> Bool {
        let ending = (name as NSString).pathExtension.lowercased()
        return extensions.contains(ending) || self.language == language
    }
}
