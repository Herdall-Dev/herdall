import SwiftUI

/// The agent's message. Links are plain text: nothing an agent writes opens a page.
struct MarkdownText: View {
    let markdown: String

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(Array(parseMarkdown(markdown).enumerated()), id: \.offset) { _, block in
                view(for: block)
            }
        }
        .lineSpacing(2)
        .frame(maxWidth: .infinity, alignment: .leading)
        .textSelection(.enabled)
        .environment(\.openURL, OpenURLAction { _ in .handled })
    }

    @ViewBuilder
    private func view(for block: MarkdownBlock) -> some View {
        switch block {
        case .heading(let level, let text):
            inline(text)
                .fontWeight(level <= 2 ? .bold : .semibold)
                .padding(.top, 2)
                .accessibilityAddTraits(.isHeader)
        case .paragraph(let text):
            if text.hasPrefix("|") {
                code(text)
            } else {
                inline(text)
            }
        case .bullet(let text):
            item("\u{2022}", text)
        case .numbered(let number, let text):
            item("\(number).", text)
        case .blockquote(let text):
            HStack(spacing: 8) {
                Capsule().fill(.quaternary).frame(width: 3)
                inline(text).foregroundStyle(Theme.quiet)
            }
            .fixedSize(horizontal: false, vertical: true)
        case .rule:
            Divider()
        case .code(_, let body):
            code(body)
        }
    }

    private func item(_ mark: String, _ text: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Text(mark).foregroundStyle(Theme.quiet).monospacedDigit()
            inline(text)
        }
    }

    private func code(_ body: String) -> some View {
        ScrollView(.horizontal) {
            Text(body)
                .font(.callout.monospaced())
                .fixedSize()
                .padding(10)
        }
        .scrollIndicators(.automatic)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(.quaternary.opacity(0.5), in: .rect(cornerRadius: 8))
    }

    private func inline(_ raw: String) -> some View {
        Text(Self.attributed(raw)).fixedSize(horizontal: false, vertical: true)
    }

    private static func attributed(_ raw: String) -> AttributedString {
        let options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        guard var parsed = try? AttributedString(markdown: raw, options: options) else { return AttributedString(raw) }
        for run in parsed.runs {
            if run.link != nil { parsed[run.range].link = nil }
            if run.inlinePresentationIntent?.contains(.code) == true {
                parsed[run.range].font = .callout.monospaced()
            }
        }
        return parsed
    }
}

private enum MarkdownBlock {
    case heading(level: Int, text: String)
    case paragraph(text: String)
    case bullet(text: String)
    case numbered(num: String, text: String)
    case blockquote(text: String)
    case rule
    case code(language: String?, body: String)
}

private func parseMarkdown(_ source: String) -> [MarkdownBlock] {
    let lines = source
        .replacingOccurrences(of: "\r\n", with: "\n")
        .split(separator: "\n", omittingEmptySubsequences: false)
        .map(String.init)
    var blocks: [MarkdownBlock] = []
    var idx = 0
    while idx < lines.count {
        let trimmed = lines[idx].trimmingCharacters(in: .whitespaces)
        if trimmed.isEmpty {
            idx += 1
            continue
        }
        if trimmed.hasPrefix("```") || trimmed.hasPrefix("~~~") {
            let fence = String(trimmed.prefix(3))
            let lang = String(trimmed.dropFirst(3)).trimmingCharacters(in: .whitespaces)
            var codeLines: [String] = []
            idx += 1
            while idx < lines.count {
                if lines[idx].trimmingCharacters(in: .whitespaces).hasPrefix(fence) {
                    idx += 1
                    break
                }
                codeLines.append(lines[idx])
                idx += 1
            }
            blocks.append(.code(language: lang.isEmpty ? nil : lang, body: codeLines.joined(separator: "\n")))
            continue
        }
        let compactRule = trimmed.replacingOccurrences(of: " ", with: "")
        if compactRule.count >= 3 && (compactRule.allSatisfy { $0 == "-" } || compactRule.allSatisfy { $0 == "*" } || compactRule.allSatisfy { $0 == "_" }) {
            blocks.append(.rule)
            idx += 1
            continue
        }
        var hashes = 0
        for ch in trimmed {
            if ch == "#" { hashes += 1 } else { break }
        }
        if hashes >= 1 && hashes <= 6 {
            let rest = trimmed.dropFirst(hashes)
            if rest.first == " " {
                let text = rest.trimmingCharacters(in: .whitespaces)
                if !text.isEmpty {
                    blocks.append(.heading(level: hashes, text: text))
                    idx += 1
                    continue
                }
            }
        }
        if trimmed.hasPrefix("> ") || trimmed == ">" {
            var qLines: [String] = []
            while idx < lines.count {
                let t = lines[idx].trimmingCharacters(in: .whitespaces)
                if t.hasPrefix("> ") {
                    qLines.append(String(t.dropFirst(2)))
                    idx += 1
                } else if t == ">" {
                    idx += 1
                } else {
                    break
                }
            }
            if !qLines.isEmpty {
                blocks.append(.blockquote(text: qLines.joined(separator: "\n")))
            }
            continue
        }
        if (trimmed.hasPrefix("- ") || trimmed.hasPrefix("* ") || trimmed.hasPrefix("+ ") || trimmed.hasPrefix("• ")) && trimmed.count > 2 {
            blocks.append(.bullet(text: String(trimmed.dropFirst(2)).trimmingCharacters(in: .whitespaces)))
            idx += 1
            continue
        }
        if let dot = trimmed.firstIndex(where: { $0 == "." || $0 == ")" }),
           dot > trimmed.startIndex,
           trimmed[..<dot].allSatisfy(\.isNumber)
        {
            let after = trimmed.index(after: dot)
            if after < trimmed.endIndex, trimmed[after] == " " {
                let num = String(trimmed[..<dot])
                let body = String(trimmed[trimmed.index(after: after)...]).trimmingCharacters(in: .whitespaces)
                blocks.append(.numbered(num: num, text: body))
                idx += 1
                continue
            }
        }
        var para: [String] = [trimmed]
        idx += 1
        while idx < lines.count {
            let t = lines[idx].trimmingCharacters(in: .whitespaces)
            if t.isEmpty || t.hasPrefix("```") || t.hasPrefix("~~~") || t.hasPrefix("# ") || t.hasPrefix("## ")
                || t.hasPrefix("### ") || t.hasPrefix("- ") || t.hasPrefix("* ") || t.hasPrefix("• ")
                || t.hasPrefix("> ")
            {
                break
            }
            para.append(t)
            idx += 1
        }
        let isTable = para.allSatisfy { $0.hasPrefix("|") }
        blocks.append(.paragraph(text: para.joined(separator: isTable ? "\n" : " ")))
    }
    return blocks
}
