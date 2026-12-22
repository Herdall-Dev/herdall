import AppKit
import HerdallMacCore
import SwiftUI

/// Detachable always-on-top compact Instrument Mini HUD.
struct FloatingHudView: View {
    var onClose: (() -> Void)? = nil

    @Environment(MacAppModel.self) private var model
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let palette = MacPalette.forScheme(colorScheme)
        let sessions = model.missionState.stageSessions
        let focused = sessions.first(where: { $0.sessionKey == model.selectedSessionKey }) ?? sessions.first

        VStack(spacing: 0) {
            // Compact Top Strip
            HStack(spacing: 7) {
                if let focused {
                    let statusTone = focused.isCompletedState ? palette.running : palette.statusColor(focused.status)
                    HStack(spacing: 5) {
                        MacInstrumentStatusIcon(
                            status: focused.status,
                            isCompleted: focused.isCompletedState,
                            color: statusTone,
                            size: 10
                        )
                        Text(focused.stagePhaseLabel)
                            .font(.system(size: 10.5, weight: .bold))
                            .tracking(0.6)
                            .foregroundStyle(statusTone)
                    }
                    .padding(.horizontal, 7)
                    .padding(.vertical, 3)
                    .background(statusTone.opacity(0.14), in: RoundedRectangle(cornerRadius: 5, style: .continuous))

                    MacAgentTileMark(
                        agent: focused.agent,
                        surface: focused.surface,
                        harnessName: focused.harnessDisplayName,
                        fallbackTag: focused.harnessBadge,
                        tint: palette.sessionAccent(focused),
                        boxSize: 20,
                        iconSize: 12,
                        cornerRadius: 5
                    )
                } else {
                    MacPulsingDot(color: palette.running, active: true, size: 7)
                    Text("Herdall")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                }

                Spacer()

                if let focused, !focused.isCustomRun {
                    Button {
                        model.focusAgentApp(for: focused)
                    } label: {
                        Image(systemName: "arrow.up.forward.app")
                            .font(.system(size: 11.5, weight: .semibold))
                            .foregroundStyle(palette.textSecondary)
                            .frame(width: 24, height: 24)
                            .background(palette.surface, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 6, style: .continuous)
                                    .strokeBorder(palette.hairline, lineWidth: 1)
                            )
                    }
                    .buttonStyle(MacInstrumentPressStyle())
                    .help("Focus \(focused.agent.displayName)")
                }

                Button {
                    if let onClose {
                        onClose()
                    } else {
                        dismiss()
                    }
                } label: {
                    Image(systemName: "xmark")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundStyle(palette.textMuted)
                        .frame(width: 24, height: 24)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 6, style: .continuous)
                                .strokeBorder(palette.hairline, lineWidth: 1)
                        )
                }
                .buttonStyle(MacInstrumentPressStyle())
                .help("Close Mini HUD")
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)

            Rectangle().fill(palette.hairline).frame(height: 1)

            // Main Mini Telemetry Body
            if let focused {
                let statusTone = focused.isCompletedState ? palette.running : palette.statusColor(focused.status)
                VStack(alignment: .leading, spacing: 0) {
                    HStack(alignment: .firstTextBaseline) {
                        if let heroVal = focused.dialHeroValue {
                            Text(heroVal)
                                .font(.system(size: 36, weight: .bold))
                                .monospacedDigit()
                                .tracking(-1.2)
                                .foregroundStyle(palette.textPrimary)
                                .contentTransition(.numericText())
                                .lineLimit(1)
                        } else if focused.isCompletedState {
                            Text("DONE")
                                .font(.system(size: 34, weight: .bold))
                                .tracking(-1.0)
                                .foregroundStyle(palette.running)
                        } else if focused.status.isActive {
                            MacLiveClockText(sinceMs: focused.timerAnchorMs)
                                .font(.system(size: 36, weight: .bold))
                                .tracking(-1.2)
                                .foregroundStyle(palette.textPrimary)
                        } else {
                            MacRelativeAgeText(timestampMs: focused.timerAnchorMs)
                                .font(.system(size: 34, weight: .bold))
                                .tracking(-1.0)
                                .foregroundStyle(statusTone)
                        }

                        Spacer(minLength: 6)

                        if focused.dialHeroValue != nil {
                            MacLiveClockText(sinceMs: focused.totalElapsedAnchorMs)
                                .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                                .foregroundStyle(palette.textSecondary)
                        }
                    }

                    Text(focused.displayTitle)
                        .font(.system(size: 15.5, weight: .semibold))
                        .tracking(-0.3)
                        .foregroundStyle(palette.textPrimary)
                        .lineLimit(1)
                        .padding(.top, 6)

                    Text(focused.stageCaptionLine)
                        .font(.system(size: 12, weight: focused.status.isAttentionRequired ? .medium : .regular))
                        .foregroundStyle(focused.status.isAttentionRequired ? statusTone : palette.textSecondary)
                        .lineSpacing(2.5)
                        .lineLimit(2)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.top, 3)

                    Spacer(minLength: 10)

                    MacInstrumentStageBar(
                        stages: focused.instrumentStages,
                        statusColor: statusTone,
                        palette: palette
                    )
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 12)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            } else {
                VStack(alignment: .leading, spacing: 6) {
                    Text("All quiet")
                        .font(.system(size: 17, weight: .bold))
                        .foregroundStyle(palette.textPrimary)
                    Text("Listening for agents and loops on this Mac.")
                        .font(.system(size: 12.5))
                        .foregroundStyle(palette.textSecondary)
                }
                .padding(16)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            }

            // Compact bottom switcher strip when 2+ runs exist
            if sessions.count > 1 {
                Rectangle().fill(palette.hairline).frame(height: 1)

                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 5) {
                        ForEach(sessions.prefix(6), id: \.sessionKey) { sess in
                            let isSelected = sess.sessionKey == focused?.sessionKey
                            let tone = sess.isCompletedState ? palette.running : palette.statusColor(sess.status)
                            Button {
                                withAnimation(.spring(duration: 0.25, bounce: 0)) {
                                    model.selectedSessionKey = sess.sessionKey
                                }
                            } label: {
                                HStack(spacing: 5) {
                                    MacInstrumentStatusIcon(
                                        status: sess.status,
                                        isCompleted: sess.isCompletedState,
                                        color: tone,
                                        size: 8.5
                                    )
                                    MacAgentInlineGlyph(
                                        session: sess,
                                        tint: palette.sessionAccent(sess),
                                        size: 11.5
                                    )
                                    Text(sess.instrumentCompactStat)
                                        .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                                        .monospacedDigit()
                                        .foregroundStyle(isSelected ? palette.textPrimary : palette.textMuted)
                                }
                                .padding(.horizontal, 8)
                                .padding(.vertical, 5)
                                .background(
                                    isSelected ? palette.surface : Color.clear,
                                    in: RoundedRectangle(cornerRadius: 7, style: .continuous)
                                )
                                .overlay(
                                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                                        .strokeBorder(isSelected ? palette.hairlineStrong : Color.clear, lineWidth: 1)
                                )
                            }
                            .buttonStyle(MacInstrumentPressStyle())
                            .help(sess.displayTitle)
                        }
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                }
                .background(palette.inset)
            }
        }
        .background(palette.canvas)
        .frame(width: 312, height: sessions.count > 1 ? 268 : 232)
        .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
        )
    }
}
