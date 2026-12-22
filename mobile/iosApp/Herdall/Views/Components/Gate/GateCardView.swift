import HerdallShared
import SwiftUI
import UIKit

// MARK: - Phase 3 + 4A + 4B: Opt-In Permission Approval Card (Diff, Plan, Risk, Session Rules, Questions, Deny & Steer + Voice)

struct InstrumentGateCard: View {
    let gate: PendingGateInfo
    let isBusy: Bool
    let palette: HerdallPalette
    /// Display name of the paired computer (already resolved via `hostDisplayName`).
    var hostName: String = ""
    /// A "More time" request is in flight for this gate (separate from `isBusy`).
    var isExtendBusy: Bool = false
    /// "More time": nil hides the button (e.g. no extend RPC wired).
    var onExtend: (() -> Void)? = nil
    let onDecide: (GateDecision, String?, [String: String]?, Bool) -> Void

    @State private var showSteerDrawer = false
    @State private var steerReason = ""
    @State private var planExpanded = false
    @State private var confirmHighRisk = false
    @State private var showHighRiskDialog = false
    @State private var selectedOptions: [String: Set<String>] = [:]
    @State private var customAnswers: [String: String] = [:]
    /// The decision this card sent while `isBusy`, so only that button shows a spinner.
    @State private var pendingAction: PendingGateAction? = nil
    @StateObject private var voice = IosVoiceDictator()
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ScaledMetric(relativeTo: .caption) private var diffPreviewMaxHeight: CGFloat = 204
    @ScaledMetric(relativeTo: .footnote) private var planPreviewMaxHeight: CGFloat = 140
    @ScaledMetric(relativeTo: .footnote) private var planPreviewExpandedMaxHeight: CGFloat = 260
    @ScaledMetric(relativeTo: .footnote) private var commandPreviewMaxHeight: CGFloat = 132

    private enum PendingGateAction {
        case allow, allowForSession, deny, deferLocal
    }

    /// Whether `action` is the decision in flight.
    private func isPending(_ action: PendingGateAction) -> Bool {
        isBusy && pendingAction == action
    }

    /// Sends a decision and remembers which button sent it.
    private func decide(
        _ action: PendingGateAction,
        _ decision: GateDecision,
        reason: String? = nil,
        answers: [String: String]? = nil
    ) {
        pendingAction = action
        onDecide(decision, reason, answers, action == .allowForSession)
    }

    private var headerIcon: String {
        switch gate.kind {
        case .planApproval: return "doc.text.magnifyingglass"
        case .fileEdit: return "square.and.pencil"
        case .question: return "questionmark.circle.fill"
        default: return "hand.raised.fill"
        }
    }

    private var headerTitle: String {
        switch gate.kind {
        case .planApproval: return "Plan approval"
        case .fileEdit:
            if let path = gate.targetPath, !path.isEmpty {
                return "Edit · \((path as NSString).lastPathComponent)"
            }
            return "Edit · \(gate.toolName)"
        case .question: return "Question · \(gate.toolName)"
        default: return "Approval · \(gate.toolName)"
        }
    }

    private var riskTint: Color {
        switch gate.riskLevel {
        case .low: return palette.running
        case .high: return palette.error
        default: return palette.waiting
        }
    }

    private var riskIcon: String {
        switch gate.riskLevel {
        case .low: return "checkmark.shield.fill"
        case .high: return "exclamationmark.octagon.fill"
        default: return "exclamationmark.shield.fill"
        }
    }

    private var isInteractiveQuestion: Bool {
        gate.kind == .question && !gate.questions.isEmpty
    }

    /// "Decide on computer": short visible label for the defer-to-host action.
    private var deferLabel: String {
        HerdallModelsKt.deferActionLabel(hostPlatform: nil)
    }

    /// "Decide on {full host name}" for VoiceOver.
    private var deferAccessibilityLabel: String {
        HerdallModelsKt.deferActionAccessibilityLabel(hostName: hostName)
    }

    /// "More time" is offered only on lease-capable gates below their cap.
    private var canExtend: Bool {
        onExtend != nil && gate.remoteAllowed && gate.isExtendable
    }

