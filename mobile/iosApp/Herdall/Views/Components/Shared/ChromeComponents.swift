import HerdallShared
import SwiftUI
import UIKit

struct InstrumentTopBar: View {
    let hostName: String
    let connectionState: ConnectionState
    let paired: Bool
    var hostCount: Int = 1
    var isDemoMode: Bool = false
    var showBoardToggle: Bool = false
    var isBoardMode: Bool = false
    var showFlightLogToggle: Bool = false
    var isFlightLogMode: Bool = false
    var alertCount: Int = 0
    var hasWaitingAlert: Bool = false
    let palette: HerdallPalette
    var onToggleBoard: () -> Void = {}
    var onToggleFlightLog: () -> Void = {}
    var onOpenAlerts: () -> Void = {}
    let onOpenPair: () -> Void
    var onOpenFleetSwitcher: (() -> Void)? = nil
    var onExitDemoAndPair: () -> Void = {}
    let onRetry: () -> Void
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize

    var body: some View {
        let info = statusInfo
        let showFleetChevron = paired && !isDemoMode && hostCount >= 2

        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Button {
                    HerdallHaptics.tick()
                    if isDemoMode {
                        onExitDemoAndPair()
                    } else if info.isReconnecting {
                        onRetry()
                    } else if showFleetChevron {
                        (onOpenFleetSwitcher ?? onOpenPair)()
                    } else {
                        onOpenPair()
                    }
                } label: {
                    // At accessibility sizes the transport tag gives way when it would squeeze the host
                    // name to an ellipsis. The accessibility summary keeps the tag.
                    Group {
                        if dynamicTypeSize.isAccessibilitySize {
                            ViewThatFits(in: .horizontal) {
                                hostLabel(info: info, showFleetChevron: showFleetChevron, showTag: true)
                                hostLabel(info: info, showFleetChevron: showFleetChevron, showTag: false)
                            }
                        } else {
                            hostLabel(info: info, showFleetChevron: showFleetChevron, showTag: true)
                        }
                    }
                    .frame(minHeight: 44, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())
                .accessibilityLabel(
                    showFleetChevron
                        ? "Active host \(info.label), \(hostCount) paired hosts. Double tap to switch hosts."
                        : info.accessibilitySummary
                )
                // Offered the room the trailing controls leave before the spacer takes any.
                .layoutPriority(0.5)

                Spacer(minLength: 4)

                trailingControls
            }
            .padding(.horizontal, 20)
            .padding(.top, 4)
            .padding(.bottom, 8)
            // A single-row bar of fixed-width controls: text scales, capped so the row still fits.
            .dynamicTypeSize(...DynamicTypeSize.accessibility2)

            Rectangle()
                .fill(palette.hairline)
                .frame(height: 1)
        }
    }

    private func hostLabel(
        info: (label: String, transportTag: String?, dotColor: Color, pulsing: Bool, isReconnecting: Bool, accessibilitySummary: String),
        showFleetChevron: Bool,
        showTag: Bool
    ) -> some View {
        HStack(spacing: 8) {
            PulsingStatusDot(color: info.dotColor, shouldPulse: info.pulsing, size: 8)

            Text(info.label)
                .herdallText(.body, weight: .semibold)
                .foregroundStyle(isDemoMode ? palette.antigravity : (info.isReconnecting ? palette.waiting : palette.textPrimary))
                .lineLimit(1)

            if showTag, let tag = info.transportTag {
                Text(tag)
                    .herdallText(.label, weight: .semibold, design: .monospaced)
                    .foregroundStyle(isDemoMode ? palette.antigravity : palette.textMuted)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(
                        isDemoMode ? palette.antigravity.opacity(0.14) : palette.surfaceElevated,
                        in: RoundedRectangle(cornerRadius: 5, style: .continuous)
                    )
                    .fixedSize()
            }

            if showFleetChevron && !info.isReconnecting {
                Image(systemName: "chevron.up.chevron.down")
                    .herdallText(.caption, weight: .semibold)
                    .foregroundStyle(palette.textMuted)
            }

            if info.isReconnecting {
                Image(systemName: "arrow.clockwise")
                    .herdallText(.bodySmall, weight: .semibold)
                    .foregroundStyle(palette.waiting)
            }
        }
    }

    private var trailingControls: some View {
        HStack(spacing: 6) {
            if alertCount > 0 {
                let tint = hasWaitingAlert ? palette.waiting : palette.error
                Button {
                    HerdallHaptics.tick()
                    onOpenAlerts()
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: hasWaitingAlert ? "hand.raised.fill" : "exclamationmark.triangle.fill")
                            .herdallText(.bodySmall, weight: .semibold)
                        Text("\(alertCount)")
                            .herdallText(.code, weight: .bold, design: .monospaced)
                            .monospacedDigit()
                    }
                    // The count never truncates; the host name gives way first.
                    .fixedSize()
                    .foregroundStyle(tint)
                    .padding(.horizontal, 10)
                    .frame(minHeight: 38)
                    .background(tint.opacity(0.14), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .strokeBorder(tint.opacity(0.36), lineWidth: 1)
                    )
                    .frame(minWidth: 44, minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())
                .layoutPriority(1)
                .accessibilityLabel("\(alertCount) \(alertCount == 1 ? "alert" : "alerts") requiring attention")
            }

            if showBoardToggle {
                Button(action: onToggleBoard) {
                    Image(systemName: isBoardMode ? "gauge.with.needle" : "list.bullet.below.rectangle")
                        // fixed-size glyph: a toolbar icon centred in a fixed 38 pt tile, like a navigation bar item.
                        .font(.system(size: 15, weight: .medium))
                        .foregroundStyle(isBoardMode ? palette.antigravity : palette.textSecondary)
                        .frame(width: 38, height: 38)
                        .background(
                            isBoardMode ? palette.antigravity.opacity(0.14) : palette.surface,
                            in: RoundedRectangle(cornerRadius: 10, style: .continuous)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .strokeBorder(
                                    isBoardMode ? palette.antigravity.opacity(0.40) : palette.hairline,
                                    lineWidth: 1
                                )
                        )
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())
                .accessibilityLabel(isBoardMode ? "Instrument focus view" : "All active runs list")
            }

            if showFlightLogToggle {
                Button(action: onToggleFlightLog) {
                    Image(systemName: "chart.bar.xaxis")
                        // fixed-size glyph: a toolbar icon centred in a fixed 38 pt tile, like a navigation bar item.
                        .font(.system(size: 15, weight: .medium))
                        .foregroundStyle(isFlightLogMode ? palette.antigravity : palette.textSecondary)
                        .frame(width: 38, height: 38)
                        .background(
                            isFlightLogMode ? palette.antigravity.opacity(0.14) : palette.surface,
                            in: RoundedRectangle(cornerRadius: 10, style: .continuous)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .strokeBorder(
                                    isFlightLogMode ? palette.antigravity.opacity(0.40) : palette.hairline,
                                    lineWidth: 1
                                )
                        )
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(InstrumentPressStyle())
                .accessibilityLabel(isFlightLogMode ? "Back to live runs" : L10n.settingsDailyActivityTitle)
            }

            Button {
                HerdallHaptics.tick()
                onOpenPair()
            } label: {
                Image(systemName: (paired || isDemoMode) ? "slider.horizontal.3" : "qrcode.viewfinder")
                    // fixed-size glyph: a toolbar icon centred in a fixed 38 pt tile, like a navigation bar item.
                    .font(.system(size: 15, weight: .medium))
                    .foregroundStyle(palette.textSecondary)
                    .frame(width: 38, height: 38)
                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .strokeBorder(palette.hairline, lineWidth: 1)
                    )
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(InstrumentPressStyle())
            .accessibilityLabel((paired || isDemoMode) ? "Host and feature settings" : "Pair Mac with QR code")
        }
        // The trailing controls keep their size; the host name truncates first.
        .layoutPriority(1)
    }

    private var statusInfo: (
        label: String,
        transportTag: String?,
        dotColor: Color,
        pulsing: Bool,
        isReconnecting: Bool,
        accessibilitySummary: String
    ) {
        if isDemoMode {
            return ("Demo Mode", "PAIR", palette.antigravity, true, false, "Demo mode active. Tap to pair your Mac.")
        }
        switch onEnum(of: connectionState) {
        case .connected(let c):
            let display = hostName.isEmpty ? c.host : hostName
            let tag = c.transport.plainDisplayLabel
            return (display, tag, palette.running, true, false, "Connected to \(display) over \(tag). Tap for host settings.")
        case .hostOffline(let off):
            let display = hostName.isEmpty ? off.hostName : hostName
            return (display, "OFFLINE", palette.textMuted, false, false, "\(display) is asleep or offline. Tap for host settings.")
        case .connecting:
            return ("Connecting…", nil, palette.waiting, true, false, "Connecting to host")
        case .reconnecting:
            return ("Reconnecting…", "RETRY", palette.waiting, true, true, "Reconnecting to host. Tap to retry now.")
        case .revoked:
            return ("Access Revoked", "REVOKED", palette.error, false, false, "Device access revoked. Tap to pair again.")
        case .unpaired:
            return ("Herdall", nil, palette.textMuted, false, false, "Not paired yet. Tap to pair your Mac.")
        }
    }
}

