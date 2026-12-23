import HerdallMacCore
import SwiftUI

/// A diff, whole: every line is there, long ones scroll sideways, long diffs scroll in their box.
struct DiffView: View {
    let lines: [DiffLine]
    var maxHeight: CGFloat = 260

    init(diff: String, maxHeight: CGFloat = 260) {
        let parsed = DiffLine.parse(diff)
        // The first range line says nothing the file name does not.
        lines = parsed.first?.kind == .hunk ? Array(parsed.dropFirst()) : parsed
        self.maxHeight = maxHeight
    }

    var body: some View {
        CodeBox(maxHeight: maxHeight, inset: 0) {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                    HStack(spacing: 8) {
                        Text(sign(line)).frame(width: 9).foregroundStyle(ink(line))
                        Text(line.text.isEmpty ? " " : line.text)
                            .foregroundStyle(line.kind == .hunk ? Theme.quiet : .primary)
                        Spacer(minLength: 10)
                    }
                    .padding(.leading, 9)
                    .padding(.vertical, 1.5)
                    .background(fill(line))
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(spoken(line))
                }
            }
        }
        .accessibilityLabel("Changes")
    }

    private func sign(_ line: DiffLine) -> String {
        switch line.kind {
        case .added: return "+"
        case .removed: return "\u{2212}"
        case .context, .hunk: return " "
        }
    }

    private func ink(_ line: DiffLine) -> Color {
        switch line.kind {
        case .added: return Theme.addedText
        case .removed: return Theme.removedText
        case .context, .hunk: return Theme.quiet
        }
    }

    private func fill(_ line: DiffLine) -> Color {
        switch line.kind {
        case .added: return Theme.addedFill
        case .removed: return Theme.removedFill
        case .context, .hunk: return .clear
        }
    }

    private func spoken(_ line: DiffLine) -> String {
        switch line.kind {
        case .added: return "Added: \(line.text)"
        case .removed: return "Removed: \(line.text)"
        case .context: return line.text
        case .hunk: return "Next part"
        }
    }
}

/// A command or other code, whole and selectable.
struct CommandView: View {
    let text: String
    var maxHeight: CGFloat = 200

    var body: some View {
        CodeBox(maxHeight: maxHeight, inset: 9) {
            Text(text).textSelection(.enabled)
        }
    }
}

/// Fills the width, grows with its content up to `maxHeight`, then scrolls.
private struct CodeBox<Content: View>: View {
    let maxHeight: CGFloat
    let inset: CGFloat
    @ViewBuilder let content: Content
    @State private var width: CGFloat = 0
    @State private var height: CGFloat = 0

    var body: some View {
        ScrollView([.horizontal, .vertical]) {
            content
                .font(.subheadline.monospaced())
                .padding(inset)
                .frame(minWidth: width, alignment: .leading)
                .fixedSize()
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
        }
        .scrollBounceBehavior(.basedOnSize, axes: [.horizontal, .vertical])
        .frame(height: min(max(height, 18), maxHeight))
        .frame(maxWidth: .infinity)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .background(Theme.codeFill)
        .clipShape(.rect(cornerRadius: 7))
        .overlay { RoundedRectangle(cornerRadius: 7).strokeBorder(.separator, lineWidth: 1) }
    }
}
