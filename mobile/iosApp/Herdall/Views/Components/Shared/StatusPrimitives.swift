import HerdallShared
import SwiftUI
import UIKit

enum HerdallHaptics {
    static func tick() {
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
    }

    static func confirm() {
        UIImpactFeedbackGenerator(style: .medium).impactOccurred()
    }

    static func success() {
        UINotificationFeedbackGenerator().notificationOccurred(.success)
    }

    static func warning() {
        UINotificationFeedbackGenerator().notificationOccurred(.warning)
    }

    static func error() {
        UINotificationFeedbackGenerator().notificationOccurred(.error)
    }
}

/// Tactile hardware-instrument press feedback (0.96 scale, 150ms ease-out; respects Reduce Motion).
struct InstrumentPressStyle: ButtonStyle {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed && !reduceMotion ? 0.96 : 1.0)
            .opacity(configuration.isPressed && reduceMotion ? 0.76 : 1.0)
            .animation(.easeOut(duration: 0.15), value: configuration.isPressed)
    }
}

struct PulsingStatusDot: View {
    let color: Color
    let shouldPulse: Bool
    var size: CGFloat = 8

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var dimmed = false

    var body: some View {
        let activePulse = shouldPulse && !reduceMotion
        Circle()
            .fill(color)
            .frame(width: size, height: size)
            .opacity(activePulse && dimmed ? 0.42 : 1.0)
            .animation(
                activePulse ? .easeInOut(duration: 1.1).repeatForever(autoreverses: true) : .default,
                value: dimmed
            )
            .onAppear {
                dimmed = activePulse
            }
            .onChange(of: activePulse) { _, next in
                dimmed = next
            }
            .accessibilityHidden(true)
    }
}

/// Non-color-only status indicator pairing shape + semantics for colorblind accessibility.
struct InstrumentStatusIcon: View {
    let status: SessionStatus
    let isCompleted: Bool
    let color: Color
    var size: CGFloat = 11

    var body: some View {
        Group {
            if isCompleted {
                Image(systemName: "checkmark")
                    // fixed-size glyph: the status mark swaps with fixed-size dots of the same footprint, so all variants share one size.
                    .font(.system(size: size, weight: .bold))
                    .foregroundStyle(color)
            } else {
                switch status {
                case .waitingInput:
                    Image(systemName: "hand.raised.fill")
                        // fixed-size glyph: same footprint as the checkmark above.
                        .font(.system(size: size, weight: .semibold))
                        .foregroundStyle(color)
                case .error:
                    Image(systemName: "exclamationmark.triangle.fill")
                        // fixed-size glyph: same footprint as the checkmark above.
                        .font(.system(size: size, weight: .semibold))
                        .foregroundStyle(color)
                case .stale:
                    Image(systemName: "clock.badge.exclamationmark")
                        // fixed-size glyph: same footprint as the checkmark above.
                        .font(.system(size: size, weight: .semibold))
                        .foregroundStyle(color)
                case .running:
                    PulsingStatusDot(color: color, shouldPulse: true, size: max(7, size - 3))
                case .idle, .ended:
                    Circle()
                        .fill(color)
                        .frame(width: max(6, size - 4), height: max(6, size - 4))
                }
            }
        }
        .accessibilityHidden(true)
    }
}

struct AgentMark: View {
    var glyph: AgentBrandGlyph? = nil
    let shortTag: String
    let tint: Color
    var boxSize: CGFloat = 34
    var iconSize: CGFloat = 18
    var cornerRadius: CGFloat = 9

    var body: some View {
        ZStack {
            if let glyph {
                AgentBrandIconView(glyph: glyph, tint: tint, size: iconSize)
            } else {
                Text(shortTag)
                    // fixed-size glyph: the monogram is centred in a fixed boxSize tile that matches the brand-icon variant.
                    .font(.system(size: max(10, boxSize * 0.35), weight: .bold, design: .monospaced))
                    .foregroundStyle(tint)
            }
        }
        .frame(width: boxSize, height: boxSize)
        .background(tint.opacity(0.14), in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                .strokeBorder(tint.opacity(0.30), lineWidth: 1)
        )
        .accessibilityHidden(true)
    }
}

struct SessionAgentInlineGlyph: View {
    let session: SessionSnapshot
    let tint: Color
    var size: CGFloat = 13

    var body: some View {
        if let glyph = AgentBrandGlyph.resolve(
            agentRaw: session.agent.name,
            surfaceRaw: session.surface.name,
            harnessName: session.harnessDisplayName
        ) {
            AgentBrandIconView(glyph: glyph, tint: tint, size: size)
        } else {
            Text(session.harnessBadge)
                .herdallFont(max(10, size - 1.5), weight: .bold, design: .monospaced)
                .foregroundStyle(tint)
        }
    }
}

