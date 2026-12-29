import HerdallMacCore
import SwiftUI

/// Everything else a session can do. The same items on a row's context menu, in the window's
/// toolbar and in the menu bar.
struct SessionMenu: View {
    let session: SessionSnapshot
    /// The toolbar already has these.
    var skipsToolbarItems = false
    @Environment(MacAppModel.self) private var model

    var body: some View {
        if !skipsToolbarItems {
            if session.hasTerminal {
                Button(session.terminalTitle, systemImage: session.terminalSymbol) { model.goToTerminal(session) }
            }
            if isHere {
                Button("Hand off\u{2026}", systemImage: "arrow.left.arrow.right") { model.openHandoff(for: key) }
            }
            if isListed {
                Button(session.muted ? "Unmute" : "Mute", systemImage: session.muted ? "bell" : "bell.slash") {
                    model.muteSession(key, muted: !session.muted)
                }
            }
        }
        if let gate = answerableGate {
            Button(session.answerThereTitle, systemImage: "arrow.uturn.backward") {
                model.decide(gate, in: session, decision: .deferToTerminal)
            }
        }
        if isListed {
            Button(session.pinned ? "Unpin" : "Pin to the top", systemImage: session.pinned ? "pin.slash" : "pin") {
                model.pinSession(key, pinned: !session.pinned)
            }
            if isHere {
                Toggle("Notify me when it is done", systemImage: "bell.badge", isOn: Binding(
                    get: { session.watched }, set: { model.notifyWhenDone(key, on: $0) }
                ))
            }
            Divider()
        }
        // While it works the message box takes notes too, but only the sheet can hold one until the turn ends.
        if box.noteMode != nil, session.status == .waitingInput || (session.status == .running && session.canChooseNoteTime) {
            Button("Add a note\u{2026}", systemImage: "square.and.pencil") { model.openSheet(.note(key)) }
        }
        if session.status == .running, model.capabilities(for: session).canSteer {
            Button("Pause at the next step", systemImage: "pause") { model.pause(session) }
                .disabled(session.brakePending)
        }
        if isHere {
            Button("Activity log\u{2026}", systemImage: "list.bullet") { model.openSheet(.activityLog(key)) }
            Button("Copy brief", systemImage: "doc.on.doc") { model.copyBrief(for: key) }
        }
        if isHere, let plan = session.activePlanPath {
            Button("Open the plan", systemImage: "doc.text") { model.openFile(plan, in: session) }
        }
        if let url = session.pullRequest?.openableURL {
            Link(session.pullRequest?.isMergeRequest == true ? "Open the merge request" : "Open the pull request", destination: url)
        }
        if isHere, let root = session.projectRoot ?? session.cwd {
            Button("Show the folder in Finder", systemImage: "folder") { model.revealFile(root, in: session) }
        }
        if isListed, session.canDismiss {
            Divider()
            Button("Remove from the list", systemImage: "xmark") { model.dismissSession(key) }
        }
    }

    private var answerableGate: PendingGateInfo? {
        let state = session.answerState(
            capabilities: model.capabilities(for: session), hostName: nil, nowMs: MacAppModel.nowMs
        )
        return state?.canAnswerHere == true && model.progress[key] != .sending ? session.waiting?.gate : nil
    }

    private var key: String { session.sessionKey }

    /// The steps, files and process of a cloud session are on its own machine.
    private var isHere: Bool { session.cloud == nil }

    /// A session from the history has no place in the list to pin, mute or remove.
    private var isListed: Bool { model.isListed(key) }

    private var box: MessageBox {
        session.messageBox(capabilities: model.capabilities(for: session), hostName: nil, nowMs: MacAppModel.nowMs)
    }
}
