import HerdallShared
import SwiftUI

/// Phase 4 (D3) Active RAM-only low-risk session allow rules audit & 1-tap revoke card.
/// Rendered inside `SessionWorkspaceView` whenever the session has non-expired rules.
struct SessionAllowRulesCard: View {
    let sessionKey: String
    let rules: [ActiveAllowRuleInfo]
    let nowMs: Int64
    let busyKeys: Set<String>
    let palette: HerdallPalette
    let onRevokeRule: (String) -> Void
    let onRevokeAll: () -> Void

    @Environment(\.dynamicTypeSize) private var dynamicTypeSize

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .center, spacing: 8) {
                HStack(spacing: 6) {
                    Image(systemName: "checkmark.shield")
                        .herdallText(.label, weight: .bold)
                        .foregroundStyle(palette.running)
                        .accessibilityHidden(true)
                    Text(L10n.rulesSectionTitle)
                        .herdallText(.label, weight: .bold)
                        .foregroundStyle(palette.textPrimary)
                }
                Spacer(minLength: 8)
                if rules.count >= 2 {
                    let allBusy = busyKeys.contains("\(sessionKey):*")
                    Button {
                        HerdallHaptics.warning()
                        onRevokeAll()
                    } label: {
                        Text(L10n.rulesRevokeAll)
                            .herdallText(.label, weight: .semibold)
                            .foregroundStyle(palette.error)
                            .padding(.horizontal, 10)
                            .frame(minHeight: 44)
                            .contentShape(Rectangle())
                    }
                    .disabled(allBusy)
                    .buttonStyle(.plain)
                }
            }

            Text(L10n.rulesSectionSubtitle)
                .herdallText(.caption)
                .foregroundStyle(palette.textMuted)
                .fixedSize(horizontal: false, vertical: true)

            VStack(spacing: 8) {
                ForEach(Array(rules.enumerated()), id: \.offset) { _, rule in
                    let ruleBusy = busyKeys.contains("\(sessionKey):\(rule.pattern)") || busyKeys.contains("\(sessionKey):*")
                    let remMin = Int(rule.remainingMinutes(nowMs: nowMs))
                    let ruleInfo = VStack(alignment: .leading, spacing: 2) {
                        Text(rule.pattern)
                            .herdallText(.code, weight: .semibold)
                            .foregroundStyle(palette.textPrimary)
                            .lineLimit(2)
                        Text(L10n.rulesExpiresMin(remMin))
                            .herdallText(.caption, design: .monospaced)
                            .monospacedDigit()
                            .foregroundStyle(palette.textMuted)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)

                    let revokeButton = Button {
                        HerdallHaptics.warning()
                        onRevokeRule(rule.pattern)
                    } label: {
                        Group {
                            if ruleBusy {
                                ProgressView()
                                    .tint(palette.error)
                                    .scaleEffect(0.75)
                            } else {
                                Text(L10n.rulesRevoke)
                                    .herdallText(.bodySmall, weight: .semibold)
                                    .lineLimit(1)
                                    .fixedSize(horizontal: true, vertical: false)
                                    .foregroundStyle(palette.error)
                            }
                        }
                        .padding(.horizontal, 12)
                        .frame(minHeight: 44)
                        .background(palette.error.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(palette.error.opacity(0.36), lineWidth: 1)
                        )
                    }
                    .disabled(ruleBusy)
                    .buttonStyle(InstrumentPressStyle())

                    Group {
                        if dynamicTypeSize.isAccessibilitySize {
                            VStack(alignment: .leading, spacing: 8) {
                                ruleInfo
                                revokeButton
                            }
                        } else {
                            HStack(alignment: .center, spacing: 10) {
                                ruleInfo
                                revokeButton
                            }
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(palette.inset, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                }
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .strokeBorder(palette.hairline, lineWidth: 1)
        )
        .padding(.horizontal, 16)
    }
}
