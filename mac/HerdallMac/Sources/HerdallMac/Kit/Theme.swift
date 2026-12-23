import AppKit
import SwiftUI

/// The few colours that are ours. Text, backgrounds and controls use the system's.
enum Theme {
    /// The primary button. White text on it reaches 4.7:1 in both appearances.
    static let action = dynamic(light: 0x0A63D1, dark: 0x1F6FE5)
    static let waiting = dynamic(light: 0xF5A30A, dark: 0xF7B32B)
    static let failed = dynamic(light: 0xC4271B, dark: 0xFF7B70)
    static let done = dynamic(light: 0x0A63D1, dark: 0x4D9BFF)
    /// Ink on the waiting mark, and on the failed mark in the dark.
    static let markInk = Color(red: 0.13, green: 0.09, blue: 0)
    static let failedInk = dynamic(light: 0xFFFFFF, dark: 0x3A0905)

    /// Secondary text at AA contrast. The system's secondary label is lighter than that.
    static let quiet = dynamic(light: 0x5F5F67, dark: 0xA9A9B1, lightContrast: 0x3C3C43, darkContrast: 0xD6D6DC)
    /// Text that warns: low limits, something left to do.
    static let warningText = dynamic(light: 0x8F4A00, dark: 0xFFBF52)
    static let failedText = dynamic(light: 0xB3261E, dark: 0xFF8A80)

    static let addedText = dynamic(light: 0x1A7F37, dark: 0x6FD587, lightContrast: 0x0F5323)
    static let removedText = dynamic(light: 0xB3261E, dark: 0xFF8A80)
    static let addedFill = dynamic(light: 0xE3F5E6, dark: 0x1D3524)
    static let removedFill = dynamic(light: 0xFDEAEA, dark: 0x432526)
    static let codeFill = dynamic(light: 0xFFFFFF, dark: 0x1E1E20)

    private static func dynamic(light: Int, dark: Int, lightContrast: Int? = nil, darkContrast: Int? = nil) -> Color {
        Color(nsColor: NSColor(name: nil) { appearance in
            switch appearance.bestMatch(from: [
                .aqua, .darkAqua, .accessibilityHighContrastAqua, .accessibilityHighContrastDarkAqua,
            ]) {
            case .darkAqua: return NSColor(hex: dark)
            case .accessibilityHighContrastDarkAqua: return NSColor(hex: darkContrast ?? dark)
            case .accessibilityHighContrastAqua: return NSColor(hex: lightContrast ?? light)
            default: return NSColor(hex: light)
            }
        })
    }
}

extension View {
    /// `Theme.quiet` for text and marks in a list row; on the coloured selection the same white as the title.
    func quietInRow() -> some View { modifier(QuietInRow()) }
}

/// A view of its own, because the list sets the prominence only below the row's outermost view.
private struct QuietInRow: ViewModifier {
    @Environment(\.backgroundProminence) private var prominence

    func body(content: Content) -> some View {
        content.foregroundStyle(prominence == .increased ? AnyShapeStyle(.primary) : AnyShapeStyle(Theme.quiet))
    }
}

private extension NSColor {
    convenience init(hex: Int) {
        self.init(
            srgbRed: CGFloat((hex >> 16) & 0xFF) / 255,
            green: CGFloat((hex >> 8) & 0xFF) / 255,
            blue: CGFloat(hex & 0xFF) / 255,
            alpha: 1
        )
    }
}
