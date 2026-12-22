import HerdallShared
import SwiftUI

/// Phase 2 simplified action strip (F05): 1 primary contextual action (`Steer` / `Reply` / `Hand off`),
/// a `Log` shortcut, and a native `Menu` (`More actions`) for secondary controls.
struct SessionActionBar: View {
    let session: SessionSnapshot
    let palette: HerdallPalette
    var postItOpen: Bool = false
    var showHandoff: Bool = true
    let onPrimaryAction: () -> Void
    let onOpenLog: () -> Void
    let onPin: () -> Void
    let onMute: () -> Void
    var onWatchToggle: (() -> Void)? = nil
    var onRequestHandoff: (() -> Void)? = nil
    let onDismiss: () -> Void

    private var primaryTitle: String {
        if session.status == .error { return L10n.actionHandoff }
        if session.isCompletedState || session.status == .idle { return L10n.actionReply }
        return L10n.actionSteer
    }

    private var primaryIcon: String {
        if session.status == .error { return "arrow.left.arrow.right" }
        if session.isCompletedState || session.status == .idle { return "text.bubble" }
        return "note.text.badge.plus"
    }

    private var primaryActive: Bool {
        session.status != .error && (postItOpen || session.pendingSteeringCount > 0 || session.brakePending)
    }

    var body: some View {
        VStack(spacing: 0) {
            Rectangle()
                .fill(palette.hairline)
                .frame(height: 1)

            HStack(spacing: 8) {
                Button {
                    HerdallHaptics.tick()
                    onPrimaryAction()
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: primaryIcon)
                            .herdallText(.bodySmall, weight: .semibold)
                            .accessibilityHidden(true)
                        Text(primaryTitle)
                            .herdallText(.body, weight: .semibold)
                            .lineLimit(1)
                            .minimumScaleFactor(0.85)
                    }
                    .foregroundStyle(primaryActive ? palette.antigravity : palette.onAccent)
                    .padding(.horizontal, 14)
                    .frame(maxWidth: .infinity, minHeight: 44)
                    .background(
                        primaryActive ? palette.antigravity.opacity(0.16) : palette.antigravity,
                        in: RoundedRectangle(cornerRadius: 11, style: .continuous)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 11, style: .continuous)
                            .strokeBorder(
                                primaryActive ? palette.antigravity.opacity(0.45) : Color.clear,
                                lineWidth: 1
                            )
                    )
                    .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())

                Button {
                    HerdallHaptics.tick()
                    onOpenLog()
                } label: {
                    Text(L10n.actionLog)
                        .herdallText(.body, weight: .semibold)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                        .foregroundStyle(palette.textPrimary)
                        .padding(.horizontal, 14)
                        .frame(minHeight: 44)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 11, style: .continuous)
                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                        )
                        .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())
                .fixedSize(horizontal: true, vertical: false)
                .layoutPriority(1)
                .accessibilityLabel("Inspect full log for \(session.displayTitle)")

                Menu {
                    Button {
                        HerdallHaptics.tick()
                        onPin()
                    } label: {
                        Label(
                            session.pinned ? L10n.actionUnpin : L10n.actionPin,
                            systemImage: session.pinned ? "pin.slash" : "pin"
                        )
                    }

                    Button {
                        HerdallHaptics.tick()
                        onMute()
                    } label: {
                        Label(
                            session.muted ? L10n.actionUnmute : L10n.actionMute,
                            systemImage: session.muted ? "bell" : "bell.slash"
                        )
                    }

                    if let onWatchToggle, session.status.isActive {
                        Button {
                            HerdallHaptics.tick()
                            onWatchToggle()
                        } label: {
                            Label(
                                session.watched ? L10n.actionUnwatch : L10n.actionWatch,
                                systemImage: session.watched ? "bell.slash" : "bell.badge"
                            )
                        }
                    }

                    if showHandoff, let onRequestHandoff, session.status != .error {
                        Button {
                            HerdallHaptics.tick()
                            onRequestHandoff()
                        } label: {
                            Label(L10n.actionHandoff, systemImage: "arrow.left.arrow.right")
                        }
                    }

                    if session.canDismiss {
                        Divider()
                        Button(role: .destructive) {
                            HerdallHaptics.confirm()
                            onDismiss()
                        } label: {
                            Label(L10n.actionClear, systemImage: "xmark.circle")
                        }
                    }
                } label: {
                    Image(systemName: "ellipsis")
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                        .frame(width: 44, height: 44)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 11, style: .continuous)
                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                        )
                        .contentShape(Rectangle())
                }
                .accessibilityLabel(L10n.actionMore)
                .fixedSize()
                .layoutPriority(1)
            }
            .dynamicTypeSize(...DynamicTypeSize.accessibility2)
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            .background(palette.canvas)
        }
    }
}
