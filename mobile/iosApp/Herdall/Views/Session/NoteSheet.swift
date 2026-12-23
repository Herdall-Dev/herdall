import HerdallShared
import SwiftUI

/// A note for an agent that is busy or waits for an answer. The message box covers the plain case;
/// this also lets you choose when the note arrives, for agents that can do both.
struct NoteSheet: View {
    let session: SessionSnapshot
    let mode: SteeringMode

    @Environment(HerdallAppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @StateObject private var voice = IosVoiceDictator()
    @State private var text = ""
    @State private var waitsForTurnEnd = false
    @State private var confirmsDiscard = false
    @State private var problem: String?
    @State private var isSending = false
    @FocusState private var isWriting: Bool

    private var note: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var chosenMode: SteeringMode { waitsForTurnEnd ? .turnEnd : mode }
    private var confirmation: String { session.noteConfirmation(mode: chosenMode) }

    var body: some View {
        NavigationStack {
            Form {
                Group {
                    if let problem {
                        Section { ProblemLine(message: problem) }
                    }
                    Section {
                        HStack(alignment: .bottom, spacing: 0) {
                            TextField(
                                L10n.noteFor(session.plainAgentName), text: $text,
                                prompt: .placeholder(L10n.noteFor(session.plainAgentName)), axis: .vertical
                            )
                            .lineLimit(3...12)
                            .focused($isWriting)
                            .padding(.vertical, 6)
                            DictationButton(voice: voice, text: $text)
                        }
                        .listRowInsets(EdgeInsets(top: 4, leading: 20, bottom: 4, trailing: 4))
                        Menu(L10n.requestSuggestions) {
                            ForEach(suggestions, id: \.self) { suggestion in
                                Button(suggestion) { text = suggestion }
                            }
                        }
                    } footer: {
                        if let error = voice.errorMessage { Text(error).foregroundStyle(Color.quietText) }
                    }
                    Section {
                        if session.canChooseNoteTime {
                            Picker(L10n.noteWhen, selection: $waitsForTurnEnd) {
                                Text(L10n.noteNextStep).tag(false)
                                Text(L10n.noteTurnEnd).tag(true)
                            }
                        }
                    } footer: {
                        Text(confirmation).foregroundStyle(Color.quietText)
                    }
                }
                .solidRows()
            }
            .navigationTitle(L10n.menuNote)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    CloseButton { note.isEmpty ? dismiss() : (confirmsDiscard = true) }
                        .confirmationDialog(
                            L10n.noteDiscardTitle, isPresented: $confirmsDiscard, titleVisibility: .visible
                        ) {
                            Button(L10n.commonDiscard, role: .destructive) { dismiss() }
                            Button(L10n.noteKeep, role: .cancel) {}
                        }
                }
                ToolbarItem(placement: .confirmationAction) {
                    ConfirmButton(title: L10n.requestSend, systemImage: "arrow.up", action: send)
                        .disabled(note.isEmpty || isSending || model.steeringBusy || model.isOffline)
                }
            }
            .topBar()
        }
        .resizableSheet()
        .interactiveDismissDisabled(!note.isEmpty)
        .onAppear {
            isWriting = true
            model.isWritingNote = true
        }
        .onDisappear {
            voice.stop()
            model.isWritingNote = false
        }
        // An alert or a link opens another screen. Only written text keeps this one in front.
        .onChange(of: model.hasPendingLink) { _, waits in if waits, note.isEmpty { dismiss() } }
    }

    private var suggestions: [String] {
        [L10n.suggestTests, L10n.suggestSmall, L10n.suggestUnrelated, L10n.suggestExplain, L10n.suggestSummarize]
    }

    /// Closes once the computer has the note. Until then the text stays, so nothing is lost.
    private func send() {
        voice.stop()
        problem = nil
        isSending = true
        HerdallHaptics.confirm()
        model.clearActionError()
        let done = confirmation
        guard model.enqueueSteering(sessionKey: session.sessionKey, mode: chosenMode, text: note) else {
            isSending = false
            return
        }
        Task {
            let arrived = await model.messageArrived()
            isSending = false
            if arrived {
                model.confirm(done)
                dismiss()
            } else {
                problem = model.takeActionError()
            }
        }
    }
}
