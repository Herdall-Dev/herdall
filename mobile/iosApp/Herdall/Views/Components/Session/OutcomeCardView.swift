import HerdallShared
import SwiftUI
import UIKit

private struct CompactOutcomeMarkdownView: View {
    let markdown: String
    let palette: HerdallPalette

    var body: some View {
        let blocks = MarkdownBlockParser.parse(markdown)
        VStack(alignment: .leading, spacing: 8) {
            ForEach(Array(blocks.enumerated()), id: \.offset) { _, block in
                switch block {
                case .heading(let level, let text):
                    herdallSafeInlineMarkdown(text, accentColor: palette.antigravity)
                        .herdallFont(level <= 2 ? 14.5 : 13.5, weight: .semibold)
                        .foregroundStyle(palette.textPrimary)
                        .padding(.top, 2)
                case .paragraph(let text):
                    herdallSafeInlineMarkdown(text, accentColor: palette.antigravity)
                        .herdallText(.bodySmall)
                        .foregroundStyle(palette.textPrimary)
                        .lineSpacing(3.5)
                        .fixedSize(horizontal: false, vertical: true)
                case .bulletList(let items):
                    VStack(alignment: .leading, spacing: 5) {
                        ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                            HStack(alignment: .top, spacing: 7) {
                                Text("•")
                                    .herdallText(.bodySmall, weight: .bold)
                                    .foregroundStyle(palette.antigravity)
                                herdallSafeInlineMarkdown(item, accentColor: palette.antigravity)
                                    .herdallText(.bodySmall)
                                    .foregroundStyle(palette.textPrimary)
                                    .lineSpacing(3)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                    }
                case .numberedList(let items):
                    VStack(alignment: .leading, spacing: 5) {
                        ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                            HStack(alignment: .top, spacing: 7) {
                                Text("\(item.number).")
                                    .herdallText(.code, weight: .semibold, design: .monospaced)
                                    .foregroundStyle(palette.antigravity)
                                    .monospacedDigit()
                                herdallSafeInlineMarkdown(item.text, accentColor: palette.antigravity)
                                    .herdallText(.bodySmall)
                                    .foregroundStyle(palette.textPrimary)
                                    .lineSpacing(3)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                    }
                case .blockquote(let lines):
                    HStack(alignment: .top, spacing: 8) {
                        RoundedRectangle(cornerRadius: 1.5, style: .continuous)
                            .fill(palette.antigravity.opacity(0.55))
                            .frame(width: 2.5)
                        VStack(alignment: .leading, spacing: 3) {
                            ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                                herdallSafeInlineMarkdown(line, accentColor: palette.antigravity)
                                    .herdallText(.bodySmall)
                                    .italic()
                                    .foregroundStyle(palette.textSecondary)
                                    .lineSpacing(3)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                    }
                    .padding(.vertical, 4)
                    .padding(.horizontal, 8)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                case .horizontalRule:
                    Rectangle()
                        .fill(palette.hairline)
                        .frame(height: 1)
                        .padding(.vertical, 2)
                case .codeBlock(let language, let code):
                    MarkdownCodeBlockView(language: language, code: code, palette: palette)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .textSelection(.enabled)
        .environment(\.openURL, OpenURLAction { _ in .handled })
    }
}

struct InstrumentOutcomeCard: View {
    let markdown: String
    let preview: String?
    let closingQuestion: String?
    let hasRichStructure: Bool
    let palette: HerdallPalette
    @State private var expanded = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var cleanLead: String {
        if let p = preview?.trimmingCharacters(in: .whitespacesAndNewlines), !p.isEmpty {
            return p
        }
        return markdown.replacingOccurrences(of: "\n", with: " ").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private var isSingleParagraphQuestion: Bool {
        guard let q = closingQuestion?.trimmingCharacters(in: .whitespacesAndNewlines), !q.isEmpty else {
            return false
        }
        return cleanLead.caseInsensitiveCompare(q) == .orderedSame
    }

    private var canExpand: Bool {
        if isSingleParagraphQuestion {
            return cleanLead.count > 90
        }
        return hasRichStructure || cleanLead.count > 90 || closingQuestion != nil
    }

    private func toggleExpanded() {
        HerdallHaptics.tick()
        withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
            expanded.toggle()
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if !expanded && canExpand {
                Button(action: toggleExpanded) {
                    VStack(alignment: .leading, spacing: 6) {
                        headerContent
                            .frame(minHeight: 44)
                        collapsedBody
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityElement(children: .combine)
                .accessibilityValue("Collapsed")
                .accessibilityHint("Double tap to expand full summary")
            } else if expanded {
                Button(action: toggleExpanded) {
                    headerContent
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(closingQuestion != nil ? "Agent summary with question" : "Agent summary")
                .accessibilityValue("Expanded")
                .accessibilityHint("Double tap to collapse summary")

                CompactOutcomeMarkdownView(markdown: markdown, palette: palette)
                    .padding(.bottom, 6)
            } else {
                headerContent
                    .padding(.top, 6)
                    .padding(.bottom, 2)
                collapsedBody
                    .padding(.bottom, 4)
            }
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 6)
        .onChange(of: markdown) { _, _ in
            expanded = false
        }
    }

    private var headerContent: some View {
        HStack(spacing: 8) {
            Text("AGENT SUMMARY")
                .herdallText(.label, weight: .semibold)
                .tracking(0.8)
                .foregroundStyle(palette.textMuted)
            if closingQuestion != nil {
                Text("QUESTION")
                    .herdallText(.caption, weight: .bold, design: .monospaced)
                    .tracking(0.5)
                    .foregroundStyle(palette.waiting)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(
                        palette.waiting.opacity(palette.pillTintOpacity),
                        in: RoundedRectangle(cornerRadius: 4, style: .continuous)
                    )
            }
            Spacer(minLength: 8)
            if canExpand {
                HStack(spacing: 4) {
                    Text(expanded ? "Collapse" : "Expand")
                    Image(systemName: expanded ? "chevron.up" : "chevron.down")
                        .herdallText(.caption, weight: .semibold)
                        .accessibilityHidden(true)
                }
                .herdallText(.bodySmall, weight: .semibold)
                .foregroundStyle(palette.antigravity)
            }
        }
    }

    @ViewBuilder
    private var collapsedBody: some View {
        VStack(alignment: .leading, spacing: 8) {
            if !isSingleParagraphQuestion {
                Text(cleanLead)
                    .herdallText(.bodySmall)
                    .foregroundStyle(canExpand ? palette.textSecondary : palette.textPrimary)
                    .lineSpacing(3)
                    .lineLimit(2)
                    .multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            if let question = closingQuestion {
                HStack(alignment: .firstTextBaseline, spacing: 7) {
                    Text("?")
                        .herdallText(.label, weight: .bold, design: .monospaced)
                        .foregroundStyle(palette.waiting)
                    Text(question)
                        .herdallText(.bodySmall, weight: .medium)
                        .foregroundStyle(palette.textPrimary)
                        .lineSpacing(3)
                        .lineLimit(2)
                        .multilineTextAlignment(.leading)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .background(
                    palette.waiting.opacity(0.08),
                    in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .strokeBorder(palette.waiting.opacity(0.24), lineWidth: 1)
                )
            }
        }
        .padding(.bottom, 6)
    }
}

