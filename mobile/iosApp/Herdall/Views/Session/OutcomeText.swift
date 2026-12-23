import SwiftUI

/// Agent Markdown as reading text. Links are shown but never open: the text comes from an agent.
struct OutcomeText: View {
    let markdown: String
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            ForEach(Array(MarkdownBlockParser.parse(markdown).enumerated()), id: \.offset) { _, block in
                view(for: block)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .textSelection(.enabled)
        .environment(\.openURL, OpenURLAction { _ in .handled })
    }

    @ViewBuilder
    private func view(for block: MarkdownBlock) -> some View {
        switch block {
        case .heading(let level, let text):
            inline(text)
                .font(level <= 2 ? .title3.weight(.semibold) : .headline)
                .padding(.top, 4)
                .accessibilityAddTraits(.isHeader)
        case .paragraph(let text):
            inline(text)
        case .bulletList(let items):
            list(items.map { ("\u{2022}", $0) })
        case .numberedList(let items):
            list(items.map { ("\($0.number).", $0.text) })
        case .blockquote(let lines):
            HStack(alignment: .top, spacing: 12) {
                Rectangle().fill(.quaternary).frame(width: 3)
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(Array(lines.enumerated()), id: \.offset) { _, line in inline(line) }
                }
                .foregroundStyle(Color.quietText)
            }
            .fixedSize(horizontal: false, vertical: true)
        case .horizontalRule:
            Divider()
        case .codeBlock(_, let code):
            CodeBlock(text: code)
        case .table(let rows):
            table(rows)
        }
    }

    private func inline(_ text: String) -> some View {
        Self.inlineText(text).lineSpacing(3).fixedSize(horizontal: false, vertical: true)
    }

    /// Wide tables scroll sideways. At accessibility sizes every row becomes a small list instead.
    @ViewBuilder
    private func table(_ rows: [[String]]) -> some View {
        if typeSize.isAccessibilitySize {
            VStack(alignment: .leading, spacing: 12) {
                ForEach(Array(rows.dropFirst().enumerated()), id: \.offset) { _, row in
                    VStack(alignment: .leading, spacing: 4) {
                        ForEach(Array(zip(rows[0], row).enumerated()), id: \.offset) { _, cell in
                            Text(cell.0).font(.subheadline).foregroundStyle(Color.quietText)
                            inline(cell.1)
                        }
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        } else {
            ScrollView(.horizontal) {
                Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 20, verticalSpacing: 10) {
                    ForEach(Array(rows.enumerated()), id: \.offset) { index, row in
                        if index == 1 { Divider() }
                        GridRow {
                            ForEach(Array(row.enumerated()), id: \.offset) { _, cell in
                                Self.inlineText(cell).fontWeight(index == 0 ? .semibold : nil)
                                    .frame(maxWidth: 260, alignment: .leading)
                            }
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
                .font(.subheadline)
                .fixedSize()
            }
            .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
        }
    }

    private func list(_ items: [(mark: String, text: String)]) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(item.mark).foregroundStyle(Color.quietText).monospacedDigit()
                    inline(item.text)
                }
                .accessibilityElement(children: .combine)
            }
        }
    }

    /// Inline Markdown with every link attribute removed; code stays in the text colour.
    private static func inlineText(_ raw: String) -> Text {
        let options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        guard var text = try? AttributedString(markdown: raw, options: options) else { return Text(raw) }
        for run in text.runs {
            if run.link != nil { text[run.range].link = nil }
            if run.inlinePresentationIntent?.contains(.code) == true {
                text[run.range].font = .callout.monospaced()
            }
        }
        return Text(text)
    }
}
