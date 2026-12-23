import HerdallShared
import SwiftUI

/// What a waiting agent asks: the edit, the command, the plan or the questions, in full.
struct RequestContent: View {
    let screen: SessionScreen
    @Bindable var answer: AnswerFlow
    let sendAnswers: ([String: String]) -> Void

    private var session: SessionSnapshot { screen.session }

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            if let gate = screen.gate {
                if gate.asksQuestions {
                    QuestionList(
                        questions: gate.questions,
                        answer: screen.canAnswer ? answer : nil,
                        isOneTap: gate.isOneTapQuestion,
                        send: sendAnswers
                    )
                } else {
                    request(gate)
                }
            } else if let waiting = session.waiting, !waiting.questions.isEmpty {
                QuestionList(questions: waiting.questions, answer: nil, isOneTap: false, send: { _ in })
            } else if let waiting = session.waiting {
                passive(waiting)
            }
            if !screen.canAnswer, let state = screen.answerState {
                VStack(alignment: .leading, spacing: 6) {
                    Text(state.sentence)
                    if let detail = state.detail { Text(detail).foregroundStyle(Color.quietText) }
                }
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, 4)
                .accessibilityElement(children: .combine)
            }
        }
        .disabled(answer.isBusy)
    }

    // MARK: - Edit, command, plan, tool

    @ViewBuilder
    private func request(_ gate: PendingGateInfo) -> some View {
        switch gate.kind {
        case .fileEdit:
            headline(gate)
            if let diff = gate.diffPreview, !diff.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    Card { DiffLines(text: diff) }
                    lineCounts(gate)
                }
            } else if !gate.commandPreview.isEmpty {
                CodeBlock(text: Self.readable(gate.commandPreview))
            }
        case .planApproval:
            headline(gate)
            if let plan = gate.planPreview, !plan.isEmpty {
                Card { OutcomeText(markdown: plan).padding(16) }
            }
        case .command:
            Text(L10n.requestWantsToRun).padding(.horizontal, 4)
            CodeBlock(text: gate.commandPreview.isEmpty ? gate.toolName : gate.commandPreview)
        default:
            headline(gate)
            if !gate.commandPreview.isEmpty { CodeBlock(text: Self.readable(gate.commandPreview)) }
        }
        risk(gate)
        if screen.canAnswer, gate.canRemember, let rule = gate.sessionRuleSuggestion {
            Card {
                Toggle(AllowRuleText.offer(rule), isOn: $answer.remembers)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 12)
            }
        }
    }

    /// "Wants to edit src/routes/login.ts" with the path in monospace. A path the line had to
    /// shorten follows in full.
    private func headline(_ gate: PendingGateInfo) -> some View {
        path(gate.targetPath?.trimmingCharacters(in: .whitespacesAndNewlines) ?? "", in: session.inboxLine)
    }

    private func path(_ target: String, in line: String) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(Self.marking(target, in: line))
            if !target.isEmpty, !line.contains(target) {
                Text(target).font(.footnote.monospaced()).foregroundStyle(Color.quietText).textSelection(.enabled)
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .padding(.horizontal, 4)
    }

    @ViewBuilder
    private func lineCounts(_ gate: PendingGateInfo) -> some View {
        let added = gate.linesAdded?.intValue ?? 0
        let removed = gate.linesRemoved?.intValue ?? 0
        if added + removed > 0 {
            HStack {
                Spacer(minLength: 0)
                LineDelta(added: added, removed: removed)
            }
            .padding(.horizontal, 12)
        }
    }

    @ViewBuilder
    private func risk(_ gate: PendingGateInfo) -> some View {
        let reasons = gate.riskReasons
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
            .map { $0.hasSuffix(".") ? $0 : "\($0)." }
            .joined(separator: " ")
        if gate.isHighRisk {
            Text("\(Text(L10n.requestHighRisk).bold().foregroundStyle(Color.stateFailed)) \(reasons)")
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, 4)
        } else if !reasons.isEmpty {
            QuietLine(reasons)
        }
    }

    // MARK: - Asked somewhere else

    @ViewBuilder
    private func passive(_ waiting: WaitingState) -> some View {
        let code = waiting.passiveApprovalCodePreview
        let line = session.inboxLine
        if waiting.hasPassiveApprovalDetail, let code, !waiting.namesFile {
            Text(line.contains(code) ? L10n.requestWantsToRun : line).padding(.horizontal, 4)
            CodeBlock(text: code)
        } else if waiting.namesFile, let code {
            path(code, in: line)
        } else {
            Text(line).fixedSize(horizontal: false, vertical: true).padding(.horizontal, 4)
        }
        if waiting.hasPassiveApprovalDetail, let caption = waiting.passiveApprovalCaption, !line.contains(caption) {
            QuietLine(caption)
        }
    }

    // MARK: - Text helpers

    private static func marking(_ target: String, in line: String) -> AttributedString {
        var text = AttributedString(line)
        if !target.isEmpty, let range = text.range(of: target) {
            text[range].font = .callout.monospaced()
        }
        return text
    }

    /// Tool input arrives as one line of JSON; indent it so it can be read.
    private static func readable(_ raw: String) -> String {
        guard raw.hasPrefix("{"), let data = raw.data(using: .utf8),
              let object = try? JSONSerialization.jsonObject(with: data),
              let pretty = try? JSONSerialization.data(
                  withJSONObject: object, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
              ),
              let text = String(data: pretty, encoding: .utf8)
        else { return raw }
        return text
    }
}

