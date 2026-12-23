import HerdallMacCore
import SwiftUI

/// The options. One question with one answer: a click answers. Otherwise clicks pick, Send sends.
struct QuestionOptions: View {
    let session: SessionSnapshot
    let gate: PendingGateInfo
    var isNumbered = false
    @Environment(MacAppModel.self) private var model

    var body: some View {
        let draft = model.draft(for: session)
        let isSingle = Self.answersOnClick(gate)
        VStack(alignment: .leading, spacing: 12) {
            ForEach(gate.questions, id: \.question) { question in
                VStack(alignment: .leading, spacing: 4) {
                    if gate.questions.count > 1 || question.multiSelect {
                        Text(question.question).fixedSize(horizontal: false, vertical: true)
                        if question.multiSelect {
                            Text("Pick one or more.").font(.callout).foregroundStyle(Theme.quiet)
                        }
                    }
                    ForEach(Array(question.options.enumerated()), id: \.element.id) { index, option in
                        OptionRow(
                            option: option,
                            // One set of numbers is only clear for one question.
                            number: isNumbered && gate.questions.count == 1 && index < 9 ? index + 1 : nil,
                            allowsSeveral: question.multiSelect,
                            isPicked: isSingle ? nil : draft.question.picked[question.question]?.contains(option.label) == true
                        ) {
                            pick(option, in: question)
                        }
                    }
                    if !isSingle {
                        TextField("Something else", text: Binding(
                            get: { draft.question.typed[question.question] ?? "" },
                            set: { draft.question.type($0, in: question) }
                        ))
                        .textFieldStyle(.roundedBorder)
                        .accessibilityLabel("Another answer for: \(question.question)")
                    }
                }
            }
        }
        .disabled(model.progress[session.sessionKey] == .sending)
    }

    static func answersOnClick(_ gate: PendingGateInfo) -> Bool {
        gate.questions.count == 1 && !gate.questions[0].multiSelect
    }

    private func pick(_ option: GateQuestionOption, in question: GateQuestionItem) {
        if Self.answersOnClick(gate) {
            model.decide(gate, in: session, decision: .allow, answers: [question.question: option.label])
        } else {
            model.draft(for: session).question.toggle(option.label, in: question)
        }
    }
}

private struct OptionRow: View {
    let option: GateQuestionOption
    /// Shown as "⌘1", with Command so that a digit typed anywhere stays a digit.
    let number: Int?
    let allowsSeveral: Bool
    /// Nil when a click answers right away.
    let isPicked: Bool?
    let action: () -> Void
    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 8) { mark; Text(option.label).fixedSize(); Spacer(minLength: 12); hint?.fixedSize(); key }
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    mark
                    VStack(alignment: .leading, spacing: 2) { Text(option.label); hint }
                    Spacer(minLength: 0)
                    key
                }
            }
            .multilineTextAlignment(.leading)
            .padding(.horizontal, 9)
            .padding(.vertical, 6)
            .frame(maxWidth: .infinity, minHeight: 28, alignment: .leading)
            .background(.primary.opacity(isHovered ? 0.12 : 0.07), in: .rect(cornerRadius: 7))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .keyboardShortcut(number.map { KeyboardShortcut(KeyEquivalent(Character("\($0)")), modifiers: .command) })
        .onHover { isHovered = $0 }
        .accessibilityLabel([option.label, option.description].compactMap { $0 }.joined(separator: ", "))
        .accessibilityAddTraits(isPicked == true ? .isSelected : [])
    }

    @ViewBuilder
    private var mark: some View {
        if let isPicked {
            let shape = allowsSeveral ? "square" : "circle"
            Image(systemName: isPicked ? "checkmark.\(shape).fill" : shape)
                .foregroundStyle(isPicked ? Theme.action : Theme.quiet)
        }
    }

    @ViewBuilder
    private var key: some View {
        if let number { Text("\u{2318}\(number)").font(.callout).foregroundStyle(Theme.quiet).fixedSize() }
    }

    private var hint: Text? {
        guard let text = option.description, !text.isEmpty else { return nil }
        return Text(text).font(.callout).foregroundStyle(Theme.quiet)
    }
}

/// Free text or Send, the time left, and the way to answer in the agent itself.
struct QuestionActions: View {
    let session: SessionSnapshot
    let gate: PendingGateInfo
    let nowMs: Int64
    var isBar = false
    @Environment(MacAppModel.self) private var model

    var body: some View {
        let draft = model.draft(for: session)
        VStack(alignment: .leading, spacing: 9) {
            if QuestionOptions.answersOnClick(gate) {
                if !isBar { InlineMessageField(session: session, prompt: "Something else") }
                AnswerRow(session: session, gate: gate, nowMs: nowMs) {}
            } else {
                AnswerRow(session: session, gate: gate, nowMs: nowMs) {
                    Button("Send") {
                        model.decide(
                            gate, in: session, decision: .allow,
                            answers: draft.question.answers(for: gate.questions)
                        )
                    }
                    .primaryButtonStyle()
                    .disabled(!draft.question.isComplete(for: gate.questions))
                }
            }
        }
    }
}
