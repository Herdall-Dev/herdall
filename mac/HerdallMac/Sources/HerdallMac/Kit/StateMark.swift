import HerdallMacCore
import SwiftUI

/// Shape and colour for a session's state. The word is always next to it or in the spoken label.
struct StateMark: View {
    let section: InboxSection
    /// A finished result the user has already opened, while it still sits in "Done".
    var isOpened = false
    var size: CGFloat = 16
    @Environment(\.backgroundProminence) private var prominence

    var body: some View {
        Group {
            switch section {
            case .needsYou:
                Circle().fill(Theme.waiting)
                    .overlay { ExclamationShape().fill(Theme.markInk) }
                    .padding(size * 0.03)
            case .failed:
                RoundedRectangle(cornerRadius: size * 0.25, style: .continuous).fill(Theme.failed)
                    .overlay { CrossShape().stroke(Theme.failedInk, style: StrokeStyle(lineWidth: size * 0.12, lineCap: .round)) }
                    .padding(size * 0.06)
            case .done where !isOpened:
                Circle().fill(onSelection ? AnyShapeStyle(.primary) : AnyShapeStyle(Theme.done)).padding(size * 0.2)
            case .working:
                WorkingRing(size: size)
            case .done, .earlier:
                CheckShape().stroke(style: StrokeStyle(lineWidth: size * 0.105, lineCap: .round, lineJoin: .round))
                    .quietInRow()
                    .padding(size * 0.06)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    /// Blue on the blue selection would vanish.
    private var onSelection: Bool { prominence == .increased }
}

private struct WorkingRing: View {
    let size: CGFloat
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.controlActiveState) private var activeState

    private static let turnSeconds = 1.8

    var body: some View {
        // Paused while nobody looks at the window, and with Reduce Motion.
        TimelineView(.animation(minimumInterval: 1 / 30, paused: reduceMotion || activeState == .inactive)) { context in
            let turn = context.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: Self.turnSeconds)
            Circle()
                .trim(from: 0.12, to: 0.88)
                .stroke(style: StrokeStyle(lineWidth: size * 0.115, lineCap: .round))
                .quietInRow()
                .rotationEffect(.degrees(reduceMotion ? 0 : turn / Self.turnSeconds * 360))
                .padding(size * 0.12)
        }
    }
}

private struct ExclamationShape: Shape {
    func path(in rect: CGRect) -> Path {
        var path = Path()
        let width = rect.width * 0.125
        path.addRoundedRect(
            in: CGRect(x: rect.midX - width / 2, y: rect.minY + rect.height * 0.22, width: width, height: rect.height * 0.34),
            cornerSize: CGSize(width: width / 2, height: width / 2)
        )
        let dot = rect.width * 0.15
        path.addEllipse(in: CGRect(x: rect.midX - dot / 2, y: rect.minY + rect.height * 0.64, width: dot, height: dot))
        return path
    }
}

private struct CrossShape: Shape {
    func path(in rect: CGRect) -> Path {
        let inset = rect.insetBy(dx: rect.width * 0.3, dy: rect.height * 0.3)
        var path = Path()
        path.move(to: CGPoint(x: inset.minX, y: inset.minY))
        path.addLine(to: CGPoint(x: inset.maxX, y: inset.maxY))
        path.move(to: CGPoint(x: inset.maxX, y: inset.minY))
        path.addLine(to: CGPoint(x: inset.minX, y: inset.maxY))
        return path
    }
}

struct CheckShape: Shape {
    func path(in rect: CGRect) -> Path {
        var path = Path()
        path.move(to: CGPoint(x: rect.minX + rect.width * 0.14, y: rect.minY + rect.height * 0.55))
        path.addLine(to: CGPoint(x: rect.minX + rect.width * 0.38, y: rect.minY + rect.height * 0.79))
        path.addLine(to: CGPoint(x: rect.minX + rect.width * 0.86, y: rect.minY + rect.height * 0.23))
        return path
    }
}
