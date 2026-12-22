import HerdallShared
import SwiftUI
import UIKit
import WebKit

struct FilePreviewTarget: Identifiable, Equatable, Hashable {
    let rawPath: String
    var id: String { rawPath }
}

private enum PreviewDisplayTab: String, Equatable, Identifiable {
    case preview
    case diff
    case source

    var id: String { rawValue }

    var label: String {
        switch self {
        case .preview: return "Preview"
        case .diff: return "Diff"
        case .source: return "Source"
        }
    }
}

private enum HtmlViewportMode: String, Equatable {
    case mobile
    case desktop

    var label: String {
        switch self {
        case .mobile: return "Mobile 1:1"
        case .desktop: return "Fit Desktop"
        }
    }

    var metaContent: String {
        switch self {
        case .mobile: return "width=device-width, initial-scale=1.0"
        case .desktop: return "width=1024, initial-scale=0.38"
        }
    }
}

struct FilePreviewSheet: View {
    let sessionKey: String
    let rawPath: String
    var embeddedInNavigationStack: Bool = false
    let onFetch: (String, String) async -> FilePreviewResponse

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.dismiss) private var dismiss

    @State private var response: FilePreviewResponse? = nil
    @State private var isLoading: Bool = true
    @State private var activeTab: PreviewDisplayTab = .source
    @State private var preferSourceForRichFile: Bool = false
    @State private var lastRequestedMode: String = "auto"
    @State private var wrapLines: Bool = false

    @State private var copiedHeader: Bool = false
    @State private var jsEnabled: Bool = false
    @State private var htmlViewport: HtmlViewportMode = .mobile
    @State private var htmlReloadNonce: Int = 0
    @State private var blockedNavigationToast: String? = nil

    @State private var fetchTask: Task<Void, Never>? = nil
    @State private var copyFeedbackTask: Task<Void, Never>? = nil
    @State private var blockedToastTask: Task<Void, Never>? = nil

    private var classified: ClassifiedTouchedFile {
        HerdallModelsKt.classifyTouchedPath(raw: rawPath)
    }

    private var resolvedDisplayName: String {
        if let name = response?.displayName, !name.isEmpty {
            return name
        }
        return classified.fileName
    }

    private var fileExtension: String {
        (resolvedDisplayName as NSString).pathExtension.lowercased()
    }

    private var isMarkdownFile: Bool {
        if ["md", "markdown", "mdx"].contains(fileExtension) {
            return true
        }
        return response?.language?.lowercased() == "markdown"
    }

    private var isHtmlFile: Bool {
        if ["html", "htm"].contains(fileExtension) {
            return true
        }
        return response?.language?.lowercased() == "html"
    }

    private var isRichPreviewFile: Bool {
        isMarkdownFile || isHtmlFile
    }

    private var availableTabs: [PreviewDisplayTab] {
        guard let response, response.ok else { return [] }
        let modes = Set(response.availableModes.map { $0.lowercased() })
        let hasContent = modes.contains("content") || response.activeMode.lowercased() == "content"
        let hasDiff = modes.contains("diff") || response.activeMode.lowercased() == "diff"

        if isRichPreviewFile {
            var tabs: [PreviewDisplayTab] = []
            if hasContent { tabs.append(.preview) }
            if hasDiff { tabs.append(.diff) }
            if hasContent { tabs.append(.source) }
            return tabs
        } else {
            var tabs: [PreviewDisplayTab] = []
            if hasDiff { tabs.append(.diff) }
            if hasContent { tabs.append(.source) }
            return tabs
        }
    }

    var body: some View {
        let palette = HerdallPalette.forScheme(colorScheme)

        VStack(spacing: 0) {
            pinnedHeader(palette: palette)

            if availableTabs.count > 1 {
                modeSwitcherBar(tabs: availableTabs, palette: palette)
            }

            hairline(palette)

            if let response, response.ok, response.truncated {
                truncationBanner(palette: palette)
                hairline(palette)
            }

            contentBody(palette: palette)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .background(palette.canvas.ignoresSafeArea())
        .navigationBarTitleDisplayMode(.inline)
        .onAppear {
            startFetch(mode: "auto")
        }
        .onChange(of: "\(sessionKey)|\(rawPath)") { _, _ in
            response = nil
            activeTab = .source
            preferSourceForRichFile = false
            jsEnabled = false
            htmlViewport = .mobile
            blockedNavigationToast = nil
            lastRequestedMode = "auto"
            startFetch(mode: "auto")
        }
        .onDisappear {
            fetchTask?.cancel()
            copyFeedbackTask?.cancel()
            blockedToastTask?.cancel()
        }
    }

    // MARK: - Pinned Header

    private func pinnedHeader(palette: HerdallPalette) -> some View {
        let fileType = previewFileTypeVisual(fileName: resolvedDisplayName, palette: palette)
        let copyableText = response?.ok == true ? response?.content : nil
        let canCopy = !(copyableText?.isEmpty ?? true)

        return HStack(spacing: 10) {
            ZStack {
                // fixed-size glyph: decorative file-type mark centred in a fixed 32 pt tile.
                Image(systemName: fileType.icon)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundStyle(fileType.tint)
            }
            .frame(width: 32, height: 32)
            .background(
                fileType.isNeutral ? palette.surfaceElevated : fileType.tint.opacity(palette.pillTintOpacity),
                in: RoundedRectangle(cornerRadius: 8, style: .continuous)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .strokeBorder(
                        fileType.isNeutral ? palette.hairlineStrong : fileType.tint.opacity(0.28),
                        lineWidth: 1
                    )
            )
            .accessibilityHidden(true)

            VStack(alignment: .leading, spacing: 3) {
                Text(resolvedDisplayName)
                    .herdallText(.subheadline, weight: .semibold, design: .monospaced)
                    .foregroundStyle(palette.textPrimary)
                    .lineLimit(1)
                    .truncationMode(.middle)

                headerSubtitle(palette: palette)
            }
            .frame(maxWidth: .infinity, alignment: .leading)

            Button {
                guard let text = copyableText, !text.isEmpty else { return }
                HerdallHaptics.tick()
                UIPasteboard.general.string = text
                copiedHeader = true
                copyFeedbackTask?.cancel()
                copyFeedbackTask = Task { @MainActor in
                    try? await Task.sleep(nanoseconds: 1_500_000_000)
                    guard !Task.isCancelled else { return }
                    copiedHeader = false
                }
            } label: {
                HStack(spacing: 4) {
                    Image(systemName: copiedHeader ? "checkmark" : "doc.on.doc")
                        .herdallText(.bodySmall, weight: .semibold)
                    Text(copiedHeader ? "Copied" : "Copy")
                        .herdallText(.bodySmall, weight: .semibold)
                }
                .foregroundStyle(
                    copiedHeader ? palette.running : (canCopy ? palette.textPrimary : palette.textMuted)
                )
                .padding(.horizontal, 10)
                .frame(minHeight: 34)
                .background(
                    copiedHeader ? palette.running.opacity(palette.pillTintOpacity) : palette.surface,
                    in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .strokeBorder(
                            copiedHeader ? palette.running.opacity(0.38) : palette.hairlineStrong,
                            lineWidth: 1
                        )
                )
                .frame(minWidth: 44, minHeight: 44)
                .contentShape(Rectangle())
            }
            .buttonStyle(InstrumentPressStyle())
            .disabled(!canCopy)
            .accessibilityLabel(copiedHeader ? "Copied file content" : "Copy file content")
            .layoutPriority(1)

            if !embeddedInNavigationStack {
                Button {
                    HerdallHaptics.tick()
                    dismiss()
                } label: {
                    Text(L10n.commonDone)
                        .herdallText(.bodySmall, weight: .semibold)
                        .foregroundStyle(palette.antigravity)
                        .padding(.horizontal, 10)
                        .frame(minHeight: 34)
                        .background(
                            palette.antigravity.opacity(palette.pillTintOpacity),
                            in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(palette.antigravity.opacity(0.35), lineWidth: 1)
                        )
                        .frame(minWidth: 44, minHeight: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())
                .accessibilityLabel(L10n.commonDone)
                .layoutPriority(1)
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(palette.inset)
        // Dense toolbar chrome: scale with the reader's text size, capped so its controls stay on one row.
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
    }

    @ViewBuilder
    private func headerSubtitle(palette: HerdallPalette) -> some View {
        let wireClass = response?.fileClass.lowercased() ?? classified.fileClass.wireName
        switch wireClass {
        case "artifact":
            fileClassPill(label: "ARTIFACT", tint: palette.antigravity, palette: palette)
        case "plan":
            fileClassPill(label: "PLAN", tint: palette.grok, palette: palette)
        case "memory":
            Text("MEMORY")
                .herdallText(.caption, weight: .bold, design: .monospaced)
                .tracking(0.4)
                .foregroundStyle(palette.textSecondary)
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(palette.surfaceElevated, in: RoundedRectangle(cornerRadius: 4, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 4, style: .continuous)
                        .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                )
        default:
            if let dir = classified.directory, !dir.isEmpty {
                Text(dir)
                    .herdallText(.label, design: .monospaced)
                    .foregroundStyle(palette.textMuted)
                    .lineLimit(1)
                    .truncationMode(.head)
            }
        }
    }

    private func fileClassPill(label: String, tint: Color, palette: HerdallPalette) -> some View {
        Text(label)
            .herdallText(.caption, weight: .bold, design: .monospaced)
            .tracking(0.4)
            .foregroundStyle(tint)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(tint.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
    }

    // MARK: - Mode Switcher

    private func modeSwitcherBar(tabs: [PreviewDisplayTab], palette: HerdallPalette) -> some View {
        HStack(spacing: 6) {
            ForEach(tabs) { tab in
                let isSelected = activeTab == tab
                Button {
                    guard activeTab != tab else { return }
                    HerdallHaptics.tick()
                    selectTab(tab)
                } label: {
                    Text(tab.label)
                        .herdallText(.bodySmall, weight: isSelected ? .semibold : .medium)
                        .foregroundStyle(isSelected ? palette.antigravity : palette.textSecondary)
                        .frame(maxWidth: .infinity)
                        .frame(minHeight: 32)
                        .background(
                            isSelected ? palette.antigravity.opacity(palette.pillTintOpacity) : palette.surface,
                            in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(
                                    isSelected ? palette.antigravity.opacity(0.38) : palette.hairline,
                                    lineWidth: 1
                                )
                        )
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())
                .accessibilityAddTraits(isSelected ? .isSelected : [])
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 4)
        .background(palette.inset)
        // Dense toolbar chrome: scale with the reader's text size, capped so its controls stay on one row.
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
    }

    // MARK: - Truncation Banner

    private func truncationBanner(palette: HerdallPalette) -> some View {
        HStack(spacing: 8) {
            Image(systemName: "info.circle.fill")
                .herdallText(.bodySmall, weight: .semibold)
                .foregroundStyle(palette.waiting)
            Text("Showing first 96 KB — open on Mac for the complete file.")
                .herdallText(.bodySmall, weight: .medium)
                .foregroundStyle(palette.textPrimary)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 9)
        .background(palette.waiting.opacity(palette.pillTintOpacity))
    }

    // MARK: - Content Body

    @ViewBuilder
    private func contentBody(palette: HerdallPalette) -> some View {
        if isLoading {
            VStack(spacing: 12) {
                ProgressView()
                    .tint(palette.antigravity)
                Text("Loading preview…")
                    .herdallText(.bodySmall, weight: .medium)
                    .foregroundStyle(palette.textSecondary)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if let response, response.ok {
            let text = response.content ?? ""
            switch activeTab {
            case .diff:
                diffBody(diffText: text, palette: palette)
            case .source:
                sourceBody(sourceText: text, language: response.language, palette: palette)
            case .preview:
                if isHtmlFile {
                    htmlPreviewBody(html: text, palette: palette)
                } else if isMarkdownFile {
                    markdownPreviewBody(markdown: text, palette: palette)
                } else {
                    sourceBody(sourceText: text, language: response.language, palette: palette)
                }
            }
        } else {
            errorStateView(response: response, palette: palette)
        }
    }

    // MARK: - Diff & Source Bodies

    private func diffBody(diffText: String, palette: HerdallPalette) -> some View {
        VStack(spacing: 0) {
            codeSubToolbar(label: "UNIFIED DIFF", palette: palette)
            hairline(palette)

            if diffText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                emptyContentMessage(
                    title: "No diff available",
                    subtitle: "This file has no uncommitted diff lines to display.",
                    palette: palette
                )
            } else {
                IosCompactDiffView(diffText: diffText, palette: palette, wrapLines: wrapLines)
                    .padding(12)
            }
        }
    }

    private func sourceBody(sourceText: String, language: String?, palette: HerdallPalette) -> some View {
        VStack(spacing: 0) {
            codeSubToolbar(label: (language?.uppercased() ?? "SOURCE"), palette: palette)
            hairline(palette)

            if sourceText.isEmpty {
                emptyContentMessage(
                    title: "Empty file",
                    subtitle: "This file currently has no text content.",
                    palette: palette
                )
            } else {
                ScrollView(wrapLines ? [.vertical] : [.vertical, .horizontal], showsIndicators: true) {
                    Text(sourceText)
                        .herdallText(.code, design: .monospaced)
                        .foregroundStyle(palette.textPrimary)
                        .fixedSize(horizontal: !wrapLines, vertical: true)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(14)
                        .textSelection(.enabled)
                }
                .background(palette.inset)
            }
        }
    }

    private func codeSubToolbar(label: String, palette: HerdallPalette) -> some View {
        HStack(spacing: 10) {
            Text(label)
                .herdallText(.caption, weight: .bold, design: .monospaced)
                .tracking(0.5)
                .foregroundStyle(palette.textMuted)

            Spacer(minLength: 8)

            Button {
                HerdallHaptics.tick()
                wrapLines.toggle()
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: wrapLines ? "text.alignleft" : "arrow.left.and.right.text.vertical")
                        .herdallText(.label, weight: .semibold)
                    Text("Wrap lines")
                        .herdallText(.bodySmall, weight: .semibold)
                }
                .foregroundStyle(wrapLines ? palette.antigravity : palette.textSecondary)
                .padding(.horizontal, 10)
                .frame(minHeight: 30)
                .background(
                    wrapLines ? palette.antigravity.opacity(palette.pillTintOpacity) : palette.surface,
                    in: RoundedRectangle(cornerRadius: 7, style: .continuous)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .strokeBorder(wrapLines ? palette.antigravity.opacity(0.38) : palette.hairline, lineWidth: 1)
                )
                .frame(minHeight: 44)
                .contentShape(Rectangle())
            }
            .buttonStyle(InstrumentPressStyle())
            .accessibilityLabel("Wrap lines")
            .accessibilityValue(wrapLines ? "On" : "Off")
        }
        .padding(.horizontal, 16)
        .background(palette.canvas)
        // Dense toolbar chrome: scale with the reader's text size, capped so its controls stay on one row.
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
    }

    // MARK: - Block Markdown Reader

    private func markdownPreviewBody(markdown: String, palette: HerdallPalette) -> some View {
        let blocks = MarkdownBlockParser.parse(markdown)

        return ScrollView(.vertical, showsIndicators: true) {
            VStack(alignment: .leading, spacing: 12) {
                if blocks.isEmpty {
                    emptyContentMessage(
                        title: "Empty document",
                        subtitle: "This Markdown file has no content.",
                        palette: palette
                    )
                } else {
                    ForEach(Array(blocks.enumerated()), id: \.offset) { _, block in
                        markdownBlockView(block, palette: palette)
                    }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 18)
            .padding(.vertical, 16)
        }
        .environment(\.openURL, OpenURLAction { _ in .handled })
    }

    @ViewBuilder
    private func markdownBlockView(_ block: MarkdownBlock, palette: HerdallPalette) -> some View {
        switch block {
        case .heading(let level, let text):
            inlineMarkdownText(text, palette: palette)
                .herdallFont(headingSize(for: level), weight: headingWeight(for: level))
                .foregroundStyle(palette.textPrimary)
                .padding(.top, level == 1 ? 6 : 4)
                .textSelection(.enabled)

        case .paragraph(let text):
            inlineMarkdownText(text, palette: palette)
                .herdallText(.subheadline)
                .foregroundStyle(palette.textPrimary)
                .lineSpacing(4)
                .fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)

        case .bulletList(let items):
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                    HStack(alignment: .top, spacing: 8) {
                        Text("•")
                            .herdallText(.subheadline, weight: .bold)
                            .foregroundStyle(palette.antigravity)
                        inlineMarkdownText(item, palette: palette)
                            .herdallText(.subheadline)
                            .foregroundStyle(palette.textPrimary)
                            .lineSpacing(3)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                    }
                }
            }

        case .numberedList(let items):
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                    HStack(alignment: .top, spacing: 8) {
                        Text("\(item.number).")
                            .herdallText(.code, weight: .semibold, design: .monospaced)
                            .foregroundStyle(palette.antigravity)
                            .monospacedDigit()
                        inlineMarkdownText(item.text, palette: palette)
                            .herdallText(.subheadline)
                            .foregroundStyle(palette.textPrimary)
                            .lineSpacing(3)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                    }
                }
            }

        case .blockquote(let lines):
            HStack(alignment: .top, spacing: 10) {
                RoundedRectangle(cornerRadius: 2, style: .continuous)
                    .fill(palette.antigravity.opacity(0.55))
                    .frame(width: 3)

                VStack(alignment: .leading, spacing: 4) {
                    ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                        inlineMarkdownText(line, palette: palette)
                            .italic()
                            .herdallText(.body)
                            .foregroundStyle(palette.textSecondary)
                            .lineSpacing(3)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                    }
                }
            }
            .padding(.vertical, 6)
            .padding(.horizontal, 10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))

        case .horizontalRule:
            Rectangle()
                .fill(palette.hairlineStrong)
                .frame(height: 1)
                .padding(.vertical, 4)

        case .codeBlock(let language, let code):
            MarkdownCodeBlockView(language: language, code: code, palette: palette)
        }
    }

    private func headingSize(for level: Int) -> CGFloat {
        switch level {
        case 1: return 21
        case 2: return 17.5
        default: return 15.5
        }
    }

    private func headingWeight(for level: Int) -> Font.Weight {
        level <= 2 ? .bold : .semibold
    }

    private func inlineMarkdownText(_ raw: String, palette: HerdallPalette) -> Text {
        herdallSafeInlineMarkdown(raw, accentColor: palette.antigravity)
    }

    // MARK: - Hardened Sandboxed Offline HTML Preview

    private func htmlPreviewBody(html: String, palette: HerdallPalette) -> some View {
        VStack(spacing: 0) {
            htmlToolbar(palette: palette)
            hairline(palette)

            ZStack(alignment: .bottom) {
                SandboxedHtmlWebView(
                    rawHtml: html,
                    jsEnabled: jsEnabled,
                    viewportMode: htmlViewport,
                    reloadNonce: htmlReloadNonce,
                    onBlockedNavigation: {
                        showBlockedNavigationToast()
                    }
                )
                .id("sandboxed-html-js-\(jsEnabled)")
                .background(Color.white)

                if let toast = blockedNavigationToast {
                    HStack(spacing: 8) {
                        Image(systemName: "shield.lefthalf.filled")
                            .herdallText(.bodySmall, weight: .semibold)
                            .foregroundStyle(palette.waiting)
                        Text(toast)
                            .herdallText(.bodySmall, weight: .semibold)
                            .foregroundStyle(palette.textPrimary)
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
                    .background(
                        palette.surfaceElevated,
                        in: RoundedRectangle(cornerRadius: 10, style: .continuous)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .strokeBorder(palette.waiting.opacity(0.45), lineWidth: 1)
                    )
                    .shadow(color: Color.black.opacity(0.22), radius: 8, y: 3)
                    .padding(.horizontal, 16)
                    .padding(.bottom, 16)
                    .transition(.opacity)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Color.white)
        }
    }

    private func htmlToolbar(palette: HerdallPalette) -> some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                Button {
                    HerdallHaptics.tick()
                    jsEnabled.toggle()
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: jsEnabled ? "bolt.fill" : "bolt.slash")
                            .herdallText(.label, weight: .semibold)
                        Text(jsEnabled ? "JS On" : "Enable JS")
                            .herdallText(.bodySmall, weight: .semibold)
                    }
                    .foregroundStyle(jsEnabled ? palette.waiting : palette.textSecondary)
                    .padding(.horizontal, 10)
                    .frame(minHeight: 32)
                    .background(
                        jsEnabled ? palette.waiting.opacity(palette.pillTintOpacity) : palette.surface,
                        in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .strokeBorder(
                                jsEnabled ? palette.waiting.opacity(0.40) : palette.hairline,
                                lineWidth: 1
                            )
                    )
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())
                .accessibilityLabel("JavaScript execution")
                .accessibilityValue(jsEnabled ? "Enabled" : "Disabled")

                Button {
                    HerdallHaptics.tick()
                    htmlViewport = htmlViewport == .mobile ? .desktop : .mobile
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: htmlViewport == .mobile ? "iphone" : "desktopcomputer")
                            .herdallText(.label, weight: .semibold)
                        Text(htmlViewport.label)
                            .herdallText(.bodySmall, weight: .semibold)
                    }
                    .foregroundStyle(palette.antigravity)
                    .padding(.horizontal, 10)
                    .frame(minHeight: 32)
                    .background(
                        palette.antigravity.opacity(palette.pillTintOpacity),
                        in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .strokeBorder(palette.antigravity.opacity(0.35), lineWidth: 1)
                    )
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())
                .accessibilityLabel("Viewport mode")
                .accessibilityValue(htmlViewport.label)

                Button {
                    HerdallHaptics.tick()
                    htmlReloadNonce += 1
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: "arrow.clockwise")
                            .herdallText(.label, weight: .semibold)
                        Text("Reload")
                            .herdallText(.bodySmall, weight: .semibold)
                    }
                    .foregroundStyle(palette.textSecondary)
                    .padding(.horizontal, 10)
                    .frame(minHeight: 32)
                    .background(
                        palette.surface,
                        in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .strokeBorder(palette.hairline, lineWidth: 1)
                    )
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())
                .accessibilityLabel("Reload HTML preview")
            }
            .padding(.horizontal, 16)
        }
        .background(palette.canvas)
        // Dense toolbar chrome: scale with the reader's text size, capped so its controls stay on one row.
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
    }

    private func showBlockedNavigationToast() {
        blockedToastTask?.cancel()
        withAnimation(.easeOut(duration: 0.18)) {
            blockedNavigationToast = "External links are blocked in offline preview"
        }
        blockedToastTask = Task { @MainActor in
            try? await Task.sleep(nanoseconds: 2_500_000_000)
            guard !Task.isCancelled else { return }
            withAnimation(.easeOut(duration: 0.2)) {
                blockedNavigationToast = nil
            }
        }
    }

    // MARK: - Actionable Error / Empty States

    private func errorStateView(response: FilePreviewResponse?, palette: HerdallPalette) -> some View {
        let info = errorPresentation(for: response, palette: palette)

        return VStack(spacing: 14) {
            ZStack {
                // fixed-size glyph: decorative state mark centred in a fixed 52 pt tile.
                Image(systemName: info.icon)
                    .font(.system(size: 24, weight: .semibold))
                    .foregroundStyle(info.tint)
            }
            .frame(width: 52, height: 52)
            .background(info.tint.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder(info.tint.opacity(0.32), lineWidth: 1)
            )
            .accessibilityHidden(true)

            Text(info.title)
                .herdallText(.subheadline, weight: .semibold)
                .foregroundStyle(palette.textPrimary)
                .multilineTextAlignment(.center)

            Text(info.message)
                .herdallText(.bodySmall)
                .foregroundStyle(palette.textSecondary)
                .multilineTextAlignment(.center)
                .lineSpacing(3)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, 28)

            if info.allowRetry {
                Button {
                    HerdallHaptics.tick()
                    startFetch(mode: lastRequestedMode)
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: "arrow.clockwise")
                            .herdallText(.bodySmall, weight: .semibold)
                        Text("Retry")
                            .herdallText(.body, weight: .semibold)
                    }
                    .foregroundStyle(palette.antigravity)
                    .padding(.horizontal, 18)
                    .frame(minHeight: 40)
                    .background(
                        palette.antigravity.opacity(palette.pillTintOpacity),
                        in: RoundedRectangle(cornerRadius: 10, style: .continuous)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .strokeBorder(palette.antigravity.opacity(0.38), lineWidth: 1)
                    )
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())
                .padding(.top, 4)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .padding(.bottom, 32)
    }

    private func errorPresentation(
        for response: FilePreviewResponse?,
        palette: HerdallPalette
    ) -> (icon: String, tint: Color, title: String, message: String, allowRetry: Bool) {
        let code = response?.errorCode?.lowercased() ?? "offline"
        switch code {
        case "disabled":
            return (
                "eye.slash",
                palette.textSecondary,
                "File preview is off",
                "Enable in Herdall Mac Settings → File & Artifact Preview.",
                false
            )
        case "tcc_blocked":
            return (
                "lock.shield",
                palette.waiting,
                "macOS folder access needed",
                "Grant Herdall Files & Folders access in Mac System Settings → Privacy & Security.",
                false
            )
        case "blocked_sensitive":
            return (
                "hand.raised.slash.fill",
                palette.error,
                "Sensitive file blocked",
                "Files that may contain secrets or credentials are never sent to mobile.",
                false
            )
        case "binary_file":
            return (
                "doc.zipper",
                palette.textSecondary,
                "Binary file",
                "Binary files cannot be previewed on mobile. Open it on your Mac.",
                false
            )
        case "not_allowlisted":
            return (
                "folder.badge.questionmark",
                palette.waiting,
                "File not in session scope",
                "Only files touched by this session can be previewed.",
                false
            )
        case "not_found":
            return (
                "doc.questionmark",
                palette.textSecondary,
                "File not found",
                "This file may have been moved or deleted on your Mac.",
                false
            )
        case "timeout":
            return (
                "clock.badge.exclamationmark",
                palette.waiting,
                "Preview timed out",
                "Your Mac took too long to respond.",
                true
            )
        case "unsupported_daemon":
            return (
                "arrow.down.circle",
                palette.antigravity,
                "Mac update required",
                "Update Herdall on your Mac to preview files.",
                false
            )
        default:
            let fallbackMsg = (response?.errorMessage?.isEmpty == false)
                ? response!.errorMessage!
                : "Mac host is offline. Reconnect to preview files."
            return (
                "wifi.slash",
                palette.error,
                "Mac host is offline",
                fallbackMsg,
                true
            )
        }
    }

    private func emptyContentMessage(title: String, subtitle: String, palette: HerdallPalette) -> some View {
        VStack(spacing: 8) {
            Text(title)
                .herdallText(.subheadline, weight: .semibold)
                .foregroundStyle(palette.textPrimary)
            Text(subtitle)
                .herdallText(.bodySmall)
                .foregroundStyle(palette.textSecondary)
                .multilineTextAlignment(.center)
        }
        .padding(24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    // MARK: - Fetching & Tab Switching

    private func selectTab(_ tab: PreviewDisplayTab) {
        let currentIsContent = response?.activeMode.lowercased() == "content"
        switch tab {
        case .preview:
            preferSourceForRichFile = false
            activeTab = .preview
            if currentIsContent, response?.ok == true {
                fetchTask?.cancel()
                fetchTask = nil
                isLoading = false
            } else {
                startFetch(mode: "content")
            }
        case .source:
            preferSourceForRichFile = true
            activeTab = .source
            if currentIsContent, response?.ok == true {
                fetchTask?.cancel()
                fetchTask = nil
                isLoading = false
            } else {
                startFetch(mode: "content")
            }
        case .diff:
            activeTab = .diff
            if response?.activeMode.lowercased() == "diff", response?.ok == true {
                fetchTask?.cancel()
                fetchTask = nil
                isLoading = false
            } else {
                startFetch(mode: "diff")
            }
        }
    }

    private func startFetch(mode: String) {
        fetchTask?.cancel()
        lastRequestedMode = mode
        isLoading = true
        copiedHeader = false
        fetchTask = Task { @MainActor in
            let result = await onFetch(rawPath, mode)
            guard !Task.isCancelled else { return }
            self.response = result
            self.isLoading = false
            if result.ok {
                let serverMode = result.activeMode.lowercased()
                if serverMode == "diff" {
                    self.activeTab = .diff
                } else if self.isRichPreviewFile {
                    self.activeTab = self.preferSourceForRichFile ? .source : .preview
                } else {
                    self.activeTab = .source
                }
            }
        }
    }

    private func hairline(_ palette: HerdallPalette) -> some View {
        Rectangle()
            .fill(palette.hairline)
            .frame(height: 1)
    }

    private func previewFileTypeVisual(
        fileName: String,
        palette: HerdallPalette
    ) -> (icon: String, tint: Color, isNeutral: Bool) {
        let ext = (fileName as NSString).pathExtension.lowercased()
        switch ext {
        case "md", "markdown", "mdx":
            return ("doc.richtext", palette.antigravity, false)
        case "html", "htm":
            return ("globe", palette.grok, false)
        case "json", "yaml", "yml", "toml":
            return ("curlybraces", palette.textSecondary, true)
        case "rs", "swift", "kt", "kts", "ts", "tsx", "js", "jsx", "py", "go", "java",
             "c", "h", "cpp", "cc", "cs", "rb", "php", "sh", "zsh", "bash", "sql",
             "css", "scss", "xml", "gradle":
            return ("chevron.left.forwardslash.chevron.right", palette.textSecondary, true)
        default:
            return ("doc.text", palette.textMuted, true)
        }
    }
}

// MARK: - Markdown Block Parser & Code Block View

/// Renders inline Markdown with all `.link` attributes structurally stripped so neither
/// `file://` nor arbitrary external/custom schemes can execute via `openURL`.
internal func herdallSafeInlineMarkdown(_ raw: String, accentColor: Color) -> Text {
    let options = AttributedString.MarkdownParsingOptions(
        interpretedSyntax: .inlineOnlyPreservingWhitespace
    )
    guard var parsed = try? AttributedString(markdown: raw, options: options) else {
        return Text(raw)
    }
    for run in parsed.runs {
        if run.link != nil {
            parsed[run.range].link = nil
            parsed[run.range].foregroundColor = accentColor
        }
        if let intent = run.inlinePresentationIntent, intent.contains(.code) {
            // Footnote is 13 pt at the default text size, so inline code keeps its design size and scales.
            parsed[run.range].font = .system(.footnote, design: .monospaced)
            parsed[run.range].foregroundColor = accentColor
        }
    }
    return Text(parsed)
}

internal enum MarkdownBlock: Equatable {
    case heading(level: Int, text: String)
    case paragraph(text: String)
    case bulletList(items: [String])
    case numberedList(items: [(number: String, text: String)])
    case blockquote(lines: [String])
    case horizontalRule
    case codeBlock(language: String?, code: String)

    static func == (lhs: MarkdownBlock, rhs: MarkdownBlock) -> Bool {
        switch (lhs, rhs) {
        case (.heading(let l1, let t1), .heading(let l2, let t2)):
            return l1 == l2 && t1 == t2
        case (.paragraph(let t1), .paragraph(let t2)):
            return t1 == t2
        case (.bulletList(let i1), .bulletList(let i2)):
            return i1 == i2
        case (.numberedList(let i1), .numberedList(let i2)):
            return i1.count == i2.count && zip(i1, i2).allSatisfy { $0.0 == $1.0 && $0.1 == $1.1 }
        case (.blockquote(let l1), .blockquote(let l2)):
            return l1 == l2
        case (.horizontalRule, .horizontalRule):
            return true
        case (.codeBlock(let lang1, let c1), .codeBlock(let lang2, let c2)):
            return lang1 == lang2 && c1 == c2
        default:
            return false
        }
    }
}

internal enum MarkdownBlockParser {
    static func parse(_ source: String) -> [MarkdownBlock] {
        let lines = source
            .replacingOccurrences(of: "\r\n", with: "\n")
            .split(separator: "\n", omittingEmptySubsequences: false)
            .map(String.init)

        var blocks: [MarkdownBlock] = []
        var idx = 0

        while idx < lines.count {
            let line = lines[idx]
            let trimmed = line.trimmingCharacters(in: .whitespaces)

            if trimmed.isEmpty {
                idx += 1
                continue
            }

            // Fenced code block (``` or ~~~)
            if trimmed.hasPrefix("```") || trimmed.hasPrefix("~~~") {
                let fence = trimmed.hasPrefix("```") ? "```" : "~~~"
                let langRaw = String(trimmed.dropFirst(3)).trimmingCharacters(in: .whitespaces)
                let language = langRaw.isEmpty ? nil : langRaw
                idx += 1
                var codeLines: [String] = []
                while idx < lines.count {
                    let candidate = lines[idx]
                    if candidate.trimmingCharacters(in: .whitespaces).hasPrefix(fence) {
                        idx += 1
                        break
                    }
                    codeLines.append(candidate)
                    idx += 1
                }
                blocks.append(.codeBlock(language: language, code: codeLines.joined(separator: "\n")))
                continue
            }

            // Horizontal rule
            if isHorizontalRule(trimmed) {
                blocks.append(.horizontalRule)
                idx += 1
                continue
            }

            // ATX Heading (#, ##, ### ...)
            if let (level, headingText) = parseHeading(trimmed) {
                blocks.append(.heading(level: level, text: headingText))
                idx += 1
                continue
            }

            // Blockquote
            if trimmed.hasPrefix(">") {
                var quoteLines: [String] = []
                while idx < lines.count {
                    let qTrim = lines[idx].trimmingCharacters(in: .whitespaces)
                    guard qTrim.hasPrefix(">") else { break }
                    var content = String(qTrim.dropFirst())
                    if content.hasPrefix(" ") { content.removeFirst() }
                    quoteLines.append(content)
                    idx += 1
                }
                blocks.append(.blockquote(lines: quoteLines))
                continue
            }

            // Bullet list
            if let firstBullet = parseBullet(trimmed) {
                var items: [String] = [firstBullet]
                idx += 1
                while idx < lines.count {
                    let bTrim = lines[idx].trimmingCharacters(in: .whitespaces)
                    guard let nextItem = parseBullet(bTrim) else { break }
                    items.append(nextItem)
                    idx += 1
                }
                blocks.append(.bulletList(items: items))
                continue
            }

            // Numbered list
            if let firstNum = parseNumbered(trimmed) {
                var items: [(number: String, text: String)] = [firstNum]
                idx += 1
                while idx < lines.count {
                    let nTrim = lines[idx].trimmingCharacters(in: .whitespaces)
                    guard let nextItem = parseNumbered(nTrim) else { break }
                    items.append(nextItem)
                    idx += 1
                }
                blocks.append(.numberedList(items: items))
                continue
            }

            // Paragraph
            var paraLines: [String] = [trimmed]
            idx += 1
            while idx < lines.count {
                let nextTrim = lines[idx].trimmingCharacters(in: .whitespaces)
                if nextTrim.isEmpty ||
                    nextTrim.hasPrefix("```") ||
                    nextTrim.hasPrefix("~~~") ||
                    isHorizontalRule(nextTrim) ||
                    parseHeading(nextTrim) != nil ||
                    nextTrim.hasPrefix(">") ||
                    parseBullet(nextTrim) != nil ||
                    parseNumbered(nextTrim) != nil {
                    break
                }
                paraLines.append(nextTrim)
                idx += 1
            }
            let isTable = paraLines.allSatisfy { $0.hasPrefix("|") }
            blocks.append(.paragraph(text: paraLines.joined(separator: isTable ? "\n" : " ")))
        }

        return blocks
    }

    private static func isHorizontalRule(_ trimmed: String) -> Bool {
        let compact = trimmed.replacingOccurrences(of: " ", with: "")
        guard compact.count >= 3 else { return false }
        return compact.allSatisfy { $0 == "-" } ||
            compact.allSatisfy { $0 == "*" } ||
            compact.allSatisfy { $0 == "_" }
    }

    private static func parseHeading(_ trimmed: String) -> (Int, String)? {
        var hashes = 0
        for ch in trimmed {
            if ch == "#" { hashes += 1 } else { break }
        }
        guard hashes >= 1 && hashes <= 6 else { return nil }
        let rest = trimmed.dropFirst(hashes)
        guard rest.first == " " else { return nil }
        let text = rest.trimmingCharacters(in: .whitespaces)
        return text.isEmpty ? nil : (hashes, text)
    }

    private static func parseBullet(_ trimmed: String) -> String? {
        guard trimmed.count >= 2 else { return nil }
        let first = trimmed.first
        let second = trimmed[trimmed.index(after: trimmed.startIndex)]
        guard (first == "-" || first == "*" || first == "+") && second == " " else { return nil }
        return String(trimmed.dropFirst(2)).trimmingCharacters(in: .whitespaces)
    }

    private static func parseNumbered(_ trimmed: String) -> (String, String)? {
        var digits = ""
        var i = trimmed.startIndex
        while i < trimmed.endIndex && trimmed[i].isNumber {
            digits.append(trimmed[i])
            i = trimmed.index(after: i)
        }
        guard !digits.isEmpty, i < trimmed.endIndex else { return nil }
        let delim = trimmed[i]
        guard delim == "." || delim == ")" else { return nil }
        let afterDelim = trimmed.index(after: i)
        guard afterDelim < trimmed.endIndex, trimmed[afterDelim] == " " else { return nil }
        let text = String(trimmed[trimmed.index(after: afterDelim)...]).trimmingCharacters(in: .whitespaces)
        return (digits, text)
    }
}

internal struct MarkdownCodeBlockView: View {
    let language: String?
    let code: String
    let palette: HerdallPalette

    @State private var copied = false
    @State private var copyTask: Task<Void, Never>? = nil

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Text((language?.isEmpty == false ? language! : "CODE").uppercased())
                    .herdallText(.caption, weight: .bold, design: .monospaced)
                    .tracking(0.5)
                    .foregroundStyle(palette.textMuted)

                Spacer(minLength: 8)

                Button {
                    HerdallHaptics.tick()
                    UIPasteboard.general.string = code
                    copied = true
                    copyTask?.cancel()
                    copyTask = Task { @MainActor in
                        try? await Task.sleep(nanoseconds: 1_500_000_000)
                        guard !Task.isCancelled else { return }
                        copied = false
                    }
                } label: {
                    HStack(spacing: 4) {
                        Image(systemName: copied ? "checkmark" : "doc.on.doc")
                            .herdallText(.caption, weight: .semibold)
                        Text(copied ? "Copied" : "Copy")
                            .herdallText(.label, weight: .semibold)
                    }
                    .foregroundStyle(copied ? palette.running : palette.textSecondary)
                    .padding(.horizontal, 8)
                    .frame(minHeight: 28)
                    .frame(minWidth: 44, minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())
                .accessibilityLabel(copied ? "Copied code block" : "Copy code block")
            }
            .padding(.leading, 12)
            .padding(.trailing, 4)
            .background(palette.surface)
            // Dense toolbar chrome: scale with the reader's text size, capped so its controls stay on one row.
            .dynamicTypeSize(...DynamicTypeSize.accessibility2)

            Rectangle()
                .fill(palette.hairline)
                .frame(height: 1)

            ScrollView(.horizontal, showsIndicators: true) {
                Text(code.isEmpty ? " " : code)
                    .herdallText(.code, design: .monospaced)
                    .foregroundStyle(palette.textPrimary)
                    .fixedSize(horizontal: true, vertical: true)
                    .padding(12)
                    .textSelection(.enabled)
            }
            .background(palette.inset)
        }
        .clipShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 9, style: .continuous)
                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
        )
        .onDisappear {
            copyTask?.cancel()
        }
    }
}

// MARK: - Hardened Offline Sandboxed WKWebView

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

private struct SandboxedHtmlWebView: UIViewRepresentable {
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
