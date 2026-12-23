import Foundation

// Agent Markdown split into blocks. `OutcomeText` draws them.

enum MarkdownBlock {
    case heading(level: Int, text: String)
    case paragraph(text: String)
    case bulletList(items: [String])
    case numberedList(items: [(number: String, text: String)])
    case blockquote(lines: [String])
    case horizontalRule
    case codeBlock(language: String?, code: String)
    /// The first row is the header.
    case table(rows: [[String]])
}

enum MarkdownBlockParser {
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
            if isTable, let rows = tableRows(paraLines) {
                blocks.append(.table(rows: rows))
            } else {
                blocks.append(.paragraph(text: paraLines.joined(separator: isTable ? "\n" : " ")))
            }
        }

        return blocks
    }

    /// Nil when the second line is not the "|---|---|" line that makes it a table.
    private static func tableRows(_ lines: [String]) -> [[String]]? {
        let rows = lines.map { line in
            var inner = line.dropFirst()
            if inner.hasSuffix("|") { inner = inner.dropLast() }
            return inner.replacingOccurrences(of: "\\|", with: "\u{0}")
                .split(separator: "|", omittingEmptySubsequences: false)
                .map { $0.replacingOccurrences(of: "\u{0}", with: "|").trimmingCharacters(in: .whitespaces) }
        }
        guard rows.count > 2, rows[1].allSatisfy({ !$0.isEmpty && $0.allSatisfy { "-: ".contains($0) } }) else {
            return nil
        }
        let columns = rows[0].count
        return ([rows[0]] + rows.dropFirst(2)).map { row in
            Array((row + Array(repeating: "", count: columns)).prefix(columns))
        }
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