struct StageSubtitleRow: View {
    let session: SessionSnapshot
    let palette: HerdallPalette
    var showGlyph: Bool = true
    var glyphSize: CGFloat = 13.5
    var fontSize: CGFloat = 12.5
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize

    private var accessibilitySummary: String {
        var parts = [session.stageSubtitleAgent]
        if let branch = session.stageSubtitleBranch {
            if let node = session.run?.currentNode?.trimmingCharacters(in: .whitespacesAndNewlines),
               !node.isEmpty, node == branch
            {
                parts.append("node \(branch)")
            } else if let git = session.gitBranch?.trimmingCharacters(in: .whitespacesAndNewlines),
                      !git.isEmpty, git == branch
            {
                parts.append("branch \(branch)")
            } else {
                parts.append(branch)
            }
        }
        if let model = session.stageSubtitleModel {
            parts.append("model \(model)")
        }
        return parts.joined(separator: ", ")
    }

    var body: some View {
        Group {
            if dynamicTypeSize.isAccessibilitySize {
                stackedBody
            } else {
                inlineBody
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(accessibilitySummary)
    }

    /// Accessibility sizes: one fact per line, so the branch and model are never squeezed to a letter.
    private var stackedBody: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 5) {
                if showGlyph {
                    SessionAgentInlineGlyph(
                        session: session,
                        tint: palette.sessionAccent(session),
                        size: glyphSize
                    )
                }
                Text(session.stageSubtitleAgent)
                    .herdallFont(fontSize, weight: .medium)
                    .foregroundStyle(palette.textMuted)
                    .lineLimit(1)
            }
            if let branch = session.stageSubtitleBranch {
                Text(branch)
                    .herdallFont(fontSize, weight: .medium)
                    .foregroundStyle(palette.textMuted)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            if let model = session.stageSubtitleModel {
                Text(model)
                    .herdallText(.label, weight: .medium, design: .monospaced)
                    .monospacedDigit()
                    .foregroundStyle(palette.textMuted)
                    .lineLimit(1)
            }
        }
    }

    private var inlineBody: some View {
        HStack(spacing: 5) {
            if showGlyph {
                SessionAgentInlineGlyph(
                    session: session,
                    tint: palette.sessionAccent(session),
                    size: glyphSize
                )
            }

            Text(session.stageSubtitleAgent)
                .herdallFont(fontSize, weight: .medium)
                .foregroundStyle(palette.textMuted)
                .lineLimit(1)
                .layoutPriority(3)

            if let branch = session.stageSubtitleBranch {
                Text("·")
                    .herdallFont(fontSize, weight: .medium)
                    .foregroundStyle(palette.textMuted)
                    .fixedSize(horizontal: true, vertical: false)
                    .layoutPriority(2)
                    .accessibilityHidden(true)
                Text(branch)
                    .herdallFont(fontSize, weight: .medium)
                    .foregroundStyle(palette.textMuted)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .layoutPriority(2)
            }

            if let model = session.stageSubtitleModel {
                Text("·")
                    .herdallFont(fontSize, weight: .medium)
                    .foregroundStyle(palette.textMuted)
                    .fixedSize(horizontal: true, vertical: false)
                    .layoutPriority(1)
                    .accessibilityHidden(true)
                Text(model)
                    .herdallText(.label, weight: .medium, design: .monospaced)
                    .monospacedDigit()
                    .foregroundStyle(palette.textMuted)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .layoutPriority(1)
            }
        }
    }
}

/// Small approval-posture badge ("Edits auto-approved", "Approvals off", ...). Renders nothing for
/// the default "Approvals on" posture. The icon and text carry the state, not the tint alone.
struct ApprovalPosturePill: View {
    let session: SessionSnapshot
    let palette: HerdallPalette

