import HerdallShared
import SwiftUI

/// "Answer here for 0:47" and "More time".
struct AnswerTimer: View {
    let gate: PendingGateInfo
    let nowMs: Int64
    @Environment(HerdallAppModel.self) private var model

    var body: some View {
        if gate.expiresAtMs > 0 {
            ViewThatFits(in: .horizontal) {
                HStack {
                    time.lineLimit(1)
                    Spacer(minLength: 12)
                    more
                }
                VStack(alignment: .leading, spacing: 0) {
                    time
                    more
                }
            }
            .font(.subheadline)
            .padding(.horizontal, 6)
        }
    }

    private var time: some View {
        Text(gate.answerWindowLabel(nowMs: nowMs))
            .monospacedDigit()
            .foregroundStyle(Color.quietText)
            .accessibilityLabel(gate.countdownAccessibilityLabel(nowMs: nowMs))
    }

    @ViewBuilder
    private var more: some View {
        if gate.isExtendable {
            Button(L10n.requestMoreTime) {
                HerdallHaptics.tick()
                model.extendGate(gate)
            }
            .fontWeight(.medium)
            .disabled(model.gateExtendBusyIds.contains(gate.gateId))
            .buttonStyle(.textAction)
            .accessibilityHint(L10n.requestMoreTimeHint)
        } else {
            Color.clear.frame(width: 1, height: 44)
        }
    }
}

struct AnswerOnComputerButton: View {
    let hostName: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(hostName.isEmpty ? L10n.requestAnswerOnDefault : L10n.requestAnswerOn(hostName))
        }
        .font(.subheadline.weight(.medium))
        .buttonStyle(.textAction)
    }
}

/// Deny and Allow, equal in size. Only Allow is tinted.
struct AnswerButtons: View {
    let gate: PendingGateInfo
    let deny: () -> Void
    let allow: () -> Void
    @Environment(\.dynamicTypeSize) private var typeSize

    private var isPlan: Bool { gate.kind == .planApproval }

    var body: some View {
        GlassGroup(spacing: 8) {
            layout {
                Button {
                    HerdallHaptics.tick()
                    deny()
                } label: {
                    label(isPlan ? L10n.requestChangePlan : L10n.actionDeny)
                }
                .secondaryActionStyle()
                if gate.isHighRisk {
                    HoldToAllowButton(detail: gate.commandPreview.isEmpty ? gate.toolName : gate.commandPreview,
                                      allow: allow)
                } else {
                    Button(action: allow) { label(isPlan ? L10n.requestApprovePlan : L10n.actionAllow) }
                        .primaryActionStyle()
                }
            }
            .fontWeight(.semibold)
            .controlSize(.large)
        }
    }

    private var layout: AnyLayout {
        typeSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(spacing: 12)) : AnyLayout(HStackLayout(spacing: 12))
    }

    private func label(_ text: String) -> some View {
        Text(text)
            .multilineTextAlignment(.center)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity)
    }
}

/// The step after Deny: an optional reason, then the red button that sends it.
struct DenyStep: View {
    let gate: PendingGateInfo
    let agent: String
    @Bindable var answer: AnswerFlow
    let deny: (String?) -> Void

    @Environment(\.dynamicTypeSize) private var typeSize
    @StateObject private var voice = IosVoiceDictator()
    @FocusState private var isFocused: Bool

    private var isPlan: Bool { gate.kind == .planApproval }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text(isPlan ? L10n.requestDenyPlanTitle : L10n.requestDenyTitle(agent))
                    .font(.subheadline.weight(.semibold))
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 8)
                Menu {
                    ForEach(suggestions, id: \.self) { text in
                        Button(text) { answer.reason = text }
                    }
                } label: {
                    Text(L10n.requestSuggestions).frame(minHeight: 44).contentShape(.rect)
                }
                .font(.subheadline)
            }
            .padding(.horizontal, 6)
            if let problem = voice.errorMessage {
                Text(problem).font(.footnote).foregroundStyle(Color.quietText).padding(.horizontal, 6)
            }
            HStack(alignment: .bottom, spacing: 0) {
                TextField(
                    L10n.requestOptional, text: $answer.reason, prompt: .placeholder(L10n.requestOptional), axis: .vertical
                )
                    .focused($isFocused)
                    .lineLimit(1...5)
                    .padding(.leading, 18)
                    .padding(.vertical, 13)
                DictationButton(voice: voice, text: $answer.reason)
            }
            .frame(minHeight: 48)
            .floatingGlass(in: .rect(cornerRadius: 24), interactive: true)
            GlassGroup(spacing: 8) {
                layout {
                    Button {
                        voice.stop()
                        withAnimation(.snappy) { answer.isAskingWhy = false }
                    } label: {
                        Text(L10n.requestBack).frame(maxWidth: .infinity)
                    }
                    .secondaryActionStyle()
                    Button {
                        voice.stop()
                        let text = answer.reason.trimmingCharacters(in: .whitespacesAndNewlines)
                        deny(text.isEmpty ? nil : text)
                    } label: {
                        Text(isPlan ? L10n.requestChangePlan : L10n.actionDeny).frame(maxWidth: .infinity)
                    }
                    .primaryActionStyle(tint: .denyFill)
                }
                .fontWeight(.semibold)
                .controlSize(.large)
            }
        }
        .onAppear { isFocused = true }
        .onDisappear { voice.stop() }
    }

    private var layout: AnyLayout {
        typeSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(spacing: 12)) : AnyLayout(HStackLayout(spacing: 12))
    }

    private var suggestions: [String] {
        switch gate.kind {
        case .command: [L10n.suggestReadOnly, L10n.suggestTests, L10n.suggestNoPush, L10n.suggestExplain]
        case .fileEdit: [L10n.suggestSmall, L10n.suggestExplain, L10n.suggestUnrelated, L10n.suggestAddTests]
        case .planApproval: [L10n.suggestSimplify, L10n.suggestSplit, L10n.suggestKeepApi, L10n.suggestSmall]
        default: [L10n.suggestExplain, L10n.suggestSafest, L10n.suggestSummarize]
        }
    }
}

/// "Sending", then "Claude continued." and the next request when others wait.
struct AnswerProgress: View {
    let answer: AnswerFlow
    let next: InboxRow?
    let openNext: (String) -> Void

    var body: some View {
        VStack(spacing: 12) {
            HStack(spacing: 10) {
                if let result = answer.result {
                    Image(systemName: "checkmark").fontWeight(.semibold).accessibilityHidden(true)
                    Text(result)
                } else {
                    ProgressView()
                    Text(L10n.requestSending).foregroundStyle(Color.quietText)
                }
            }
            .font(.body.weight(.medium))
            .frame(minHeight: 50)
            .accessibilityElement(children: .combine)

            if answer.result != nil, let next {
                Button { openNext(next.sessionKey) } label: {
                    Text(L10n.requestNext(next.title))
                        .lineLimit(2)
                        .multilineTextAlignment(.center)
                        .frame(maxWidth: .infinity)
                }
                .fontWeight(.semibold)
                .secondaryActionStyle()
                .controlSize(.large)
            }
        }
        .frame(maxWidth: .infinity)
    }
}