struct HostPowerStatusStrip: View {
    let hostName: String
    let power: HostPowerState
    let hasActiveRuns: Bool
    let palette: HerdallPalette

    var body: some View {
        let isWarning = !power.onAc && !power.awakeGuardActive && hasActiveRuns
        let tint = isWarning ? palette.waiting : palette.running
        let pctPart = power.batteryPct.map { " (\($0.intValue)%)" } ?? ""
        let label: String = {
            if power.awakeGuardActive && power.onAc {
                return "\(hostName) · On AC · Awake Guard ON"
            } else if power.awakeGuardActive {
                return "\(hostName) · Battery\(pctPart) · Awake Guard ON"
            } else {
                return "\(hostName) on battery\(pctPart) — may sleep"
            }
        }()

        HStack(spacing: 8) {
            Image(systemName: isWarning ? "battery.25" : "bolt.shield.fill")
                .herdallText(.label, weight: .semibold)
                .foregroundStyle(tint)
            Text(label)
                .herdallText(.label, weight: .semibold)
                .foregroundStyle(tint)
                .lineLimit(2)
            Spacer(minLength: 4)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            tint.opacity(palette.isDark ? 0.12 : 0.09),
            in: RoundedRectangle(cornerRadius: 12, style: .continuous)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .strokeBorder(tint.opacity(0.30), lineWidth: 1)
        )
    }
}

