import HerdallMacCore
import SwiftUI

/// The text field inside an open panel row.
struct InlineMessageField: View {
    let session: SessionSnapshot
    /// Replaces the box's own label, for example "Something else" under a question's options.
    var prompt: String?
    @Environment(MacAppModel.self) private var model

    var body: some View {
        let box = session.messageBox(
            capabilities: model.capabilities(for: session), hostName: nil, nowMs: MacAppModel.nowMs,
            quotas: model.missionState.quotas
        )
        if box.isAvailable {
            @Bindable var draft = model.draft(for: session)
            HStack(alignment: .bottom, spacing: 8) {
                TextField(prompt ?? box.placeholder, text: $draft[box.kind], axis: .vertical)
                    .lineLimit(1...5)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit { model.send(draft[box.kind], box: box, in: session) }
                Button("Send") { model.send(draft[box.kind], box: box, in: session) }
                    .disabled(draft[box.kind].isBlank)
            }
            .controlSize(.large)
            .disabled(model.progress[session.sessionKey] == .sending)
        } else if let reason = box.reason {
            BoxReason(session: session, reason: reason, canTurnOnReplies: box.canTurnOnOpenReplies)
        }
    }
}

/// The message field at the bottom of the window: the one place with glass there.
struct MessageBar: View {
    let session: SessionSnapshot
    var prompt: String?
    @Environment(MacAppModel.self) private var model

    var body: some View {
        let box = session.messageBox(
            capabilities: model.capabilities(for: session), hostName: nil, nowMs: MacAppModel.nowMs,
            quotas: model.missionState.quotas
        )
        if box.isAvailable {
            @Bindable var draft = model.draft(for: session)
            GlassGroup(spacing: 4) {
                HStack(alignment: .bottom, spacing: 8) {
                    TextField(prompt ?? box.placeholder, text: $draft[box.kind], axis: .vertical)
                        .textFieldStyle(.plain)
                        .lineLimit(1...6)
                        .onSubmit { model.send(draft[box.kind], box: box, in: session) }
                        .padding(.horizontal, 13)
                        .padding(.vertical, 8)
                        .floatingGlass(in: .rect(cornerRadius: 16))
                    Button("Send") { model.send(draft[box.kind], box: box, in: session) }
                        .sendButtonStyle()
                        .controlSize(.large)
                        .disabled(draft[box.kind].isBlank)
                }
            }
            .disabled(model.progress[session.sessionKey] == .sending)
        } else if let reason = box.reason {
            BoxReason(session: session, reason: reason, canTurnOnReplies: box.canTurnOnOpenReplies)
        }
    }
}

/// Why nothing can be sent. When it is only a switch on this Mac, the switch is right here.
private struct BoxReason: View {
    let session: SessionSnapshot
    let reason: String
    let canTurnOnReplies: Bool
    @Environment(MacAppModel.self) private var model

    private var notesAreOff: Bool {
        session.cloud == nil && session.status == .running && !(model.access.steering.enabled && model.access.steering.allowLocalMac)
    }

    var body: some View {
        HStack(spacing: 10) {
            Text(reason)
                .foregroundStyle(Theme.quiet)
                .fixedSize(horizontal: false, vertical: true)
            if session.cloud != nil, session.hasTerminal {
                Spacer(minLength: 0)
                Button(session.terminalTitle) { model.goToTerminal(session) }
            } else if notesAreOff {
                Spacer(minLength: 0)
                Button("Turn on notes") { Task { await model.setNotesOnThisMac(true) } }
                    .disabled(model.setupBusy)
            } else if canTurnOnReplies {
                Spacer(minLength: 0)
                if model.isSettingUpOpenReplies {
                    ProgressView().controlSize(.small)
                    Text("Setting up").foregroundStyle(Theme.quiet)
                } else {
                    Button("Turn on replies") { model.turnOnOpenReplies(for: session) }
                        .disabled(model.setupBusy)
                }
            }
        }
        .font(.callout)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

extension SessionSnapshot {
    /// "Go to terminal", or the app's name for sessions that live in a window or in the cloud.
    var terminalTitle: String {
        if cloud != nil { return "Open in \(plainAgentName)" }
        return asksInWindow ? "Go to \(plainAgentName)" : "Go to terminal"
    }

    var terminalSymbol: String { cloud == nil ? "terminal" : "arrow.up.forward.app" }

    /// False for a cloud session whose page nobody knows.
    var hasTerminal: Bool { cloud == nil || cloud?.openableURL != nil }

    /// Hands a request back to where the agent itself asks.
    var answerThereTitle: String { asksInWindow ? "Answer in \(plainAgentName)" : "Answer in the terminal" }

    var asksInWindow: Bool { surface == .ide || surface == .desktop }
}

extension String {
    var isBlank: Bool { allSatisfy(\.isWhitespace) }
}
