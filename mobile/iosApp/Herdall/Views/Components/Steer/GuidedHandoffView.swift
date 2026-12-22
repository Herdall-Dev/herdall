import HerdallShared
import SwiftUI
import UIKit

/// Guided 4-step handoff content (F06):
/// 1. Pause current agent (inline Safe Brake when still running)
/// 2. Choose backup agent
/// 3. Review secret-redacted brief (Copy + Share)
/// 4. Start on your computer in read-only Plan Mode (when supported)
///
/// Embedded directly inside `UnifiedSteerSheet` (.handoff mode) and wrapped by `GuidedHandoffSheet`
/// when opened from Inbox error/handoff alerts or advisory banners.
struct GuidedHandoffContent: View {
    let response: HandoffResponse?
    let liveSession: SessionSnapshot?
    let isBusy: Bool
    let errorMessage: String?
    let canSteer: Bool
    let steeringBusy: Bool
    var remoteHandoffEnabled: Bool = false
    let palette: HerdallPalette
    let onSelectTarget: (AgentKind) -> Void
    var onRequestBrake: (() -> Void)? = nil
    var onLaunchPlanMode: ((AgentKind) -> Void)? = nil
    var onRetry: (() -> Void)? = nil

    @State private var copiedNotice = false

    private var sourceIsRunning: Bool {
        if let liveSession {
            return liveSession.status == .running
        }
        return response?.sourceStillRunning ?? false
    }