struct CatchUpDigestBanner: View {
    let digest: CatchUpDigest
    let palette: HerdallPalette
    let onDismiss: () -> Void

    @State private var expanded = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Text("WHILE YOU WERE AWAY")
                    .herdallText(.caption, weight: .bold)
                    .tracking(0.6)
                    .foregroundStyle(palette.antigravity)
                Spacer(minLength: 6)
                if !digest.highlights.isEmpty {
                    Button(expanded ? "Hide" : "Details") {
                        expanded.toggle()
                    }
                    .herdallText(.label, weight: .semibold)
                    .foregroundStyle(palette.antigravity)
                    .frame(minHeight: 32)
                    .contentShape(Rectangle())
                }
                Button(action: onDismiss) {
                    Image(systemName: "xmark")
                        .herdallText(.caption, weight: .bold)
                        .foregroundStyle(palette.textMuted)
                        .frame(minWidth: 32, minHeight: 32)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel("Dismiss catch-up summary")
            }

            HStack(spacing: 12) {
                if digest.completedTurns > 0 {
                    Text("\(digest.completedTurns) done").foregroundStyle(palette.running)
                }
                if digest.filesTouchedCount > 0 {
                    Text("\(digest.filesTouchedCount) files").foregroundStyle(palette.textSecondary)
                }
                if digest.waitingCount > 0 {
                    Text("\(digest.waitingCount) waiting").foregroundStyle(palette.waiting)
                }
                if digest.errorCount > 0 {
                    Text("\(digest.errorCount) errors").foregroundStyle(palette.error)
                }
            }
            .herdallText(.counter, weight: .semibold, design: .monospaced)
            .monospacedDigit()
            // Dense count row: scales with text size, capped so the counts stay on one row.
            .dynamicTypeSize(...DynamicTypeSize.accessibility2)

            if expanded && !digest.highlights.isEmpty {
                VStack(alignment: .leading, spacing: 3) {
                    ForEach(digest.highlights, id: \.self) { item in
                        Text("• \(item)")
                            .herdallText(.bodySmall)
                            .foregroundStyle(palette.textSecondary)
                    }
                }
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            palette.antigravity.opacity(palette.isDark ? 0.12 : 0.08),
            in: RoundedRectangle(cornerRadius: 14, style: .continuous)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .strokeBorder(palette.antigravity.opacity(0.28), lineWidth: 1)
        )
    }
}

/// Frameless left-aligned Instrument empty/onboarding state with optional actionable CLI snippet.
struct InstrumentEmptyStage: View {
    let icon: String
    let accent: Color
    let phaseTag: String
    let title: String
    let subtitle: String
    var onboardingSteps: [String] = []
    var statusPillText: String? = nil
    var onStatusPillTap: (() -> Void)? = nil
    var codeHint: String? = nil
    let showSpinner: Bool
    let primaryButtonTitle: String?
    let onPrimaryAction: (() -> Void)?
    let secondaryButtonTitle: String?
    let onSecondaryAction: (() -> Void)?
    let palette: HerdallPalette

