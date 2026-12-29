import AppKit
import Foundation
import HerdallMacCore

// Everything the user does to a session.
extension MacAppModel {
    // MARK: - What is possible

    func capabilities(for session: SessionSnapshot) -> HostCapabilities {
        guard session.cloud == nil else { return HostCapabilities(isLocal: true) }
        return .local(gate: access.gate, steering: access.steering, handoff: access.handoff, agent: session.agent)
    }

    /// "You can answer Claude from here", once per agent until the user has decided.
    func answerOffer(for session: SessionSnapshot, state: AnswerState) -> AnswerOffer? {
        guard state.canBeSwitchedOn, !answeredOffers.contains(session.agent.rawValue) else { return nil }
        return AnswerOffer(agent: session.agent, agentName: session.plainAgentName)
    }

    /// Whether the panel or window should bring up a handoff for a working session by itself.
    func handoffHint(for session: SessionSnapshot) -> String? {
        guard handoffNudgeEnabled,
              let signal = session.proactiveHandoffSignal(
                  quotas: missionState.quotas, nowMs: Self.nowMs, thresholdPct: handoffThresholdPct
              )
        else { return nil }
        let agent = session.plainAgentName
        switch signal {
        case .quotaExhausted: return "\(agent) hit its usage limit."
        case .lowRunway: return "\(agent)'s limit is running low."
        case .fixLoop: return "\(agent) keeps trying the same fix."
        case .toolStall: return "\(agent) has been stuck on one step for a while."
        case .contextRot: return "\(agent)'s context is almost full."
        }
    }

    // MARK: - Answering

    func decide(
        _ gate: PendingGateInfo,
        in session: SessionSnapshot,
        decision: GateDecision,
        reason: String? = nil,
        answers: [String: String]? = nil,
        allowForAWhile: Bool = false
    ) {
        let key = session.sessionKey
        guard progress[key] != .sending else { return }
        // Handing a request back decides nothing, so it needs no pause.
        guard decision == .deferToTerminal || draft(for: session).isSettled(on: gate.gateId) else { return }
        progress[key] = .sending
        Task {
            do {
                _ = try await client.decideGate(
                    gateId: gate.gateId,
                    payloadDigest: gate.payloadDigest,
                    decision: decision,
                    reason: reason,
                    answers: answers,
                    rememberForSession: allowForAWhile
                )
                // Before the next question can open with it.
                answers?.values.forEach { clearDraft(of: key, .answer, sent: $0) }
                if decision == .deferToTerminal {
                    show("\(session.plainAgentName) asks \(session.asksInWindow ? "in its own window" : "in the terminal").", for: key)
                } else {
                    show(session.continuedNotice(denied: decision == .deny), for: key, thenNext: true)
                }
            } catch {
                showProblem(explain(error), for: key, about: gate.gateId)
            }
        }
    }

    /// Shows a line for a moment. After an answer the panel then goes on to the next waiting row.
    func show(_ note: String, for key: String, thenNext: Bool = false) {
        progress[key] = .note(note)
        postAccessibilityAnnouncement(note)
        Task {
            try? await Task.sleep(for: .seconds(2.5))
            guard progress[key] == .note(note) else { return }
            progress[key] = nil
            guard thenNext, openRowKey == key, missionState.sessions[key]?.status == .running else { return }
            openRowKey = missionState.inboxSections(seenOutcomes: seenOutcomes, nowMs: Self.nowMs)
                .first { $0.section == .needsYou }?.rows.first { !$0.isMuted }?.sessionKey
        }
    }

    /// Moves the deadline by one step, as long as the daemon still allows it.
    func extendGate(_ gate: PendingGateInfo, in session: SessionSnapshot) {
        guard gate.isExtendable else { return }
        Task {
            do {
                let resp = try await client.extendGate(gateId: gate.gateId, payloadDigest: gate.payloadDigest)
                if resp.expiresAtMs > 0,
                   store.applyGateExpiry(
                       gateId: gate.gateId, expiresAtMs: resp.expiresAtMs, maxExpiresAtMs: resp.maxExpiresAtMs
                   )
                {
                    missionState = store.missionState
                    detailState = store.detailState
                }
            } catch {
                showProblem(explain(error), for: session.sessionKey, about: gate.gateId)
            }
        }
    }