    var body: some View {
        if let label = session.approvalPostureBadge {
            let ungated = session.isRemoteApprovalOff
            let tint = ungated ? palette.waiting : palette.textSecondary
            HStack(spacing: 3) {
                Image(systemName: ungated ? "shield.slash" : "shield.lefthalf.filled")
                    .font(.caption2.weight(.bold))
                    .accessibilityHidden(true)
                Text(label)
                    .font(.caption2.weight(.bold).monospaced())
                    .textCase(.uppercase)
                    .lineLimit(1)
            }
            .foregroundStyle(tint)
            .padding(.horizontal, 5.5)
            .padding(.vertical, 2)
            .background(tint.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
            .fixedSize()
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Approval mode: \(label)")
        }
    }
}



/// Pull/merge request chip: "PR #1234 · Approved" (or "MR !1234"). When the shared model returns an
/// `https://` `openableUrl` (LAN only), the chip is a 44pt link that opens the system browser;
/// otherwise it is static text with no button or link trait. The review state is always spelled
/// out, so its tint is never the only signal. At large text sizes the state moves under the number,
/// then wraps, instead of truncating; the full text is always in the accessibility label.
struct PullRequestChip: View {
    let pullRequest: PullRequestInfo
    let palette: HerdallPalette

    var body: some View {
        if let chipText = pullRequest.chipText {
            let label = pullRequest.accessibilityLabel ?? chipText
            if let raw = pullRequest.openableUrl, let url = URL(string: raw) {
                Link(destination: url) {
                    chipBody(chipText: chipText, isLink: true)
                        .frame(minHeight: 44, alignment: .leading)
                        .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())
                .accessibilityLabel(label)
                .accessibilityHint("Opens in your browser")
                // Voice Control matches spoken names against the label, so also accept the visible
                // text ("Tap PR 1234"), keeping the spoken VoiceOver label above.
                .accessibilityInputLabels(inputLabels(label: label, chipText: chipText))
            } else {
                chipBody(chipText: chipText, isLink: false)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(label)
            }
        }
    }

    /// The VoiceOver label first, then the visible chip text with and without the review state.
    private func inputLabels(label: String, chipText: String) -> [Text] {
        var labels: [String] = [label]
        for candidate in [pullRequest.fullText ?? chipText, chipText] where !labels.contains(candidate) {
            labels.append(candidate)
        }
        return labels.map { Text($0) }
    }

    private var stateTint: Color {
        switch pullRequest.reviewStateKind {
        case .approved: return palette.running
        case .changesRequested: return palette.waiting
        default: return palette.textSecondary
        }
    }

    private func chipBody(chipText: String, isLink: Bool) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Image(systemName: "arrow.triangle.pull")
                .herdallText(.caption, weight: .semibold)
                .foregroundStyle(palette.textSecondary)
                .accessibilityHidden(true)
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline, spacing: 5) {
                    numberText(chipText)
                    if let state = pullRequest.reviewStateLabel {
                        Text("·")
                            .herdallText(.label, weight: .medium)
                            .foregroundStyle(palette.textMuted)
                        stateText(state)
                    }
                }
                .lineLimit(1)
                VStack(alignment: .leading, spacing: 2) {
                    numberText(chipText)
                        .lineLimit(1)
                    if let state = pullRequest.reviewStateLabel {
                        stateText(state)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            if isLink {
                Image(systemName: "arrow.up.forward")
                    .herdallText(.caption, weight: .semibold)
                    .foregroundStyle(palette.textMuted)
                    .accessibilityHidden(true)
            }
        }
        .padding(.horizontal, 9)
        .padding(.vertical, 5)
        .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
        )
    }

    private func numberText(_ chipText: String) -> some View {
        Text(chipText)
            .herdallText(.counter, weight: .semibold, design: .monospaced)
            .monospacedDigit()
            .foregroundStyle(palette.textPrimary)
    }

    private func stateText(_ state: String) -> some View {
        Text(state)
            .herdallText(.bodySmall, weight: .semibold)
            .foregroundStyle(stateTint)
    }
}

/// Repository section header in the Sessions tab, matching Inbox's lightweight section headers.
struct RepositorySectionHeader: View {
    let group: ProjectSessionGroup
    let palette: HerdallPalette

    var body: some View {
        let count = group.sessions.count
        HStack(alignment: .center, spacing: 6) {
            Image(systemName: "folder.fill")
                .herdallText(.caption, weight: .semibold)
                .foregroundStyle(palette.textMuted)
            Text(group.projectName)
                .herdallText(.label, weight: .bold)
                .foregroundStyle(palette.textSecondary)
                .lineLimit(1)
                .truncationMode(.middle)
            Text("\(count)")
                .herdallText(.counter, weight: .bold)
                .monospacedDigit()
                .foregroundStyle(palette.textPrimary)
                .padding(.horizontal, 7)
                .padding(.vertical, 2)
                .background(palette.surfaceElevated, in: Capsule())
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 4)
        .padding(.top, 4)
        .padding(.bottom, 2)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(group.projectName), \(count)")
        .accessibilityAddTraits(.isHeader)
    }
}