// MARK: - Questions

struct QuestionList: View {
    let questions: [GateQuestionItem]
    /// Nil shows the options without a way to pick one.
    let answer: AnswerFlow?
    let isOneTap: Bool
    let send: ([String: String]) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 28) {
            ForEach(Array(questions.enumerated()), id: \.offset) { _, question in
                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        if questions.count > 1, let header = question.header, !header.isEmpty {
                            Text(header).font(.subheadline.weight(.semibold)).foregroundStyle(Color.quietText)
                        }
                        Text(question.question)
                            .font(.title3)
                            .fixedSize(horizontal: false, vertical: true)
                            .accessibilityAddTraits(.isHeader)
                        if question.multiSelect, answer != nil {
                            Text(L10n.requestChooseSome).font(.subheadline).foregroundStyle(Color.quietText)
                        }
                    }
                    .padding(.horizontal, 4)
                    if !question.options.isEmpty { options(question) }
                }
            }
        }
    }

    private func options(_ question: GateQuestionItem) -> some View {
        Card {
            ForEach(Array(question.options.enumerated()), id: \.offset) { index, option in
                if index > 0 { Divider().padding(.leading, 16) }
                if let answer {
                    Button {
                        HerdallHaptics.tick()
                        if isOneTap {
                            send([question.question: option.label])
                        } else {
                            answer.toggle(option.label, in: question)
                        }
                    } label: {
                        optionLabel(option, isPicked: picked(option, question))
                    }
                    .buttonStyle(RowPressStyle())
                    .accessibilityAddTraits(picked(option, question) == true ? .isSelected : [])
                } else {
                    optionLabel(option, isPicked: nil)
                }
            }
            if let answer, !isOneTap {
                Divider().padding(.leading, 16)
                OtherAnswerField(question: question, answer: answer)
            }
        }
    }

    private func picked(_ option: GateQuestionOption, _ question: GateQuestionItem) -> Bool? {
        isOneTap ? nil : answer?.picked[question.question]?.contains(option.label) == true
    }

    private func optionLabel(_ option: GateQuestionOption, isPicked: Bool?) -> some View {
        HStack(spacing: 12) {
            if let isPicked {
                Image(systemName: isPicked ? "checkmark.circle.fill" : "circle")
                    .imageScale(.large)
                    .foregroundStyle(isPicked ? Color.accentColor : Color.quietText)
                    .accessibilityHidden(true)
            }
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    Text(option.label).lineLimit(1)
                    Spacer(minLength: 0)
                    if let detail = option.detail, !detail.isEmpty {
                        Text(detail).font(.subheadline).foregroundStyle(Color.quietText).lineLimit(1)
                    }
                }
                VStack(alignment: .leading, spacing: 3) {
                    Text(option.label)
                    if let detail = option.detail, !detail.isEmpty {
                        Text(detail).font(.subheadline).foregroundStyle(Color.quietText)
                    }
                }
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .multilineTextAlignment(.leading)
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
        .frame(maxWidth: .infinity, minHeight: 52, alignment: .leading)
        .contentShape(.rect)
    }
}

private struct OtherAnswerField: View {
    let question: GateQuestionItem
    let answer: AnswerFlow

    var body: some View {
        let prompt = question.options.isEmpty ? L10n.requestYourAnswer : L10n.requestAnotherAnswer
        TextField(
            prompt,
            text: Binding {
                answer.typed[question.question] ?? ""
            } set: { text in
                answer.typed[question.question] = text
                if !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    answer.picked[question.question] = []
                }
            },
            prompt: .placeholder(prompt),
            axis: .vertical
        )
        .lineLimit(1...4)
        .padding(.horizontal, 16)
        .padding(.vertical, 14)
    }
}

/// List-style press feedback for rows inside a card.
struct RowPressStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(.primary)
            .background(configuration.isPressed ? Color(.systemFill) : .clear)
    }
}

private extension WaitingState {
    /// An edit or a read: the summary is a path, not a command.
    var namesFile: Bool {
        let tool = toolName?.lowercased() ?? ""
        return ["edit", "write", "patch", "replace", "create_file", "read", "view"].contains { tool.contains($0) }
    }
}

// MARK: - Allow rules

/// The daemon's rule patterns ("Edit src/routes/*", "cargo test*") in words.
enum AllowRuleText {
    private enum Rule {
        case folder(String), file(String), command(String)

        init(_ pattern: String) {
            let clean = pattern.trimmingCharacters(in: .whitespacesAndNewlines)
            if clean.hasPrefix("Edit ") {
                let path = String(clean.dropFirst(5))
                self = path.hasSuffix("/*") ? .folder(String(path.dropLast(2))) : .file(path)
            } else {
                self = .command(clean.hasSuffix("*") ? String(clean.dropLast()) : clean)
            }
        }
    }

    static func offer(_ pattern: String) -> String {
        switch Rule(pattern) {
        case .folder(let path): L10n.requestRuleFolder(path)
        case .file(let path): L10n.requestRuleFile(path)
        case .command(let start): L10n.requestRuleCommand(start)
        }
    }

    static func active(_ pattern: String) -> String {
        switch Rule(pattern) {
        case .folder(let path): L10n.rulesEditsIn(path)
        case .file(let path): L10n.rulesEditsTo(path)
        case .command(let start): L10n.rulesCommands(start)
        }
    }
}