    private func assembledAnswers() -> [String: String] {
        var result: [String: String] = [:]
        for q in gate.questions {
            let custom = (customAnswers[q.question] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            if !custom.isEmpty {
                result[q.question] = custom
            } else if let picked = selectedOptions[q.question], !picked.isEmpty {
                let ordered = q.options.map(\.label).filter { picked.contains($0) }
                let joined = ordered.isEmpty ? picked.sorted().joined(separator: ", ") : ordered.joined(separator: ", ")
                if !joined.isEmpty {
                    result[q.question] = joined
                }
            }
        }
        return result
    }

    private func toggleOption(_ q: GateQuestionItem, label: String) {
        var current = selectedOptions[q.question] ?? []
        if q.multiSelect {
            if current.contains(label) {
                current.remove(label)
            } else {
                current.insert(label)
            }
        } else {
            current = current.contains(label) ? [] : [label]
        }
        selectedOptions[q.question] = current
        if !current.isEmpty {
            customAnswers[q.question] = ""
        }
    }

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { ctx in
            let nowMs = Int64(ctx.date.timeIntervalSince1970 * 1000)
            let remSec = max(0, (gate.expiresAtMs - nowMs) / 1000)
            let isUrgent = remSec <= 10
            let added = gate.linesAdded?.intValue ?? 0
            let removed = gate.linesRemoved?.intValue ?? 0
            let currentAnswers = isInteractiveQuestion ? assembledAnswers() : [:]

            VStack(alignment: .leading, spacing: 11) {
                // One row while the full title fits; at large text sizes the risk badge and the
                // countdown move to a second row instead of squeezing the title.
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .center, spacing: 6) {
                        headerTitleGroup(added: added, removed: removed)
                        Spacer(minLength: 6)
                        headerMetaGroup(nowMs: nowMs, isUrgent: isUrgent)
                    }
                    VStack(alignment: .leading, spacing: 6) {
                        headerTitleGroup(added: added, removed: removed)
                        headerMetaGroup(nowMs: nowMs, isUrgent: isUrgent)
                    }
                }

                let nonEmptyReasons = gate.riskReasons.filter { !$0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
                if !nonEmptyReasons.isEmpty {
                    VStack(alignment: .leading, spacing: 3) {
                        ForEach(Array(nonEmptyReasons.enumerated()), id: \.offset) { _, reason in
                            Text(nonEmptyReasons.count > 1 ? "• \(reason)" : reason)
                                .herdallText(.bodySmall, weight: gate.riskLevel == .high ? .semibold : .medium)
                                .foregroundStyle(gate.riskLevel == .high ? palette.error : palette.textSecondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }

                if isInteractiveQuestion {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(Array(gate.questions.enumerated()), id: \.offset) { _, q in
                            VStack(alignment: .leading, spacing: 7) {
                                HStack(spacing: 6) {
                                    if let hdr = q.header, !hdr.isEmpty {
                                        Text(hdr)
                                            .herdallText(.caption, weight: .bold, design: .monospaced)
                                            .textCase(.uppercase)
                                            .foregroundStyle(palette.antigravity)
                                            .padding(.horizontal, 6)
                                            .padding(.vertical, 2)
                                            .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
                                    }
                                    if q.multiSelect {
                                        Text("Multi-select")
                                            .herdallText(.caption, weight: .semibold, design: .monospaced)
                                            .textCase(.uppercase)
                                            .foregroundStyle(palette.textMuted)
                                    }
                                }

                                Text(q.question)
                                    .herdallText(.bodySmall, weight: .semibold)
                                    .foregroundStyle(palette.textPrimary)
                                    .fixedSize(horizontal: false, vertical: true)

                                ForEach(Array(q.options.enumerated()), id: \.offset) { _, opt in
                                    let isSelected = selectedOptions[q.question]?.contains(opt.label) == true
                                    Button {
                                        HerdallHaptics.tick()
                                        toggleOption(q, label: opt.label)
                                    } label: {
                                        HStack(alignment: .top, spacing: 8) {
                                            Image(systemName: q.multiSelect
                                                ? (isSelected ? "checkmark.square.fill" : "square")
                                                : (isSelected ? "largecircle.fill.circle" : "circle"))
                                                .herdallText(.body, weight: .semibold)
                                                .foregroundStyle(isSelected ? palette.running : palette.textMuted)
                                                .padding(.top, 1)
                                                // The selected trait on the button carries the state.
                                                .accessibilityHidden(true)
                                            VStack(alignment: .leading, spacing: 2) {
                                                Text(opt.label)
                                                    .herdallText(.bodySmall, weight: isSelected ? .semibold : .medium)
                                                    .foregroundStyle(palette.textPrimary)
                                                    .fixedSize(horizontal: false, vertical: true)
                                                if let desc = opt.detail, !desc.isEmpty {
                                                    Text(desc)
                                                        .herdallText(.label)
                                                        .foregroundStyle(palette.textSecondary)
                                                        .fixedSize(horizontal: false, vertical: true)
                                                }
                                            }
                                            Spacer(minLength: 0)
                                        }
                                        .padding(.horizontal, 10)
                                        .padding(.vertical, 8)
                                        .background(
                                            isSelected ? palette.running.opacity(palette.pillTintOpacity) : palette.surface,
                                            in: RoundedRectangle(cornerRadius: 7, style: .continuous)
                                        )
                                        .overlay(
                                            RoundedRectangle(cornerRadius: 7, style: .continuous)
                                                .strokeBorder(isSelected ? palette.running.opacity(0.45) : palette.hairlineStrong, lineWidth: 1)
                                        )
                                    }
                                    .buttonStyle(.plain)
                                    .accessibilityAddTraits(isSelected ? .isSelected : [])
                                }

                                TextField("Or type a custom answer…", text: Binding(
                                    get: { customAnswers[q.question] ?? "" },
                                    set: { txt in
                                        customAnswers[q.question] = txt
                                        if !txt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                                            selectedOptions[q.question] = []
                                        }
                                    }
                                ))
                                .herdallText(.bodySmall)
                                .padding(.horizontal, 10)
                                .frame(minHeight: 40)
                                .background(palette.surface, in: RoundedRectangle(cornerRadius: 7, style: .continuous))
                                .overlay(
                                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                                        .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                                )
                            }
                            .padding(10)
                            .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 8, style: .continuous)
                                    .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                            )
                        }
                    }
                } else if let diff = gate.diffPreview, !diff.isEmpty {
                    VStack(alignment: .leading, spacing: 5) {
                        if let path = gate.targetPath, !path.isEmpty {
                            Text(path)
                                .herdallText(.label, weight: .medium, design: .monospaced)
                                .foregroundStyle(palette.textSecondary)
                                .lineLimit(1)
                                .truncationMode(.middle)
                        }
                        IosCompactDiffView(diffText: diff, palette: palette)
                            .frame(maxHeight: diffPreviewMaxHeight)
                    }
                } else if let plan = gate.planPreview, !plan.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        ScrollView(.vertical, showsIndicators: true) {
                            Text(plan)
                                .herdallText(.bodySmall, weight: .regular)
                                .foregroundStyle(palette.textPrimary)
                                .lineSpacing(3.5)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .fixedSize(horizontal: false, vertical: true)
                                .textSelection(.enabled)
                        }
                        .frame(maxHeight: planExpanded ? planPreviewExpandedMaxHeight : planPreviewMaxHeight)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 10)
                        .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                        )
                        if plan.count > 260 {
                            Button(planExpanded ? "Show less" : "Expand full plan") {
                                withAnimation(reduceMotion ? nil : .easeOut(duration: 0.18)) {
                                    planExpanded.toggle()
                                }
                            }
                            .herdallText(.bodySmall, weight: .semibold)
                            .foregroundStyle(palette.antigravity)
                        }
                    }
                } else {
                    ScrollView(.vertical, showsIndicators: true) {
                        Text(gate.commandPreview.isEmpty ? gate.toolName : gate.commandPreview)
                            .herdallText(.code, weight: .regular, design: .monospaced)
                            .foregroundStyle(palette.textPrimary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                    }
                    .frame(maxHeight: commandPreviewMaxHeight)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 10)
                    .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                    )
                }

                if gate.remoteAllowed {
                    if remSec > 0 {
                        Text(HerdallModelsKt.gateTimeoutHint(hostName: hostName))
                            .herdallText(.bodySmall)
                            .foregroundStyle(palette.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    if remSec == 0 {
                        waitingForHostRow
                    } else if isInteractiveQuestion {
                        AdaptiveActionRow {
                            gateButton(
                                title: "Submit answer",
                                icon: "paperplane.fill",
                                tint: palette.running,
                                filled: true,
                                disabled: isBusy || remSec == 0 || currentAnswers.isEmpty,
                                spinning: isPending(.allow)
                            ) {
                                HerdallHaptics.confirm()
                                decide(.allow, .allow, answers: currentAnswers)
                            }
                            deferButton(disabled: isBusy || remSec == 0)
                        }
                        if canExtend {
                            moreTimeButton
                        }
                    } else if showSteerDrawer {
                        VStack(alignment: .leading, spacing: 9) {
                            ScrollView(.horizontal, showsIndicators: false) {
                                HStack(spacing: 6) {
                                    ForEach(gate.contextualSteerChips, id: \.self) { chip in
                                        let selected = steerReason == chip
                                        Button {
                                            HerdallHaptics.tick()
                                            steerReason = chip
                                        } label: {
                                            Text(chip)
                                                .herdallText(.label, weight: .medium)
                                                .foregroundStyle(selected ? palette.error : palette.textSecondary)
                                                .padding(.horizontal, 9)
                                                .padding(.vertical, 6)
                                                .background(
                                                    selected ? palette.error.opacity(palette.pillTintOpacity) : palette.inset,
                                                    in: RoundedRectangle(cornerRadius: 6, style: .continuous)
                                                )
                                                .overlay(
                                                    RoundedRectangle(cornerRadius: 6, style: .continuous)
                                                        .strokeBorder(selected ? palette.error.opacity(0.45) : palette.hairlineStrong, lineWidth: 1)
                                                )
                                        }
                                        .buttonStyle(.plain)
                                    }
                                }
                            }

                            HStack(spacing: 8) {
                                TextField(L10n.steerDenyPlaceholder, text: $steerReason)
                                    .herdallText(.bodySmall)
                                    .padding(.horizontal, 10)
                                    .frame(minHeight: 44)
                                    .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                                            .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                                    )

                                VoiceDictationButton(voice: voice, currentText: steerReason, palette: palette) { transcript in
                                    steerReason = transcript
                                }
                            }

                            if let voiceErr = voice.errorMessage {
                                Text(voiceErr)
                                    .herdallText(.caption)
                                    .foregroundStyle(palette.waiting)
                            }

                            AdaptiveActionRow {
                                gateButton(
                                    title: steerReason.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? L10n.steerDenyNow : L10n.steerDenyAndSteer,
                                    icon: "arrow.uturn.backward",
                                    tint: palette.error,
                                    filled: true,
                                    disabled: isBusy || remSec == 0,
                                    spinning: isPending(.deny)
                                ) {
                                    voice.stop()
                                    HerdallHaptics.warning()
                                    let clean = steerReason.trimmingCharacters(in: .whitespacesAndNewlines)
                                    decide(.deny, .deny, reason: clean.isEmpty ? nil : clean)
                                }

                                gateButton(
                                    title: L10n.commonCancel,
                                    icon: "xmark",
                                    tint: palette.textSecondary,
                                    filled: false,
                                    disabled: isBusy
                                ) {
                                    voice.stop()
                                    withAnimation(reduceMotion ? nil : .easeOut(duration: 0.16)) {
                                        showSteerDrawer = false
                                    }
                                }
                            }

                            if canExtend {
                                moreTimeButton
                            }
                        }
                        .padding(10)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(palette.error.opacity(0.28), lineWidth: 1)
                        )
                    } else if confirmHighRisk && gate.riskLevel == .high {
                        VStack(alignment: .leading, spacing: 8) {
                            Text("High-risk action — hold to allow, or confirm via dialog.")
                                .herdallText(.bodySmall, weight: .semibold)
                                .foregroundStyle(palette.error)
                            let holdDisabled = isBusy || remSec == 0
                            AdaptiveActionRow {
                                HighRiskHoldToConfirmButton(
                                    title: "Hold to allow",
                                    tint: palette.error,
                                    disabled: holdDisabled
                                ) {
                                    HerdallHaptics.warning()
                                    confirmHighRisk = false
                                    decide(.allow, .allow)
                                }
                                // VoiceOver and Switch Control cannot press and hold: activating the
                                // control opens the confirmation dialog, which never allows on its own
                                // (WCAG 2.5.7).
                                .accessibilityAction {
                                    guard !holdDisabled else { return }
                                    showHighRiskDialog = true
                                }
                                gateButton(
                                    title: "Cancel",
                                    icon: "xmark",
                                    tint: palette.textSecondary,
                                    filled: false,
                                    disabled: isBusy
                                ) {
                                    confirmHighRisk = false
                                }
                            }
                            Button {
                                HerdallHaptics.tick()
                                showHighRiskDialog = true
                            } label: {
                                Text("Allow with confirmation")
                                    .herdallText(.bodySmall, weight: .semibold)
                                    .foregroundStyle(palette.textSecondary)
                                    .multilineTextAlignment(.center)
                                    .frame(maxWidth: .infinity, minHeight: 44)
                                    .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .disabled(holdDisabled)
                            .alert("Allow high-risk action?", isPresented: $showHighRiskDialog) {
                                Button("Allow execution", role: .destructive) {
                                    HerdallHaptics.warning()
                                    confirmHighRisk = false
                                    decide(.allow, .allow)
                                }
                                Button("Cancel", role: .cancel) {}
                            } message: {
                                Text(gate.commandPreview.isEmpty ? gate.toolName : gate.commandPreview)
                            }

                            if canExtend {
                                moreTimeButton
                            }
                        }
                        .padding(10)
                        .background(palette.error.opacity(palette.isDark ? 0.12 : 0.08), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(palette.error.opacity(0.38), lineWidth: 1)
                        )
                    } else {
                        VStack(alignment: .leading, spacing: 8) {
                            AdaptiveActionRow {
                                gateButton(
                                    title: gate.kind == .planApproval ? "Approve" : "Allow",
                                    icon: "checkmark",
                                    tint: gate.riskLevel == .high ? palette.waiting : palette.running,
                                    filled: true,
                                    disabled: isBusy || remSec == 0,
                                    spinning: isPending(.allow)
                                ) {
                                    if gate.riskLevel == .high {
                                        HerdallHaptics.tick()
                                        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.16)) {
                                            confirmHighRisk = true
                                        }
                                    } else {
                                        HerdallHaptics.confirm()
                                        decide(.allow, .allow)
                                    }
                                }

                                gateButton(
                                    title: gate.kind == .planApproval ? "Revise" : "Deny",
                                    icon: "xmark",
                                    tint: palette.error,
                                    filled: true,
                                    disabled: isBusy || remSec == 0
                                ) {
                                    HerdallHaptics.tick()
                                    withAnimation(reduceMotion ? nil : .easeOut(duration: 0.18)) {
                                        showSteerDrawer = true
                                    }
                                }
                            }

                            // Secondary row: decide at the computer, or ask for more time.
                            AdaptiveActionRow {
                                deferButton(disabled: isBusy || remSec == 0)
                                if canExtend {
                                    moreTimeButton
                                }
                            }

                            if let rule = gate.sessionRuleSuggestion, !rule.isEmpty, gate.riskLevel != .high {
                                Button {
                                    HerdallHaptics.confirm()
                                    decide(.allowForSession, .allow)
                                } label: {
                                    HStack(spacing: 6) {
                                        if isPending(.allowForSession) {
                                            ProgressView()
                                                .tint(palette.antigravity)
                                                .scaleEffect(0.8)
                                        } else {
                                            Image(systemName: "clock.arrow.circlepath")
                                                .herdallText(.label, weight: .semibold)
                                                .accessibilityHidden(true)
                                        }
                                        Text("Allow ‘\(rule)’ for this session (30m)")
                                            .herdallText(.bodySmall, weight: .semibold)
                                            .lineLimit(2)
                                            .minimumScaleFactor(0.9)
                                            .truncationMode(.middle)
                                        Spacer(minLength: 0)
                                    }
                                    .foregroundStyle(palette.antigravity)
                                    .padding(.horizontal, 10)
                                    .padding(.vertical, 6)
                                    .frame(minHeight: 40)
                                    .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 7, style: .continuous))
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 7, style: .continuous)
                                            .strokeBorder(palette.antigravity.opacity(0.34), lineWidth: 1)
                                    )
                                }
                                .buttonStyle(InstrumentPressStyle())
                                .disabled(isBusy || remSec == 0)

                                Text(L10n.rulesGateScopeHint)
                                    .herdallText(.caption)
                                    .foregroundStyle(palette.textMuted)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                    }
                } else {
                    Text(L10n.gateRemoteOffNotice)
                        .herdallText(.bodySmall)
                        .foregroundStyle(palette.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                (gate.riskLevel == .high ? palette.error : palette.waiting).opacity(palette.isDark ? 0.09 : 0.06),
                in: RoundedRectangle(cornerRadius: 14, style: .continuous)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder((gate.riskLevel == .high ? palette.error : palette.waiting).opacity(0.34), lineWidth: 1)
            )
            .padding(.horizontal, 16)
            .onChange(of: gate.gateId) { _, _ in
                confirmHighRisk = false
                showSteerDrawer = false
                steerReason = ""
                selectedOptions = [:]
                customAnswers = [:]
                pendingAction = nil
            }
            .onChange(of: isBusy) { _, busy in
                if !busy { pendingAction = nil }
            }
            .onChange(of: remSec == 0) { _, expired in
                // The action rows are replaced by "Waiting for …"; stop any dictation they started
                // and tell VoiceOver, since the focused buttons just disappeared.
                guard expired else { return }
                voice.stop()
                if gate.remoteAllowed {
                    AccessibilityNotification.Announcement(
                        HerdallModelsKt.gateWaitingForHostLabel(hostName: hostName)
                    ).post()
                }
            }
            .onDisappear { voice.stop() }
        }
    }

    /// Kind and target ("Edit · main.rs") with the diff stat.
    private func headerTitleGroup(added: Int, removed: Int) -> some View {
        HStack(alignment: .center, spacing: 6) {
            Image(systemName: headerIcon)
                .herdallText(.label, weight: .semibold)
                .foregroundStyle(palette.waiting)
                .accessibilityHidden(true)

            Text(headerTitle)
                .herdallText(.label, weight: .bold)
                .tracking(0.6)
                .textCase(.uppercase)
                .foregroundStyle(palette.waiting)
                .lineLimit(2)

            if added > 0 || removed > 0 {
                HStack(spacing: 4) {
                    if added > 0 { Text("+\(added)").foregroundStyle(palette.running) }
                    if removed > 0 { Text("-\(removed)").foregroundStyle(palette.error) }
                }
                .herdallText(.caption, weight: .bold, design: .monospaced)
                .monospacedDigit()
                .padding(.horizontal, 5)
                .padding(.vertical, 2)
                .background(palette.surface, in: RoundedRectangle(cornerRadius: 4, style: .continuous))
                .fixedSize()
                // A dense instrument pill: scales, capped so it leaves the title room to wrap.
                .dynamicTypeSize(...DynamicTypeSize.accessibility2)
            }
        }
    }

    /// Risk badge and the "M:SS left" countdown. Both are dense, unbreakable pills, so they are capped
    /// at AX2 and the countdown drops below the badge when the pair still doesn't fit on one row.
    private func headerMetaGroup(nowMs: Int64, isUrgent: Bool) -> some View {
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .center, spacing: 6) {
                riskBadge
                countdownLabel(nowMs: nowMs, isUrgent: isUrgent)
            }
            VStack(alignment: .leading, spacing: 4) {
                riskBadge
                countdownLabel(nowMs: nowMs, isUrgent: isUrgent)
            }
        }
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
    }

    private var riskBadge: some View {
        HStack(spacing: 4) {
            Image(systemName: riskIcon)
                .herdallText(.badge)
                .accessibilityHidden(true)
            Text(gate.riskLevel.badgeLabel)
                .herdallText(.badge)
        }
        .foregroundStyle(riskTint)
        .padding(.horizontal, 6.5)
        .padding(.vertical, 2.5)
        .background(riskTint.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 4, style: .continuous)
                .strokeBorder(riskTint.opacity(0.36), lineWidth: 1)
        )
        .fixedSize()
    }

    private func countdownLabel(nowMs: Int64, isUrgent: Bool) -> some View {
        Text(gate.countdownLabel(nowMs: nowMs))
            .herdallText(.label, weight: .semibold, design: .monospaced)
            .monospacedDigit()
            .foregroundStyle(isUrgent ? palette.error : palette.textSecondary)
            .lineLimit(1)
            .fixedSize()
            .accessibilityLabel(gate.countdownAccessibilityLabel(nowMs: nowMs))
    }

    /// Shown in place of the action buttons once the countdown reaches 0 while the gate is still open.
    private var waitingForHostRow: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: "hourglass")
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(palette.textSecondary)
                .accessibilityHidden(true)
            Text(HerdallModelsKt.gateWaitingForHostLabel(hostName: hostName))
                .font(.subheadline.weight(.medium))
                .foregroundStyle(palette.textSecondary)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 12)
        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
        .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
        )
        .accessibilityElement(children: .combine)
    }

    /// "Decide on computer" (`DEFER_LOCAL`); VoiceOver hears the full host name.
    private func deferButton(disabled: Bool) -> some View {
        gateButton(
            title: deferLabel,
            icon: "laptopcomputer",
            tint: palette.textSecondary,
            filled: false,
            disabled: disabled,
            spinning: isPending(.deferLocal)
        ) {
            HerdallHaptics.tick()
            decide(.deferLocal, .deferLocal)
        }
        .accessibilityLabel(deferAccessibilityLabel)
    }

    /// "More time": moves the deadline by one step, up to `maxExpiresAtMs`.
    private var moreTimeButton: some View {
        gateButton(
            title: "More time",
            icon: "plus.circle",
            tint: palette.textSecondary,
            filled: false,
            disabled: isBusy || isExtendBusy,
            spinning: isExtendBusy
        ) {
            HerdallHaptics.tick()
            onExtend?()
        }
        .accessibilityLabel("More time")
        .accessibilityValue(isExtendBusy ? "Adding time" : "")
        .accessibilityHint("Adds up to a minute before this goes back to \(HerdallModelsKt.hostDisplayName(pairedHostName: hostName, missionHostName: nil)).")
    }

    private func gateButton(
        title: String,
        icon: String,
        tint: Color,
        filled: Bool,
        disabled: Bool,
        spinning: Bool = false,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 5) {
                if spinning {
                    ProgressView()
                        .tint(tint)
                        .scaleEffect(0.8)
                } else {
                    Image(systemName: icon)
                        .herdallText(.bodySmall, weight: .bold)
                        .accessibilityHidden(true)
                }
                Text(title)
                    .herdallText(.bodySmall, weight: .semibold)
                    .lineLimit(2)
                    .minimumScaleFactor(0.9)
                    .multilineTextAlignment(.center)
            }
            .foregroundStyle(tint)
            .padding(.horizontal, 6)
            .padding(.vertical, 4)
            .frame(maxWidth: .infinity)
            .frame(minHeight: 44)
            .background(
                filled ? tint.opacity(palette.pillTintOpacity) : palette.surface,
                in: RoundedRectangle(cornerRadius: 8, style: .continuous)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .strokeBorder(filled ? tint.opacity(0.38) : palette.hairlineStrong, lineWidth: 1)
            )
            .opacity(disabled ? 0.55 : 1.0)
        }
        .buttonStyle(InstrumentPressStyle())
        .disabled(disabled)
    }
}

