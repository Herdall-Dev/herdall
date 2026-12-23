import HerdallMacCore
import SwiftUI

/// A failed session: what happened and who could go on.
struct FailedView: View {
    let session: SessionSnapshot
    /// The window says the reason in its own heading and puts the buttons in its bottom bar.
    var showsButtons = true
    @Environment(MacAppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            if let error = session.lastError?.trimmingCharacters(in: .whitespacesAndNewlines), !error.isEmpty,
               error != session.inboxLine, !session.isQuotaLimitError
            {
                Text(error)
                    .foregroundStyle(Theme.quiet)
                    .lineLimit(6)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Text(session.failureSentence(choices: model.handoffChoices(for: session.sessionKey)))
                .fixedSize(horizontal: false, vertical: true)
            if showsButtons { FailedActions(session: session, showsTerminal: false) }
        }
        .task(id: session.lastEventAtMs) { model.prepareHandoff(for: session) }
    }
}

struct FailedActions: View {
    let session: SessionSnapshot
    /// The panel has no room for it; there it is in the row's menu.
    var showsTerminal = true
    @Environment(MacAppModel.self) private var model

    var body: some View {
        let best = model.handoffChoices(for: session.sessionKey).first(where: \.isRecommended)
        VStack(alignment: .leading, spacing: 8) {
            ProgressLine(session: session)
            HStack(spacing: 8) {
                if showsTerminal { Button(session.terminalTitle) { model.goToTerminal(session) } }
                Spacer(minLength: 0)
                Button("Copy brief") { model.copyBrief(for: session.sessionKey) }
                Button(best.map { "Hand off to \($0.name)" } ?? "Hand off") {
                    model.openHandoff(for: session.sessionKey, target: best?.agent)
                }
                .primaryButtonStyle()
            }
            .controlSize(.large)
        }
    }
}

/// The agent's last message.
struct OutcomeView: View {
    let session: SessionSnapshot
    /// Long messages scroll inside the panel and run on in the window.
    var maxHeight: CGFloat?

    var body: some View {
        if let text = session.lastOutcomeDetail ?? session.lastOutcomePreview, !text.isBlank {
            if let maxHeight {
                ScrollView { MarkdownText(markdown: text) }
                    .scrollBounceBehavior(.basedOnSize)
                    .frame(maxHeight: maxHeight)
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                MarkdownText(markdown: text)
            }
        }
    }
}
