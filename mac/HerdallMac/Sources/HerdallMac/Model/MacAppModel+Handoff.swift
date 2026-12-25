import AppKit
import Foundation
import HerdallMacCore

// Handing a session to another agent, or to a new session of the same one. The brief comes
// from the daemon; nothing runs without a click.
extension MacAppModel {
    /// Fetches the brief, so a failed row can say who could take over. Again only after the session moved on.
    func prepareHandoff(for session: SessionSnapshot) {
        let key = session.sessionKey
        guard handoffResponses[key] == nil || handoffFetchedAt[key] != session.lastEventAtMs else { return }
        Task { _ = try? await freshHandoff(for: key) }
    }

    private func freshHandoff(for sessionKey: String, target: AgentKind? = nil) async throws -> HandoffResponse {
        let eventMs = missionState.sessions[sessionKey]?.lastEventAtMs
        let response = try await client.fetchHandoff(sessionKey: sessionKey, targetAgent: target)
        handoffResponses[sessionKey] = response
        handoffFetchedAt[sessionKey] = eventMs
        return response
    }

    func handoffChoices(for sessionKey: String) -> [HandoffChoice] {
        guard let response = handoffResponses[sessionKey] else { return [] }
        return missionState.handoffChoices(response: response, nowMs: Self.nowMs)
    }

    /// Wait or hand off, for a session its limit stopped.
    func limitAdvice(for session: SessionSnapshot, nowMs: Int64) -> LimitAdvice? {
        session.limitAdvice(quotas: missionState.quotas, nowMs: nowMs)
    }

    func openHandoff(for sessionKey: String, target: AgentKind? = nil) {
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
        handoff?.note = nil
        loadHandoff(target: target)
    }

    private func loadHandoff(target: AgentKind?) {
        guard let key = handoff?.sessionKey else { return }
        handoff?.isBusy = true
        handoff?.problem = nil
        Task {
            do {
                let response = try await freshHandoff(for: key, target: target)
                guard handoff?.sessionKey == key, target == nil || handoff?.target == target else { return }
                handoff?.response = response
                handoff?.target = target ?? response.recommendedTarget ?? response.candidates.first?.agent
            } catch {
                guard handoff?.sessionKey == key, target == nil || handoff?.target == target else { return }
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
            projectRoot: missionState.sessions[state.sessionKey].flatMap { $0.projectRoot ?? $0.cwd },
            briefMarkdown: response.briefMarkdown,
            extraBundleIds: response.candidates.first { $0.agent == target }?.bundleIds ?? [],
            allowAppleEvents: allowTerminalTabScripting
        )
    }

    /// Starts the picked agent in its read-only plan mode, so it cannot change a file yet.
    func startReadOnlyHandoff() {
        guard let state = handoff, let target = state.target else { return }
        handoff?.isBusy = true
        handoff?.problem = nil
        Task {
            do {
                let result = try await client.launchPlanModeHandoff(sessionKey: state.sessionKey, targetAgent: target)
                handoff?.note = state.isSameAgent
                    ? "A new \(result.targetAgent.plainName) session started in read-only plan mode."
                    : "\(result.targetAgent.plainName) started in read-only plan mode."
            } catch {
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