    private var sourceBrakePending: Bool {
        liveSession?.brakePending ?? false
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            if isBusy && response == nil {
                HStack(spacing: 10) {
                    ProgressView()
                        .tint(palette.antigravity)
                    Text(L10n.handoffPreparing)
                        .herdallText(.bodySmall)
                        .foregroundStyle(palette.textSecondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(16)
                .background(palette.surface, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            } else if let err = errorMessage, response == nil {
                VStack(alignment: .leading, spacing: 10) {
                    HStack(alignment: .top, spacing: 10) {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .foregroundStyle(palette.waiting)
                            .accessibilityHidden(true)
                        Text(err)
                            .herdallText(.bodySmall)
                            .foregroundStyle(palette.textPrimary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    if let onRetry {
                        Button {
                            HerdallHaptics.tick()
                            onRetry()
                        } label: {
                            Text(L10n.commonRetry)
                                .herdallText(.bodySmall, weight: .semibold)
                                .foregroundStyle(palette.antigravity)
                                .padding(.horizontal, 14)
                                .frame(minHeight: 44)
                                .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                                .overlay(
                                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                                        .strokeBorder(palette.antigravity.opacity(0.4), lineWidth: 1)
                                )
                        }
                        .buttonStyle(InstrumentPressStyle())
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(14)
                .background(palette.surface, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            } else if let resp = response {
                // Step 1: Pause current agent (inline Safe Brake reuse when source is still running)
                if sourceIsRunning || resp.sourceStillRunning {
                    VStack(alignment: .leading, spacing: 10) {
                        Text(L10n.handoffStep1Title)
                            .herdallText(.label, weight: .bold)
                            .foregroundStyle(palette.waiting)

                        if sourceBrakePending {
                            HStack(alignment: .top, spacing: 8) {
                                Image(systemName: "pause.circle.fill")
                                    .foregroundStyle(palette.waiting)
                                    .accessibilityHidden(true)
                                Text(L10n.handoffStep1PausedPending)
                                    .herdallText(.bodySmall, weight: .medium)
                                    .foregroundStyle(palette.textPrimary)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        } else if sourceIsRunning {
                            Text(L10n.handoffStep1Warning(resp.sourceAgent.displayName))
                                .herdallText(.bodySmall)
                                .foregroundStyle(palette.textSecondary)
                                .fixedSize(horizontal: false, vertical: true)

                            if canSteer, let onRequestBrake {
                                Button {
                                    HerdallHaptics.warning()
                                    onRequestBrake()
                                } label: {
                                    HStack(spacing: 6) {
                                        Image(systemName: "pause.circle.fill")
                                            .accessibilityHidden(true)
                                        Text(L10n.handoffStep1PauseCta(resp.sourceAgent.displayName))
                                            .herdallText(.bodySmall, weight: .bold)
                                    }
                                    .foregroundStyle(palette.onError)
                                    .padding(.horizontal, 14)
                                    .frame(maxWidth: .infinity, minHeight: 44)
                                    .background(palette.error, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                                }
                                .disabled(steeringBusy)
                                .buttonStyle(InstrumentPressStyle())
                            }
                        }

                        Text(L10n.handoffStep1ReadonlyNote)
                            .herdallText(.caption)
                            .foregroundStyle(palette.textMuted)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .padding(14)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.waiting.opacity(0.10), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .strokeBorder(palette.waiting.opacity(0.32), lineWidth: 1)
                    )
                }

                // Step 2: Choose backup agent
                if !resp.candidates.isEmpty {
                    VStack(alignment: .leading, spacing: 8) {
                        Text(L10n.handoffStep2Title)
                            .herdallText(.label, weight: .semibold)
                            .foregroundStyle(palette.textMuted)

                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 8) {
                                ForEach(Array(resp.candidates.enumerated()), id: \.offset) { _, cand in
                                    let selected = resp.recommendedTarget == cand.agent
                                    Button {
                                        HerdallHaptics.tick()
                                        onSelectTarget(cand.agent)
                                    } label: {
                                        HStack(spacing: 6) {
                                            Text(cand.displayName)
                                                .herdallText(.bodySmall, weight: .semibold)
                                                .foregroundStyle(selected ? palette.antigravity : palette.textPrimary)
                                            if cand.exhausted {
                                                Text(L10n.handoffStep2Exhausted)
                                                    .herdallText(.caption, weight: .bold, design: .monospaced)
                                                    .monospacedDigit()
                                                    .foregroundStyle(palette.error)
                                            } else if let pct = cand.bindingRemainingPct {
                                                Text("\(pct.intValue)%")
                                                    .herdallText(.counter, weight: .bold)
                                                    .monospacedDigit()
                                                    .foregroundStyle(palette.quotaTone(remainingPct: pct.intValue))
                                            } else {
                                                Text(L10n.handoffStep2Ready)
                                                    .herdallText(.caption, weight: .medium, design: .monospaced)
                                                    .foregroundStyle(palette.textMuted)
                                            }
                                        }
                                        .padding(.horizontal, 12)
                                        .frame(minHeight: 44)
                                        .background(
                                            selected ? palette.antigravity.opacity(0.14) : palette.surface,
                                            in: RoundedRectangle(cornerRadius: 10, style: .continuous)
                                        )
                                        .overlay(
                                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                                .strokeBorder(
                                                    selected ? palette.antigravity.opacity(0.45) : palette.hairline,
                                                    lineWidth: 1
                                                )
                                        )
                                    }
                                    .buttonStyle(InstrumentPressStyle())
                                    .accessibilityAddTraits(selected ? [.isSelected] : [])
                                }
                            }
                        }
                    }
                }

                // Step 3: Review secret-redacted handoff brief
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text(L10n.handoffStep3Title)
                            .herdallText(.label, weight: .semibold)
                            .foregroundStyle(palette.textMuted)
                        Spacer()
                        if isBusy {
                            ProgressView()
                                .scaleEffect(0.75)
                        }
                    }

                    Text(resp.briefMarkdown)
                        .herdallText(.code)
                        .foregroundStyle(palette.textPrimary)
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(14)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 12, style: .continuous)
                                .strokeBorder(palette.hairline, lineWidth: 1)
                        )
                }

                HStack(spacing: 10) {
                    Button {
                        UIPasteboard.general.string = resp.briefMarkdown
                        HerdallHaptics.success()
                        copiedNotice = true
                        DispatchQueue.main.asyncAfter(deadline: .now() + 2.4) {
                            copiedNotice = false
                        }
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: copiedNotice ? "checkmark" : "doc.on.doc")
                                .accessibilityHidden(true)
                            Text(copiedNotice ? L10n.handoffCopiedBrief : L10n.handoffCopyBrief)
                                .herdallText(.body, weight: .semibold)
                                .multilineTextAlignment(.center)
                        }
                        .foregroundStyle(copiedNotice ? palette.onRunning : palette.onAccent)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 10)
                        .frame(maxWidth: .infinity, minHeight: 46)
                        .background(copiedNotice ? palette.running : palette.antigravity, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
                    }
                    .buttonStyle(InstrumentPressStyle())

                    ShareLink(item: resp.briefMarkdown) {
                        Image(systemName: "square.and.arrow.up")
                            // fixed-size glyph: the share icon is centred in a fixed 48 x 46 pt button tile.
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundStyle(palette.textPrimary)
                            .frame(width: 48, height: 46)
                            .background(palette.surface, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 11, style: .continuous)
                                    .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                            )
                    }
                    .accessibilityLabel(L10n.handoffShareBrief)
                }

                // Step 4: Start on your computer in Read-Only Plan Mode
                if remoteHandoffEnabled,
                   let onLaunchPlanMode,
                   let planTarget = resp.recommendedTarget ?? resp.candidates.first?.agent,
                   (planTarget == .claude || planTarget == .codex || planTarget == .gemini)
                {
                    VStack(alignment: .leading, spacing: 8) {
                        Text(L10n.handoffStep4Title)
                            .herdallText(.label, weight: .semibold)
                            .foregroundStyle(palette.textMuted)

                        Button {
                            HerdallHaptics.confirm()
                            onLaunchPlanMode(planTarget)
                        } label: {
                            HStack(spacing: 6) {
                                Image(systemName: "play.fill")
                                    .accessibilityHidden(true)
                                Text(L10n.handoffLaunchPlanCta(planTarget.displayName))
                                    .herdallText(.bodySmall, weight: .semibold)
                                    .multilineTextAlignment(.center)
                            }
                            .foregroundStyle(palette.antigravity)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 10)
                            .frame(maxWidth: .infinity, minHeight: 46)
                            .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 11, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 11, style: .continuous)
                                    .strokeBorder(palette.antigravity.opacity(0.45), lineWidth: 1)
                            )
                        }
                        .disabled(isBusy)
                        .buttonStyle(InstrumentPressStyle())

                        Text(L10n.handoffLaunchPlanHint)
                            .herdallText(.caption)
                            .foregroundStyle(palette.textMuted)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
        }
    }
}