/// Approval notices shown in the gate slot: why the last remote approval went back to the computer
/// (no open gate, at most 10 minutes old), that remote approvals are off for the session, and the
/// usage-limit auto-resume state (at most 30 minutes old). Renders nothing when there is none.
struct SessionApprovalNoticeBand: View {
    let session: SessionSnapshot
    /// Display name of the paired computer (resolved via `hostDisplayName`).
    let hostName: String
    let palette: HerdallPalette

    private var fallbackIcon: String {
        guard let reason = session.lastGateFallback?.reasonKind else { return "laptopcomputer" }
        switch reason {
        case .timeout: return "clock.badge.exclamationmark"
        case .shutdown: return "arrow.clockwise"
        default: return "laptopcomputer"
        }
    }

    private var fallbackTint: Color {
        session.lastGateFallback?.reasonKind == .answeredOnHost ? palette.textSecondary : palette.waiting
    }

    private func autoResumeStyle(nowMs: Int64) -> (icon: String, tint: Color) {
        guard let state = session.visibleQuotaAutoResume(nowMs: nowMs)?.stateKind else {
            return ("info.circle", palette.textSecondary)
        }
        switch state {
        case .fired: return ("arrow.clockwise.circle", palette.running)
        case .stale: return ("exclamationmark.circle", palette.waiting)
        default: return ("pause.circle", palette.textSecondary)
        }
    }