    func revokeAllowRule(_ rule: ActiveAllowRuleInfo, in session: SessionSnapshot) {
        perform(for: session.sessionKey) {
            try await $0.revokeAllowRule(sessionKey: session.sessionKey, pattern: rule.pattern)
        }
    }

    // MARK: - Messages

    /// Sends the text box of a session, whatever it does right now.
    func send(_ text: String, box: MessageBox, in session: SessionSnapshot) {
        let clean = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let key = session.sessionKey
        guard !clean.isEmpty, progress[key] != .sending else { return }
        switch box.kind {
        case .runningNote:
            guard let mode = box.noteMode else { return }
            deliver(clean, box.kind, to: key, done: box.noteConfirmation ?? "Sent.") {
                _ = try await $0.enqueueSteering(sessionKey: key, mode: mode, text: clean)
            }
        case .reply:
            deliver(clean, box.kind, to: key, done: session.continuedNotice(denied: false)) {
                _ = try await $0.replyIdleSession(sessionKey: key, text: clean)
            }
        case .answer:
            guard let gate = session.waiting?.gate, let question = gate.questions.first else { return }
            decide(gate, in: session, decision: .allow, answers: [question.question: clean])
        case .unavailable:
            break
        }
    }

    /// The text stays in its field until it has arrived.
    private func deliver(
        _ text: String, _ kind: MessageBoxKind, to key: String, done: String,
        _ work: @escaping (LocalHerdallClient) async throws -> Void
    ) {
        progress[key] = .sending
        Task {
            do {
                try await work(client)
                clearDraft(of: key, kind, sent: text)
                show(done, for: key, thenNext: kind == .reply)
            } catch {
                showProblem(explain(error), for: key)
            }
        }
    }

    /// Queues a note from its own sheet. Returns what went wrong, so the sheet can stay open with the text.
    func sendNote(_ text: String, to sessionKey: String, atTurnEnd: Bool = false) async -> String? {
        guard let session = session(sessionKey) else { return "This session is gone." }
        guard capabilities(for: session).canSteer else { return "Notes are off. You can switch them on in Settings." }
        let box = session.messageBox(capabilities: capabilities(for: session), hostName: nil, nowMs: Self.nowMs, quotas: missionState.quotas)
        guard let soonest = box.noteMode else {
            return box.kind == .reply
                ? "\(session.plainAgentName) has finished. Copy your text and send it as a reply."
                : box.reason ?? "\(session.plainAgentName) cannot take a note right now."
        }
        let mode = atTurnEnd && session.canChooseNoteTime ? .turnEnd : soonest
        do {
            _ = try await client.enqueueSteering(sessionKey: sessionKey, mode: mode, text: text)
        } catch {
            return explain(error)
        }
        if progress[sessionKey] != .sending { show(session.noteConfirmation(mode: mode), for: sessionKey) }
        return nil
    }

    func clearNotes(_ sessionKey: String) {
        perform(for: sessionKey) { _ = try await $0.cancelSteering(sessionKey: sessionKey) }
    }

    /// Asks the agent to stop cleanly at its next step.
    func pause(_ session: SessionSnapshot) {
        perform(for: session.sessionKey) { _ = try await $0.requestSafeBrake(sessionKey: session.sessionKey) }
    }

    // MARK: - Flags

    func pinSession(_ key: String, pinned: Bool) { act(pinned ? "pin_session" : "unpin_session", key) }
    func muteSession(_ key: String, muted: Bool) { act(muted ? "mute_session" : "unmute_session", key) }
    func notifyWhenDone(_ key: String, on: Bool) { act(on ? "watch_turn" : "unwatch_turn", key) }
    func dismissSession(_ key: String) { act("dismiss_ended", key) }

    func dismissAllFailed() {
        for session in missionState.sessions.values where session.status == .error && !session.keptOpen {
            dismissSession(session.sessionKey)
        }
    }

