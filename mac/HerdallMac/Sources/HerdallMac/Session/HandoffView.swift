import HerdallMacCore
import SwiftUI

/// "Continue with": who takes over, the brief, and the way to start. A page in the panel, a sheet
/// in the window.
struct HandoffView: View {
    @Environment(MacAppModel.self) private var model
    @State private var showsBrief = false

    var body: some View {
        if let state = model.handoff, let session = model.missionState.sessions[state.sessionKey] {
            VStack(alignment: .leading, spacing: 14) {
                if state.response?.sourceStillRunning == true {
                    warning("\(session.plainAgentName) is still working on this. Stop it first, or both will change the same files.")
                } else if limitWarning(session, nowMs: MacAppModel.nowMs) != nil {
                    TimelineView(.periodic(from: .now, by: 30)) { context in
                        if let text = limitWarning(session, nowMs: context.date.ms) { warning(text) }
                    }
                }
                choices(state)
                brief(state)
                if let problem = state.problem {
                    Text(problem).foregroundStyle(Theme.failedText).fixedSize(horizontal: false, vertical: true)
                }
                if let note = state.note {
                    Text(note).fixedSize(horizontal: false, vertical: true)
                }
                buttons(state)
            }
            .onChange(of: state.problem ?? state.note, initial: true) { _, text in
                if let text { postAccessibilityAnnouncement(text) }
            }
        } else {
            Text("This session is gone.").foregroundStyle(Theme.quiet)
        }
    }

    private func warning(_ text: String) -> some View {
        Text(text)
            .foregroundStyle(Theme.warningText)
            .fixedSize(horizontal: false, vertical: true)
    }

    /// Claude goes on by itself after the reset, and then two agents would work in one folder.
    private func limitWarning(_ session: SessionSnapshot, nowMs: Int64) -> String? {
        guard let advice = model.limitAdvice(for: session, nowMs: nowMs), let reset = advice.resetAtMs else { return nil }
        return advice.handoffWarning(when: resetMoment(reset, nowMs: nowMs))
    }

    @ViewBuilder
    private func choices(_ state: HandoffState) -> some View {
        let choices = model.handoffChoices(for: state.sessionKey)
        if choices.isEmpty {
            if state.isBusy {
                HStack(spacing: 7) {
                    ProgressView().controlSize(.small)
                    Text("Writing the brief").foregroundStyle(Theme.quiet)
                }
            } else if state.problem == nil {
                Text("No other agent is set up on this Mac. You can still copy the brief.")
                    .foregroundStyle(Theme.quiet)
                    .fixedSize(horizontal: false, vertical: true)
            }
        } else {
            VStack(alignment: .leading, spacing: 6) {
                Text("Continue with").fontWeight(.semibold)
                ForEach(choices) { choice in
                    let isPicked = state.target == choice.agent
                    Button { model.selectHandoffTarget(choice.agent) } label: {
                        HStack(spacing: 8) {
                            Image(systemName: isPicked ? "largecircle.fill.circle" : "circle")
                                .foregroundStyle(isPicked ? Theme.action : Theme.quiet)
                            Text(choice.name)
                            Spacer(minLength: 8)
                            Text(choice.limitLine)
                                .foregroundStyle(choice.isLow ? Theme.warningText : Theme.quiet)
                                .monospacedDigit()
                        }
                        .frame(minHeight: 24)
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(isPicked ? .isSelected : [])
                }
            }
        }
    }

    @ViewBuilder
    private func brief(_ state: HandoffState) -> some View {
        if let response = state.response {
            DisclosureGroup("The brief", isExpanded: $showsBrief) {
                ScrollView {
                    Text(response.briefMarkdown)
                        .font(.callout.monospaced())
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(10)
                }
                .frame(height: 200)
                .background(Theme.codeFill, in: .rect(cornerRadius: 7))
                .overlay { RoundedRectangle(cornerRadius: 7).strokeBorder(.separator, lineWidth: 1) }
                .padding(.top, 4)
            }
        }
    }

    private func buttons(_ state: HandoffState) -> some View {
        let name = state.target?.plainName
        let isSameAgent = state.isSameAgent
        let canStart = state.target.map(model.agentsToStart.contains) ?? false
        // These run without a window, in a mode that cannot write files.
        let canStartReadOnly = state.target == .codex || state.target == .gemini
        let canOpen = state.response?.candidates.first { $0.agent == state.target }?.supportsGuiFocus ?? false
        return VStack(alignment: .trailing, spacing: 9) {
            HStack(spacing: 8) {
                Button("Copy brief") { model.copyHandoffBrief(openTarget: false) }
                if canStart, let name {
                    Button(isSameAgent ? "Start a new \(name) session" : "Start \(name)") { model.startHandoffInTerminal() }
                        .primaryButtonStyle()
                } else if canOpen, let name {
                    Button("Copy and open \(name)") { model.copyHandoffBrief(openTarget: true) }
                        .primaryButtonStyle()
                }
            }
            .controlSize(.large)
            if canStart, let name {
                Text("Opens a terminal in the project folder. \(name) starts in plan mode: it reads the brief, says what it understood and waits for your OK.")
                    .foregroundStyle(Theme.quiet)
                    .multilineTextAlignment(.trailing)
                    .fixedSize(horizontal: false, vertical: true)
                if canOpen {
                    Button("Copy and open the \(name) app") { model.copyHandoffBrief(openTarget: true) }
                        .buttonStyle(.link)
                }
            }
            if canStartReadOnly, let name {
                Button(isSameAgent ? "Start a new \(name) session in read-only plan mode" : "Start \(name) in read-only plan mode") { model.startReadOnlyHandoff() }
                    .buttonStyle(.link)
            }
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
        .disabled(state.response == nil || state.isBusy)
    }
}
