import HerdallShared
import SwiftUI

/// Hands a task to another agent: pause the old one if it still works, choose who continues, then
/// copy the brief. A read-only plan is the second way.
struct HandoffSheet: View {
    let sessionKey: String

    @Environment(HerdallAppModel.self) private var model
    @State private var target: AgentKind?

    private var session: SessionSnapshot? { model.missionState.sessions[sessionKey] }

    /// An answer for another session is an old one.
    private var response: HandoffResponse? {
        model.handoffState.flatMap { $0.sessionKey == sessionKey ? $0 : nil }
    }

    private var brief: String { response?.briefMarkdown ?? "" }

    /// A brief names the agent it is for, and the one here can still be for the agent picked before.
    private var isReady: Bool {
        guard let target, let response else { return false }
        return !model.handoffBusy && response.isBriefFor(agent: target)
    }

    var body: some View {
        NavigationStack {
            Form {
                Group {
                    if let error = model.handoffError, !error.isEmpty {
                        // The plan has errors too, and for those loading the brief again is no way out.
                        Section { ProblemLine(message: error, retry: isReady ? nil : { load(target) }) }
                    }
                    if let session, session.status.isActive { stillWorking(session) }
                    if let response {
                        choices(response)
                        if let target { second(target) }
                    } else if model.handoffError == nil {
                        HStack(spacing: 10) {
                            ProgressView()
                            Text(L10n.detailPreparingBrief).foregroundStyle(Color.quietText)
                        }
                    }
                }
                .solidRows()
            }
            .navigationTitle(L10n.handoffTitle)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CloseButton { model.closeHandoffSheet() } }
                ToolbarItem(placement: .confirmationAction) {
                    ConfirmButton(title: L10n.handoffCopyBrief, systemImage: "doc.on.doc", action: copy)
                        .disabled(!isReady)
                }
            }
        }
        .resizableSheet()
        .onChange(of: response, initial: true) { _, next in
            if target == nil { target = next?.recommendedTarget ?? next?.candidates.first?.agent }
        }
        // The plan started: the confirmation shows on the screen below.
        .onChange(of: model.confirmation) { _, text in
            if text != nil { model.closeHandoffSheet() }
        }
    }

    private func stillWorking(_ session: SessionSnapshot) -> some View {
        let caps = model.hostCapabilities
        return Section {
            SymbolRow(symbol: session.brakePending ? "pause" : "exclamationmark.triangle") {
                Text(session.brakePending ? L10n.detailPauses : L10n.handoffStillWorking(session.plainAgentName))
            }
            if session.status == .running, caps.steeringEnabled, caps.canSteer, !session.brakePending {
                Button(L10n.menuPause) {
                    HerdallHaptics.tick()
                    model.requestSafeBrake(sessionKey: sessionKey)
                }
                .disabled(model.steeringBusy)
            }
        }
    }

    private func choices(_ response: HandoffResponse) -> some View {
        let all = model.missionState.handoffChoices(response: response, nowMs: currentTimeMs())
        return Section {
            ForEach(all, id: \.agent.name) { choice in
                HandoffChoiceRow(choice: choice, isPicked: target == choice.agent, hasInsets: false) {
                    target = choice.agent
                    load(choice.agent)
                }
            }
            if all.isEmpty { Text(L10n.handoffNoAgents).foregroundStyle(Color.quietText) }
        } header: {
            ListTitle(L10n.detailContinueWith)
        } footer: {
            if !all.isEmpty { Text(L10n.detailBriefFooter).foregroundStyle(Color.quietText) }
        }
    }

    @ViewBuilder
    private func second(_ target: AgentKind) -> some View {
        if !brief.isEmpty {
            Section {
                NavigationLink(L10n.handoffShowBrief) { BriefPage(markdown: brief) }
                ShareLink(item: brief) { Text(L10n.handoffShareBrief) }
            }
            .disabled(!isReady)
        }
        if model.hostCapabilities.remoteHandoffEnabled, AskPlanButton.canPlan(target) {
            Section {
                Button(L10n.detailAskPlan(target.plainName)) {
                    HerdallHaptics.confirm()
                    model.launchRemotePlanHandoff(sessionKey: sessionKey, targetAgent: target)
                }
                .disabled(model.handoffBusy)
            } footer: {
                Text(L10n.handoffPlanFooter).foregroundStyle(Color.quietText)
            }
        }
    }

    private func load(_ agent: AgentKind?) {
        model.fetchHandoffInline(sessionKey: sessionKey, targetAgent: agent)
    }

    private func copy() {
        guard let target else { return }
        UIPasteboard.general.string = brief
        HerdallHaptics.success()
        model.confirm(L10n.detailBriefCopied(target.plainName))
    }
}

private struct BriefPage: View {
    let markdown: String

    var body: some View {
        ScrollView {
            OutcomeText(markdown: markdown).padding(20)
        }
        .background(Color(.systemGroupedBackground))
        .navigationTitle(L10n.handoffBrief)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                ShareLink(item: markdown).accessibilityLabel(L10n.handoffShareBrief)
            }
        }
    }
}
