import AppKit
import Foundation
import HerdallMacCore

// Handing a session to another agent, or to a new session of the same one. The brief comes
// from the daemon; nothing runs without a click.
extension MacAppModel {
    /// Fetches the brief, so a failed row can say who could take over. Again only after the session moved on.
    func prepareHandoff(for session: SessionSnapshot) {
        let key = session.sessionKey
        guard session.cloud == nil, handoffResponses[key] == nil || handoffFetchedAt[key] != session.lastEventAtMs else { return }
        Task { _ = try? await freshHandoff(for: key) }
    }

    private func freshHandoff(for sessionKey: String, target: AgentKind? = nil) async throws -> HandoffResponse {
        let eventMs = session(sessionKey)?.lastEventAtMs
        let response = try await client.fetchHandoff(sessionKey: sessionKey, targetAgent: target)
        handoffResponses[sessionKey] = response
        handoffFetchedAt[sessionKey] = eventMs
        return response
    }

    func handoffChoices(for sessionKey: String) -> [HandoffChoice] {
        guard session(sessionKey)?.cloud == nil, let response = handoffResponses[sessionKey] else { return [] }
        return missionState.handoffChoices(response: response, nowMs: Self.nowMs)
    }

    /// Wait or hand off, for a session its limit stopped.
    func limitAdvice(for session: SessionSnapshot, nowMs: Int64) -> LimitAdvice? {
        session.cloud == nil ? session.limitAdvice(quotas: missionState.quotas, nowMs: nowMs) : nil
    }

    func openHandoff(for sessionKey: String, target: AgentKind? = nil) {
        guard session(sessionKey)?.cloud == nil else { return }
        agentsToStart = daemon.agentsToStartInTerminal()
        handoff = HandoffState(
            sessionKey: sessionKey,
            target: target ?? handoffResponses[sessionKey]?.recommendedTarget,
            response: handoffResponses[sessionKey]
        )
        if isPanelVisible { panelPage = .handoff } else { openSheet(.handoff(sessionKey)) }
        loadHandoff(target: target)
    }

    func selectHandoffTarget(_ target: AgentKind) {
        guard handoff?.target != target || handoff?.problem != nil else { return }
        handoff?.target = target
        loadHandoff(target: target)
    }

    private func loadHandoff(target: AgentKind?) {
        guard let key = handoff?.sessionKey, let request = handoff?.begin() else { return }
        Task {
            do {
                let response = try await freshHandoff(for: key, target: target)
                guard handoff?.request == request else { return }
                handoff?.response = response
                handoff?.target = target ?? response.recommendedTarget ?? response.candidates.first?.agent
            } catch {
                guard handoff?.request == request else { return }
                // What is left is an older brief, so there is nothing to copy.
                handoff?.response = nil
                handoff?.problem = explain(error)
            }
            handoff?.isBusy = false
        }
    }

    /// Always a new brief: the session may have gone on since the last one.
    func copyBrief(for sessionKey: String) {
        Task {
            do {
                copyToPasteboard(try await freshHandoff(for: sessionKey).briefMarkdown)
                show("Copied.", for: sessionKey)
            } catch {
                showProblem(explain(error), for: sessionKey)
            }
        }
    }

    /// Copies the brief and, if asked, opens the agent in the project folder. The user pastes it.
    func copyHandoffBrief(openTarget: Bool) {
        guard let state = handoff, let response = state.response else { return }
        copyToPasteboard(response.briefMarkdown)
        guard let target = state.target else {
            handoff?.note = "Copied."
            return
        }
        handoff?.note = state.isSameAgent
            ? "Copied. Press Command-V in a new \(target.plainName) session."
            : "Copied. Press Command-V in \(target.plainName)."
        guard openTarget else { return }
        daemon.openInTargetAgent(
            agent: target,
            projectRoot: session(state.sessionKey).flatMap { $0.projectRoot ?? $0.cwd },
            briefMarkdown: response.briefMarkdown,
            extraBundleIds: response.candidates.first { $0.agent == target }?.bundleIds ?? [],
            allowAppleEvents: allowTerminalTabScripting
        )
    }

    /// Opens a terminal in the project folder where the picked agent reads the brief in plan mode.
    func startHandoffInTerminal() {
        guard let state = handoff, let target = state.target, let request = handoff?.begin() else { return }
        let key = state.sessionKey
        Task {
            do {
                // Always a new brief: the session may have gone on since the page opened.
                let response = try await freshHandoff(for: key, target: target)
                // Closing the page or picking another agent calls the start off.
                guard handoff?.request == request else { return }
                handoff?.response = response
                if response.sourceStillRunning, state.response?.sourceStillRunning == false {
                    handoff?.problem = "Nothing was started, because this session just went back to work."
                } else {
                    let session = self.session(key)
                    guard let folder = session?.projectRoot ?? session?.cwd else { throw DaemonManager.TerminalStartError.folderMissing }
                    try await daemon.startInTerminal(agent: target, folder: folder, briefMarkdown: response.briefMarkdown)
                    guard handoff?.request == request else { return }
                    handoff?.note = "Opened in the terminal. \(target.plainName) starts there and waits for your OK."
                }
            } catch {
                guard handoff?.request == request else { return }
                handoff?.problem = explain(error)
            }
            handoff?.isBusy = false
        }
    }

    /// Starts the picked agent without a window in its read-only plan mode, so it cannot change a file.
    func startReadOnlyHandoff() {
        guard let state = handoff, let target = state.target, let request = handoff?.begin() else { return }
        Task {
            do {
                let result = try await client.launchPlanModeHandoff(sessionKey: state.sessionKey, targetAgent: target)
                guard handoff?.request == request else { return }
                handoff?.note = state.isSameAgent
                    ? "A new \(result.targetAgent.plainName) session started in read-only plan mode."
                    : "\(result.targetAgent.plainName) started in read-only plan mode."
            } catch {
                guard handoff?.request == request else { return }
                handoff?.problem = explain(error)
            }
            handoff?.isBusy = false
        }
    }

    func closeHandoff() {
        handoff = nil
        if panelPage == .handoff { panelPage = .inbox }
        if case .handoff = windowSheet { windowSheet = nil }
    }

    func copyToPasteboard(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }
}
