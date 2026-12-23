import HerdallMacCore
import SwiftUI

/// Deny and Allow. A risky command takes a second step, and so does Deny, where a reason fits.
struct ApprovalActions: View {
    let session: SessionSnapshot
    let gate: PendingGateInfo
    let nowMs: Int64
    var isBar = false
    @Environment(MacAppModel.self) private var model

    var body: some View {
        let draft = model.draft(for: session)
        if draft.isDenying {
            DenyStep(session: session, gate: gate, draft: draft)
        } else if draft.isConfirmingRisk {
            RiskStep(session: session, gate: gate, draft: draft)
        } else {
            VStack(alignment: .leading, spacing: 9) {
                if let rule = gate.sessionRuleSuggestion, !rule.isEmpty, gate.riskLevel != .high {
                    @Bindable var bound = draft
                    Toggle(allowRuleLabel(rule), isOn: $bound.allowForAWhile)
                        .toggleStyle(.checkbox)
                }
                AnswerRow(session: session, gate: gate, nowMs: nowMs) {
                    Button("Deny") { draft.isDenying = true }
                        .keyboardShortcut(isBar ? nil : KeyboardShortcut(.delete, modifiers: .command))
                    Button("Allow") { Self.allow(gate, in: session, model: model) }
                        .primaryButtonStyle()
                        .keyboardShortcut(isBar ? nil : KeyboardShortcut(.return, modifiers: .command))
                }
            }
        }
    }

    /// The one way to allow, for the button and the keyboard. High risk only opens the second step.
    @MainActor
    static func allow(_ gate: PendingGateInfo, in session: SessionSnapshot, model: MacAppModel) {
        let draft = model.draft(for: session)
        guard gate.riskLevel != .high else {
            draft.isConfirmingRisk = true
            return
        }
        model.decide(gate, in: session, decision: .allow, allowForAWhile: draft.allowForAWhile)
    }
}

/// How long an answer counts here, the ways that are neither yes nor no, and the buttons. The panel
/// has no room for all of it in one line.
struct AnswerRow<Buttons: View>: View {
    let session: SessionSnapshot
    let gate: PendingGateInfo
    let nowMs: Int64
    @ViewBuilder let buttons: Buttons
    @Environment(MacAppModel.self) private var model

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 8) {
                HStack(spacing: 14) { time; otherWays }.fixedSize()
                Spacer(minLength: 8)
                buttons.controlSize(.large)
            }
            VStack(alignment: .leading, spacing: 7) {
                HStack(spacing: 8) {
                    time
                    Spacer(minLength: 0)
                    buttons.controlSize(.large)
                }
                otherWays
            }
        }
    }

    @ViewBuilder
    private var time: some View {
        if gate.expiresAtMs > 0 {
            Text(gate.answerWindowLabel(nowMs: nowMs))
                .font(.callout)
                .foregroundStyle(Theme.quiet)
                .monospacedDigit()
                .accessibilityLabel(gate.countdownAccessibilityLabel(nowMs: nowMs))
        }
    }

    private var otherWays: some View {
        HStack(spacing: 14) {
            Button(session.answerThereTitle) { model.decide(gate, in: session, decision: .deferToTerminal) }
            if gate.isExtendable { Button("More time") { model.extendGate(gate, in: session) } }
        }
        .buttonStyle(.link)
        .font(.callout)
    }
}

private struct DenyStep: View {
    let session: SessionSnapshot
    let gate: PendingGateInfo
    @Bindable var draft: SessionDraft
    @Environment(MacAppModel.self) private var model
    @FocusState private var isFocused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            Text("What should \(session.plainAgentName) do instead? Optional.")
            HStack(spacing: 6) {
                TextField("Reason", text: $draft.denyReason, axis: .vertical)
                    .lineLimit(1...4)
                    .textFieldStyle(.roundedBorder)
                    .focused($isFocused)
                    .onSubmit(deny)
                Menu("Suggestions", systemImage: "text.badge.plus") {
                    ForEach(gate.contextualSteerChips, id: \.self) { text in
                        Button(text) { draft.denyReason = text }
                    }
                }
                .labelStyle(.iconOnly)
                .menuIndicator(.hidden)
                .fixedSize()
                .help("Suggestions")
            }
            HStack(spacing: 8) {
                Spacer(minLength: 0)
                Button("Back") { draft.isDenying = false }
                    .keyboardShortcut(.cancelAction)
                Button("Deny", action: deny)
                    .buttonStyle(.borderedProminent)
                    .tint(Color(red: 0.77, green: 0.15, blue: 0.11))
            }
            .controlSize(.large)
        }
        .onAppear { isFocused = true }
    }

    private func deny() {
        model.decide(gate, in: session, decision: .deny, reason: draft.denyReason)
    }
}

private struct RiskStep: View {
    let session: SessionSnapshot
    let gate: PendingGateInfo
    let draft: SessionDraft
    @Environment(MacAppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            Text(gate.kind == .command ? "Run this command anyway?" : "Allow this anyway?")
                .fontWeight(.semibold)
            HStack(spacing: 8) {
                Spacer(minLength: 0)
                Button("Back") { draft.isConfirmingRisk = false }
                    .keyboardShortcut(.cancelAction)
                // No shortcut here: pressing the same keys twice must not run something risky.
                Button(gate.kind == .command ? "Run it" : "Allow it") {
                    model.decide(gate, in: session, decision: .allow)
                }
                .primaryButtonStyle()
            }
            .controlSize(.large)
        }
    }
}