    /// Identity of the visible fallback and auto-resume notices, so VoiceOver hears each new
    /// notice once when it appears rather than on every timeline tick.
    private struct AnnouncementKeys: Equatable {
        var fallback: String?
        var autoResume: String?
    }

    private func announcementKeys(nowMs: Int64) -> AnnouncementKeys {
        let fallback = session.visibleGateFallback(nowMs: nowMs).map { "\($0.gateId)|\($0.reason)|\($0.atMs)" }
        let autoResume = session.visibleQuotaAutoResume(nowMs: nowMs).map { "\($0.state)|\($0.atMs)" }
        return AnnouncementKeys(fallback: fallback, autoResume: autoResume)
    }

    private static func currentMs() -> Int64 {
        Int64(Date().timeIntervalSince1970 * 1000)
    }

    var body: some View {
        // Re-evaluated periodically so the fallback (10 min) and auto-resume (30 min) lines expire
        // without a new snapshot.
        TimelineView(.periodic(from: .now, by: 15)) { ctx in
            let nowMs = Int64(ctx.date.timeIntervalSince1970 * 1000)
            let fallback = session.gateFallbackMessage(hostName: hostName, nowMs: nowMs)
            let postureNotice = session.approvalPostureNotice
            let autoResume = session.quotaAutoResumeLine(nowMs: nowMs)

            if fallback != nil || postureNotice != nil || autoResume != nil {
                VStack(alignment: .leading, spacing: 8) {
                    if let fallback {
                        noticeRow(icon: fallbackIcon, tint: fallbackTint, text: fallback)
                    }
                    if let postureNotice {
                        noticeRow(icon: "shield.slash", tint: palette.waiting, text: postureNotice)
                    }
                    if let autoResume {
                        let style = autoResumeStyle(nowMs: nowMs)
                        noticeRow(icon: style.icon, tint: style.tint, text: autoResume)
                    }
                }
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(palette.surface, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                        .strokeBorder(palette.hairline, lineWidth: 1)
                )
                .padding(.horizontal, 16)
            }
        }
        .onChange(of: announcementKeys(nowMs: Self.currentMs())) { old, new in
            // Polite status announcement (WCAG 4.1.3), matching Android's live-region notice lines.
            let nowMs = Self.currentMs()
            var lines: [String] = []
            if let key = new.fallback, key != old.fallback,
               let text = session.gateFallbackMessage(hostName: hostName, nowMs: nowMs) {
                lines.append(text)
            }
            if let key = new.autoResume, key != old.autoResume,
               let text = session.quotaAutoResumeLine(nowMs: nowMs) {
                lines.append(text)
            }
            if !lines.isEmpty {
                AccessibilityNotification.Announcement(lines.joined(separator: " ")).post()
            }
        }
    }