    private func act(_ function: String, _ sessionKey: String) {
        perform(for: sessionKey) { try await $0.sendAction(function: function, sessionKey: sessionKey) }
    }

    private func perform(for key: String, _ work: @escaping (LocalHerdallClient) async throws -> Void) {
        if case .problem = progress[key] { progress[key] = nil }
        Task {
            do { try await work(client) } catch { showProblem(explain(error), for: key) }
        }
    }

    // MARK: - History

    /// A session of the list, else one of the history.
    func session(_ key: String) -> SessionSnapshot? { missionState.sessions[key] ?? history.session(key) }

    /// False for a session that is only in the history: nothing about its place in the list applies.
    func isListed(_ key: String) -> Bool { missionState.sessions[key] != nil }

    /// Loads the newest page again; what is on screen stays until it is here.
    func loadHistory(older: Bool = false) {
        guard !history.isBusy, !older || history.hasMore else { return }
        history.isBusy = true
        history.error = nil
        let beforeMs = older ? history.sessions.last?.lastEventAtMs : nil
        Task {
            do {
                let page = try await client.fetchHistory(beforeMs: beforeMs)
                history = history.withPage(page, older: older)
            } catch {
                _ = explain(error)
                history.isBusy = false
                history.failedOlder = older
                history.error = "Couldn\u{2019}t load the history. Try again."
            }
        }
    }

    // MARK: - Terminal

    /// To the page of a cloud session, or at least to what Herdall knows about it.
    func goToTerminal(_ session: SessionSnapshot) {
        if let cloud = session.cloud {
            if let url = cloud.openableURL { NSWorkspace.shared.open(url) } else { showInWindow(session.sessionKey) }
            return
        }
        let extra = setupStatus?.agents.first { $0.agent == session.agent }?.bundleIds ?? []
        Task {
            let hints = try? await client.fetchTeleportHints(sessionKey: session.sessionKey)
            daemon.teleportToSession(
                agent: session.agent,
                surface: session.surface,
                hints: hints,
                extraBundleIds: extra,
                allowAppleEvents: allowTerminalTabScripting
            )
        }
    }

    // MARK: - Files

    /// Paths from an agent may be relative to the session's folder.
    func fileURL(_ path: String, in session: SessionSnapshot) -> URL {
        let expanded = (path as NSString).expandingTildeInPath
        if expanded.hasPrefix("/") { return URL(fileURLWithPath: expanded) }
        let base = session.cwd ?? session.projectRoot ?? session.repoRoot ?? "/"
        let direct = URL(fileURLWithPath: base).appendingPathComponent(expanded)
        guard !FileManager.default.fileExists(atPath: direct.path), let root = session.projectRoot ?? session.repoRoot else {
            return direct
        }
        return URL(fileURLWithPath: root).appendingPathComponent(expanded)
    }

    /// The files of a cloud session are on its machine; the same path here would be another file.
    func openFile(_ path: String, in session: SessionSnapshot) {
        guard session.cloud == nil else { return }
        let url = fileURL(path, in: session)
        guard FileManager.default.fileExists(atPath: url.path) else {
            showProblem("\(url.lastPathComponent) is no longer there.", for: session.sessionKey)
            return
        }
        NSWorkspace.shared.open(url)
    }

    func revealFile(_ path: String, in session: SessionSnapshot) {
        guard session.cloud == nil else { return }
        NSWorkspace.shared.activateFileViewerSelecting([fileURL(path, in: session)])
    }

    // MARK: - Activity log

    func watchActivity(of sessionKey: String) {
        watchedDetailKey = sessionKey
        store.setWatchedDetailSession(sessionKey)
        detailState = store.detailState
        startStreamLoop()
        Task {
            if let raw = try? await client.fetchSurfaceRaw(surfaceId: "\(sessionDetailSurfacePrefix)\(sessionKey)"),
               store.applyRawJson(raw)
            {
                detailState = store.detailState
            }
        }
    }

    func stopWatchingActivity() {
        guard watchedDetailKey != nil else { return }
        watchedDetailKey = nil
        store.setWatchedDetailSession(nil)
        detailState = nil
        startStreamLoop()
    }
}
