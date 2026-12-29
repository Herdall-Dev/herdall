import HerdallMacCore
import SwiftUI

/// What a waiting session asks and, when it can be answered here, the way to answer it.
/// The panel shows both together; the window puts `AskActions` in its bottom bar.
struct AskView: View {
    let session: SessionSnapshot

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            AskContent(session: session)
            AskActions(session: session)
        }
    }
}

/// The full diff, command, plan or question.
struct AskContent: View {
    let session: SessionSnapshot
    /// More room in the window than in the panel.
    var maxHeight: CGFloat = 260
    /// In the window, Command and a number pick an answer.
    var numbersOptions = false
    @Environment(MacAppModel.self) private var model

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let state = session.answerState(
                capabilities: model.capabilities(for: session), hostName: nil, nowMs: context.date.ms
            )
            VStack(alignment: .leading, spacing: 9) {
                if let gate = session.waiting?.gate {
                    if gate.questions.isEmpty {
                        RequestBody(gate: gate, maxHeight: maxHeight)
                        RiskLine(gate: gate)
                    } else if state?.canAnswerHere == true {
                        QuestionOptions(session: session, gate: gate, isNumbered: numbersOptions)
                    } else {
                        QuestionList(questions: gate.questions)
                    }
                } else if let waiting = session.waiting {
                    // No request to answer here, but what it asks is still worth reading.
                    if !waiting.questions.isEmpty {
                        QuestionList(questions: waiting.questions)
                    } else if let code = waiting.passiveApprovalCodePreview, !session.inboxLine.contains(code) {
                        CommandView(text: code, maxHeight: maxHeight)
                    }
                }
            }
        }
    }
}

private struct RequestBody: View {
    let gate: PendingGateInfo
    let maxHeight: CGFloat

    var body: some View {
        if let diff = gate.diffPreview, !diff.isEmpty {
            DiffView(diff: diff, maxHeight: maxHeight)
        } else if let plan = gate.planPreview, !plan.isEmpty {
            ScrollView {
                MarkdownText(markdown: plan).padding(10)
            }
            .frame(maxHeight: maxHeight)
            .fixedSize(horizontal: false, vertical: true)
            .background(Theme.codeFill, in: .rect(cornerRadius: 7))
            .overlay { RoundedRectangle(cornerRadius: 7).strokeBorder(.separator, lineWidth: 1) }
        } else {
            CommandView(text: gate.commandPreview.isEmpty ? gate.toolName : gate.commandPreview, maxHeight: maxHeight)
        }
    }
}

/// "High risk. Pushes to a remote." Nothing for ordinary requests.
private struct RiskLine: View {
    let gate: PendingGateInfo

    var body: some View {
        if gate.riskLevel == .high {
            Text("\(Text("High risk.").bold().foregroundStyle(Theme.failedText)) \(reasons)")
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private var reasons: String {
        gate.riskReasons
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
            .map { $0.hasSuffix(".") ? $0 : "\($0)." }
            .joined(separator: " ")
    }
}

/// Questions that are answered somewhere else.
private struct QuestionList: View {
    let questions: [GateQuestionItem]

    var body: some View {
        ForEach(questions, id: \.question) { question in
            VStack(alignment: .leading, spacing: 3) {
                if questions.count > 1 { Text(question.question).fixedSize(horizontal: false, vertical: true) }
                ForEach(question.options) { option in
                    Text("\u{2022} \(option.label)").foregroundStyle(Theme.quiet)
                }
            }
        }
    }
}

/// Everything below the request: countdown and buttons, or one sentence and "Go to terminal".
struct AskActions: View {
    let session: SessionSnapshot
    /// In the window, buttons sit in a bar and answer to the keyboard through the menu.
    var isBar = false
    @Environment(MacAppModel.self) private var model

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let nowMs = context.date.ms
            let state = session.answerState(
                capabilities: model.capabilities(for: session), hostName: nil, nowMs: nowMs
            )
            VStack(alignment: .leading, spacing: 9) {
                ProgressLine(session: session)
                if model.progress[session.sessionKey] == .sending {
                    EmptyView()
                } else if let state {
                    if state.canAnswerHere, let gate = session.waiting?.gate {
                        if gate.questions.isEmpty {
                            ApprovalActions(session: session, gate: gate, nowMs: nowMs, isBar: isBar)
                        } else {
                            QuestionActions(session: session, gate: gate, nowMs: nowMs, isBar: isBar)
                        }
                    } else if let offer = model.answerOffer(for: session, state: state) {
                        OfferView(session: session, offer: offer)
                    } else {
                        ElsewhereView(session: session, state: state)
                    }
                }
            }
        }
    }
}

/// "Claude is still asking in the terminal." and the way there.
private struct ElsewhereView: View {
    let session: SessionSnapshot
    let state: AnswerState
    @Environment(MacAppModel.self) private var model

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text(state.sentence)
                if let detail = state.detail { Text(detail) }
                if state.canBeSwitchedOn { SettingsLink("Open Settings", tab: .agents) }
            }
            .font(.callout)
            .foregroundStyle(Theme.quiet)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            if session.hasTerminal {
                Button(session.terminalTitle) { model.goToTerminal(session) }
                    .controlSize(.large)
            }
        }
    }
}

private struct OfferView: View {
    let session: SessionSnapshot
    let offer: AnswerOffer
    @Environment(MacAppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            Text(offer.text).fixedSize(horizontal: false, vertical: true)
            if let joining = model.phonesJoining(offer) {
                Text(joining).fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 8) {
                Button("Not now") { decline() }
                    .buttonStyle(.link)
                    .font(.callout)
                Spacer(minLength: 0)
                Button(session.terminalTitle) {
                    decline()
                    model.goToTerminal(session)
                }
                Button("Turn on answering") { model.turnOnAnswering(for: session) }
                    .primaryButtonStyle()
            }
            .controlSize(.large)
        }
    }

    private func decline() { model.answeredOffers.insert(offer.agent.rawValue) }
}

/// What became of the last thing the user sent.
struct ProgressLine: View {
    let session: SessionSnapshot
    @Environment(MacAppModel.self) private var model

    var body: some View {
        switch model.progress[session.sessionKey] {
        case .sending:
            HStack(spacing: 7) {
                ProgressView().controlSize(.small)
                Text("Sending")
            }
            .foregroundStyle(Theme.quiet)
            .frame(minHeight: 28)
        case .note(let text):
            Text(text).fixedSize(horizontal: false, vertical: true)
        case .problem(let text, _):
            Text(text)
                .foregroundStyle(Theme.failedText)
                .fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)
        case nil:
            EmptyView()
        }
    }
}

/// Opens Settings on one tab. A menu bar app has to come forward first.
struct SettingsLink: View {
    let title: String
    let tab: SettingsTab
    @Environment(MacAppModel.self) private var model

    init(_ title: String, tab: SettingsTab) {
        self.title = title
        self.tab = tab
    }

    var body: some View {
        Button(title) {
            model.settingsTab = tab
            model.openWindowById?(.settings)
        }
        .buttonStyle(.link)
    }
}
