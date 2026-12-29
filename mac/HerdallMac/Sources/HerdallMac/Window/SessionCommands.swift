import HerdallMacCore
import SwiftUI

extension FocusedValues {
    @Entry var selectedSession: SessionSnapshot?
}

/// Every toolbar action also has a menu item and a shortcut, for the session in the front window.
struct SessionCommands: Commands {
    let model: MacAppModel
    @FocusedValue(\.selectedSession) private var focused

    var body: some Commands {
        CommandGroup(replacing: .newItem) {}
        CommandGroup(replacing: .appSettings) {
            Button("Settings\u{2026}") { model.openWindowById?(.settings) }.keyboardShortcut(",")
        }
        CommandGroup(after: .textEditing) {
            Button("Find a session") {
                model.openWindowById?(.main)
                model.isSearching = true
            }
            .keyboardShortcut("f")
        }
        CommandMenu("Session") {
            // The focused value is a copy; the live one decides.
            if let session = focused.flatMap({ model.session($0.sessionKey) }) {
                let gate = answerable(session)
                let draft = model.draft(for: session)
                Button("Allow") { if let gate { ApprovalActions.allow(gate, in: session, model: model) } }
                    .keyboardShortcut(.return)
                    .disabled(gate == nil || draft.isDenying || draft.isConfirmingRisk)
                Button("Deny\u{2026}") { draft.isDenying = true }
                    .keyboardShortcut(.delete)
                    .disabled(gate == nil || draft.isDenying)
                Divider()
                Button(session.terminalTitle) { model.goToTerminal(session) }
                    .keyboardShortcut("t")
                    .disabled(!session.hasTerminal)
                Button("Hand off\u{2026}") { model.openHandoff(for: session.sessionKey) }
                    .keyboardShortcut("h", modifiers: [.command, .option, .shift])
                    .disabled(session.cloud != nil)
                Button(session.muted ? "Unmute" : "Mute") {
                    model.muteSession(session.sessionKey, muted: !session.muted)
                }
                .keyboardShortcut("m", modifiers: [.command, .shift])
                .disabled(!model.isListed(session.sessionKey))
                // The main menu is outside every window, so nothing hands it the model.
                SessionMenu(session: session, skipsToolbarItems: true).environment(model)
            } else {
                Text("No session selected")
            }
        }
        CommandGroup(before: .windowArrangement) {
            Button("Limits") { model.openSheet(.limits) }.keyboardShortcut("l")
            Button("Floating panel") { model.toggleFloatingHud() }
        }
    }

    /// The request, if Allow and Deny can go through here right now.
    private func answerable(_ session: SessionSnapshot) -> PendingGateInfo? {
        guard let gate = session.waiting?.gate, gate.questions.isEmpty, model.progress[session.sessionKey] != .sending,
              session.answerState(
                  capabilities: model.capabilities(for: session), hostName: nil, nowMs: MacAppModel.nowMs
              )?.canAnswerHere == true
        else { return nil }
        return gate
    }
}
