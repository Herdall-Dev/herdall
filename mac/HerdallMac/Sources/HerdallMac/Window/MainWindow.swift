import HerdallMacCore
import SwiftUI

/// The big window: every session on the left, one of them on the right.
struct MainWindow: View {
    @Environment(MacAppModel.self) private var model
    @AppStorage("herdall.mac.windowGrouping.v1") private var grouping = SidebarGrouping.state

    var body: some View {
        @Bindable var model = model
        NavigationSplitView {
            Sidebar(grouping: $grouping)
                .navigationSplitViewColumnWidth(min: 260, ideal: 300, max: 400)
        } detail: {
            if let key = model.windowSelection, let session = model.session(key) {
                SessionDetail(session: session).id(key)
            } else {
                NothingSelected()
            }
        }
        .frame(minWidth: 760, minHeight: 460)
        .navigationTitle("Herdall")
        .hidesToolbarTitle()
        .sheet(item: $model.windowSheet) { sheet in
            switch sheet {
            case .limits:
                SheetFrame(title: "Limits", width: 440) { LimitsView() }
            case .history:
                SheetFrame(title: "History", width: 480) {
                    HistoryView { key in
                        model.windowSelection = key
                        model.windowSheet = nil
                    }
                }
            case .handoff:
                SheetFrame(title: "Hand off", width: 480, onClose: model.closeHandoff) { HandoffView() }
            case .activityLog(let key):
                ActivityLogView(sessionKey: key)
            case .note(let key):
                NoteSheet(sessionKey: key)
            }
        }
        .tracksDockPresence(.main)
        .background(WindowObserver(onShow: { model.mainWindow = $0 }, onHide: { model.mainWindow = nil }))
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.didChangeOcclusionStateNotification)) { _ in
            model.markResultsOnScreen()
        }
        .onChange(of: model.windowSelection, initial: true) { _, key in
            if let key, let session = model.session(key) { model.markOpened(session) }
            model.settleOpened(except: key.map { [$0] } ?? [])
        }
        .onAppear { selectSomething() }
        .onChange(of: model.missionState.isInitialLoaded) { selectSomething() }
        .onDisappear { model.windowClosed() }
    }

    /// Never an empty right side when there is something to show.
    private func selectSomething() {
        guard model.windowSelection == nil else { return }
        model.windowSelection = model.missionState
            .inboxSections(seenOutcomes: model.seenOutcomes, nowMs: MacAppModel.nowMs).first?.rows.first?.sessionKey
    }
}

private struct NothingSelected: View {
    @Environment(MacAppModel.self) private var model

    var body: some View {
        if model.missionState.sessions.isEmpty {
            VStack(alignment: .leading, spacing: 16) {
                ConnectionLine()
                if model.missionState.isInitialLoaded { FirstRunView() }
            }
            .frame(width: 360)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            Text("Pick a session.")
                .foregroundStyle(Theme.quiet)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}

/// Title, content and Done, as tall as the content.
struct SheetFrame<Content: View>: View {
    let title: String
    let width: CGFloat
    var onClose: () -> Void = {}
    @ViewBuilder let content: Content
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(title).font(.headline).padding([.horizontal, .top], 20)
            HuggingScroll(maxHeight: 520) { content.padding(20) }
            Divider()
            HStack {
                Spacer()
                Button("Done") {
                    onClose()
                    dismiss()
                }
                .keyboardShortcut(.cancelAction)
            }
            .padding(12)
        }
        .frame(width: width)
    }
}

/// A note while the agent waits: read at its next step, without answering the request.
private struct NoteSheet: View {
    let sessionKey: String
    @Environment(MacAppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var text = ""
    @State private var waitsForTurnEnd = false
    @State private var problem: String?
    @State private var isSending = false

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let session = model.session(sessionKey) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Note for \(session.plainAgentName)").font(.headline)
                    // The window behind may show another session by now.
                    Text(session.displayTitle).foregroundStyle(Theme.quiet).lineLimit(1)
                }
            }
            TextField("Note", text: $text, axis: .vertical)
                .lineLimit(3...8)
                .textFieldStyle(.roundedBorder)
                .onSubmit(send)
            if model.session(sessionKey)?.canChooseNoteTime == true {
                Picker("Deliver", selection: $waitsForTurnEnd) {
                    Text("At the next step").tag(false)
                    Text("When this turn ends").tag(true)
                }
                .fixedSize()
            }
            if let problem {
                Text(problem).foregroundStyle(Theme.failedText).fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                if isSending { ProgressView().controlSize(.small) }
                Spacer()
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Send", action: send)
                    .keyboardShortcut(.defaultAction)
                    .disabled(text.isBlank || isSending)
            }
        }
        .padding(20)
        .frame(width: 400)
    }

    /// Closes only once the note has arrived, so nothing typed is lost.
    private func send() {
        guard !text.isBlank, !isSending else { return }
        isSending = true
        problem = nil
        Task {
            problem = await model.sendNote(
                text.trimmingCharacters(in: .whitespacesAndNewlines), to: sessionKey, atTurnEnd: waitsForTurnEnd
            )
            isSending = false
            if let problem { postAccessibilityAnnouncement(problem) } else { dismiss() }
        }
    }
}