    var body: some View {
        ScrollView(.vertical, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 6) {
                    if showSpinner {
                        ProgressView()
                            .tint(accent)
                            .scaleEffect(0.8)
                    } else {
                        Image(systemName: icon)
                            .herdallText(.bodySmall, weight: .semibold)
                            .foregroundStyle(accent)
                    }
                    Text(phaseTag)
                        .herdallText(.bodySmall, weight: .semibold)
                        .tracking(0.7)
                        .foregroundStyle(accent)
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(accent.opacity(0.14), in: RoundedRectangle(cornerRadius: 6, style: .continuous))

                Text(title)
                    .herdallText(.title, weight: .bold)
                    .tracking(-0.6)
                    .foregroundStyle(palette.textPrimary)
                    .padding(.top, 18)

                Text(subtitle)
                    .herdallText(.subheadline)
                    .foregroundStyle(palette.textSecondary)
                    .lineSpacing(4)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.top, 8)

                if !onboardingSteps.isEmpty {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(Array(onboardingSteps.enumerated()), id: \.offset) { idx, step in
                            HStack(alignment: .firstTextBaseline, spacing: 10) {
                                Text("\(idx + 1)")
                                    .herdallText(.counter, weight: .bold)
                                    .foregroundStyle(accent)
                                    .frame(width: 22, height: 22)
                                    .background(accent.opacity(palette.pillTintOpacity), in: Circle())
                                Text(step)
                                    .herdallText(.bodySmall, weight: .medium)
                                    .foregroundStyle(palette.textPrimary)
                                    .lineSpacing(3)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                    }
                    .padding(14)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .strokeBorder(palette.hairline, lineWidth: 1)
                    )
                    .padding(.top, 16)
                }

                if let statusPillText, !statusPillText.isEmpty {
                    let pillBody = HStack(spacing: 8) {
                        PulsingStatusDot(color: palette.running, shouldPulse: true, size: 7)
                        Text(statusPillText)
                            .herdallText(.bodySmall, weight: .medium)
                            .foregroundStyle(palette.running)
                            .multilineTextAlignment(.leading)
                        if onStatusPillTap != nil {
                            Image(systemName: "chevron.right")
                                .herdallText(.caption, weight: .semibold)
                                .foregroundStyle(palette.running)
                                .accessibilityHidden(true)
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 10)
                    .frame(minHeight: 44)
                    .background(palette.running.opacity(0.12), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .strokeBorder(palette.running.opacity(0.32), lineWidth: 1)
                    )

                    if let onStatusPillTap {
                        Button {
                            HerdallHaptics.tick()
                            onStatusPillTap()
                        } label: {
                            pillBody
                        }
                        .buttonStyle(InstrumentPressStyle())
                        .padding(.top, 14)
                    } else {
                        pillBody
                            .padding(.top, 14)
                    }
                }

                if let codeHint, !codeHint.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(L10n.emptyConnectedCodeHintTitle)
                            .herdallText(.label)
                            .tracking(0.7)
                            .foregroundStyle(palette.textMuted)
                        Text(codeHint)
                            .herdallText(.code, weight: .medium, design: .monospaced)
                            .foregroundStyle(palette.textPrimary)
                            .textSelection(.enabled)
                            .padding(.horizontal, 14)
                            .padding(.vertical, 11)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 10, style: .continuous)
                                    .strokeBorder(palette.hairline, lineWidth: 1)
                            )
                    }
                    .padding(.top, 20)
                }

                if let primaryButtonTitle, let onPrimaryAction {
                    Button {
                        HerdallHaptics.tick()
                        onPrimaryAction()
                    } label: {
                        Text(primaryButtonTitle)
                            .herdallText(.subheadline, weight: .semibold)
                            .foregroundStyle(palette.canvas)
                            .multilineTextAlignment(.center)
                            .padding(.vertical, 10)
                            .frame(maxWidth: .infinity)
                            .frame(minHeight: 48)
                            .background(palette.textPrimary, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                    }
                    .buttonStyle(InstrumentPressStyle())
                    .padding(.top, 24)
                }

                if let secondaryButtonTitle, let onSecondaryAction {
                    Button {
                        HerdallHaptics.tick()
                        onSecondaryAction()
                    } label: {
                        Text(secondaryButtonTitle)
                            .herdallText(.body, weight: .semibold)
                            .foregroundStyle(palette.textSecondary)
                            .multilineTextAlignment(.center)
                            .padding(.vertical, 10)
                            .frame(maxWidth: .infinity)
                            .frame(minHeight: 44)
                            .background(palette.surface, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 12, style: .continuous)
                                    .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                            )
                    }
                    .buttonStyle(InstrumentPressStyle())
                    .padding(.top, 10)
                }
            }
            .padding(.horizontal, 24)
            .padding(.top, 36)
            .padding(.bottom, 32)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .scrollBounceBehavior(.basedOnSize)
    }
}

/// Hairline Instrument list view for multi-harness overview.
// MARK: - Pull Request Chip, Repository Sections