    private func noticeRow(icon: String, tint: Color, text: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: icon)
                .font(.footnote.weight(.semibold))
                .foregroundStyle(tint)
                .accessibilityHidden(true)
            Text(text)
                .font(.footnote.weight(.medium))
                .foregroundStyle(palette.textPrimary)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .combine)
    }
}

struct IosCompactDiffView: View {
    let diffText: String
    let palette: HerdallPalette
    var wrapLines: Bool = false

    var body: some View {
        let lines = diffText.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        ScrollView(wrapLines ? [.vertical] : [.vertical, .horizontal], showsIndicators: true) {
            VStack(alignment: .leading, spacing: 1) {
                ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                    let isAdd = line.hasPrefix("+") && !line.hasPrefix("+++")
                    let isDel = line.hasPrefix("-") && !line.hasPrefix("---")
                    let isHunk = line.hasPrefix("@@")
                    let fg: Color = isAdd ? palette.running : isDel ? palette.error : isHunk ? palette.antigravity : palette.textSecondary
                    let bg: Color = isAdd ? palette.running.opacity(palette.isDark ? 0.14 : 0.10)
                        : isDel ? palette.error.opacity(palette.isDark ? 0.14 : 0.10) : Color.clear
                    Text(line.isEmpty ? " " : line)
                        .fontWeight(isHunk ? .semibold : .regular)
                        .foregroundStyle(fg)
                        .fixedSize(horizontal: !wrapLines, vertical: true)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 1)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(bg)
                }
            }
            .padding(.vertical, 6)
            .herdallText(.label, design: .monospaced)
            .textSelection(.enabled)
        }
        .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
        )
    }
}