/// Standalone modal sheet wrapper around `GuidedHandoffContent` (opened from Inbox alerts / error CTAs).
struct GuidedHandoffSheet: View {
    let response: HandoffResponse?
    let liveSession: SessionSnapshot?
    let isBusy: Bool
    let errorMessage: String?
    let canSteer: Bool
    let steeringBusy: Bool
    var remoteHandoffEnabled: Bool = false
    let palette: HerdallPalette
    let onSelectTarget: (AgentKind) -> Void
    var onRequestBrake: (() -> Void)? = nil
    var onLaunchPlanMode: ((AgentKind) -> Void)? = nil
    var onRetry: (() -> Void)? = nil
    let onClose: () -> Void

    var body: some View {
        NavigationStack {
            ScrollView(.vertical, showsIndicators: false) {
                GuidedHandoffContent(
                    response: response,
                    liveSession: liveSession,
                    isBusy: isBusy,
                    errorMessage: errorMessage,
                    canSteer: canSteer,
                    steeringBusy: steeringBusy,
                    remoteHandoffEnabled: remoteHandoffEnabled,
                    palette: palette,
                    onSelectTarget: onSelectTarget,
                    onRequestBrake: onRequestBrake,
                    onLaunchPlanMode: onLaunchPlanMode,
                    onRetry: onRetry
                )
                .padding(20)
            }
            .background(palette.canvas.ignoresSafeArea())
            .navigationTitle(L10n.handoffTitle)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.commonDone, action: onClose)
                }
            }
        }
    }
}