struct PassiveQuestionsCard: View {
    let questions: [GateQuestionItem]
    let palette: HerdallPalette

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                Image(systemName: "questionmark.circle.fill")
                    .herdallText(.label, weight: .semibold)
                    .foregroundStyle(palette.waiting)
                    .accessibilityHidden(true)
                Text("Agent question · answer on Mac")
                    .herdallText(.caption, weight: .bold)
                    .tracking(0.6)
                    .textCase(.uppercase)
                    .foregroundStyle(palette.waiting)
                    .fixedSize(horizontal: false, vertical: true)
            }
            ForEach(Array(questions.enumerated()), id: \.offset) { _, q in
                VStack(alignment: .leading, spacing: 5) {
                    Text(q.question)
                        .herdallText(.bodySmall, weight: .semibold)
                        .foregroundStyle(palette.textPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                    ForEach(Array(q.options.enumerated()), id: \.offset) { _, opt in
                        Text("• \(opt.label)")
                            .herdallText(.bodySmall)
                            .foregroundStyle(palette.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                )
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .strokeBorder(palette.waiting.opacity(0.35), lineWidth: 1)
        )
        .padding(.horizontal, 16)
    }
}

struct PassiveApprovalCard: View {
    let waiting: WaitingState
    let palette: HerdallPalette

    private var headerTitle: String {
        if let badge = waiting.passiveApprovalToolBadge {
            return "Approval · \(badge) · approve on host"
        }
        return "Tool approval · approve on host"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                Image(systemName: "hand.raised.fill")
                    .herdallText(.label, weight: .semibold)
                    .foregroundStyle(palette.waiting)
                    .accessibilityHidden(true)
                Text(headerTitle)
                    .herdallText(.caption, weight: .bold)
                    .tracking(0.6)
                    .textCase(.uppercase)
                    .foregroundStyle(palette.waiting)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .accessibilityElement(children: .combine)

            if let code = waiting.passiveApprovalCodePreview {
                Text(code)
                    .herdallText(.counter, weight: .regular, design: .monospaced)
                    .foregroundStyle(palette.textPrimary)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
                    .padding(10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                    )
            }

            if let caption = waiting.passiveApprovalCaption {
                Text(caption)
                    .herdallText(.bodySmall)
                    .foregroundStyle(palette.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .strokeBorder(palette.waiting.opacity(0.35), lineWidth: 1)
        )
        .padding(.horizontal, 16)
    }
}

private struct HighRiskHoldToConfirmButton: View {
    let title: String
    let tint: Color
    let disabled: Bool
    let onConfirmed: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var isPressing = false
    @State private var progress: CGFloat = 0
    @State private var holdTask: Task<Void, Never>? = nil

    private let holdDurationSec: Double = 0.85

    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: "exclamationmark.shield.fill")
                .herdallText(.bodySmall, weight: .bold)
            // Both labels stay laid out so the width never changes mid-hold; a change could make
            // the surrounding `AdaptiveActionRow` restack and cancel the press.
            ZStack {
                Text(title).opacity(isPressing ? 0 : 1)
                Text("Keep holding…").opacity(isPressing ? 1 : 0)
            }
            .herdallText(.bodySmall, weight: .bold)
            .lineLimit(2)
            .minimumScaleFactor(0.9)
            .multilineTextAlignment(.center)
        }
        .foregroundStyle(progress > 0.45 ? Color.white : tint)
        .padding(.horizontal, 6)
        .padding(.vertical, 4)
        .frame(maxWidth: .infinity, minHeight: 44)
        // The label sets the height, so the button grows with the text instead of clipping it.
        .background(alignment: .leading) {
            GeometryReader { geo in
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(tint)
                    .frame(width: max(0, geo.size.width * progress))
            }
        }
        .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(tint.opacity(0.18)))
        .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(tint.opacity(0.55), lineWidth: 1)
        )
        .opacity(disabled ? 0.45 : 1.0)
        .contentShape(Rectangle())
        .gesture(
            DragGesture(minimumDistance: 0)
                .onChanged { _ in
                    guard !disabled, !isPressing else { return }
                    startHold()
                }
                .onEnded { _ in
                    cancelHold()
                }
        )
        .onDisappear { cancelHold() }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(title)
        .accessibilityHint(
            disabled
                ? "Unavailable right now."
                : "Press and hold to allow. Activate to confirm in a dialog instead."
        )
        .accessibilityAddTraits(.isButton)
        // SwiftUI has no `.isNotEnabled` trait; `.disabled` is what makes VoiceOver announce the
        // element as dimmed. The call site's accessibility action is also guarded, so activating a
        // disabled control never opens the confirmation dialog.
        .disabled(disabled)
    }

    private func startHold() {
        isPressing = true
        HerdallHaptics.tick()
        holdTask?.cancel()
        let steps = reduceMotion ? 4 : 34
        let stepNs = UInt64((holdDurationSec / Double(steps)) * 1_000_000_000)
        holdTask = Task { @MainActor in
            for i in 1...steps {
                try? await Task.sleep(nanoseconds: stepNs)
                if Task.isCancelled || !isPressing { return }
                progress = CGFloat(i) / CGFloat(steps)
            }
            isPressing = false
            progress = 0
            onConfirmed()
        }
    }

    private func cancelHold() {
        holdTask?.cancel()
        holdTask = nil
        isPressing = false
        progress = 0
    }
}

