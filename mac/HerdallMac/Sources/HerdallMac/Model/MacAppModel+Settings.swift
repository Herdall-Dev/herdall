import Foundation
import HerdallMacCore

// Everything the settings change. Switches that let a phone act go through `phonesGaining`, because
// the daemon's switches are shared by every phone in a list (see `PhoneAccess.swift`).
extension MacAppModel {
    func refreshSetupAndDevices() async {
        async let status = try? client.fetchSetupStatus()
        async let devices = try? client.fetchDevices()
        async let relay = try? client.fetchRelayStatus()
        async let fresh = try? client.readAccess()
        async let preview = try? client.fetchFilePreviewConfig()
        async let seconds = try? client.fetchLongTurnNotifySeconds()
        async let openReply = try? client.fetchOpenReplyStatus()
        if let status = await status { setupStatus = status }
        if let devices = await devices { pairedDevices = devices.filter { $0.revokedAtMs == nil } }
        if let relay = await relay { relayStatus = relay }
        if let fresh = await fresh { access = fresh }
        if let preview = await preview { filePreviewConfig = preview }
        if let seconds = await seconds { longTurnSeconds = seconds }
        if let openReply = await openReply { openReplyStatus = openReply }
    }

    /// What is left to do before this agent shows up; nil when it is ready.
    func setupHint(for status: AgentSetupStatus) -> String? {
        guard status.hooksInstalled else { return "Not set up yet" }
        let seen = setupStatus?.ingestDiagnostics[status.agent.rawValue]?.acceptedCount ?? 0
        let known = seen > 0 || missionState.sessions.values.contains { $0.agent == status.agent }
        return status.agent == .codex && !known ? "Type /hooks in Codex and trust Herdall" : nil
    }

    /// Runs one settings call: busy while it runs, the error in plain sight when it fails.
    private func change(_ work: () async throws -> Void) async {
        setupBusy = true
        setupMessage = nil
        defer { setupBusy = false }
        do { try await work() } catch { setupMessage = explain(error) }
    }

    // MARK: - Phones

    func phoneName(_ deviceId: String) -> String {
        pairedDevices.first { $0.deviceId == deviceId }?.deviceName ?? "a phone that is no longer paired"
    }

    private func phoneNames(_ ids: [String]) -> String {
        ids.map(phoneName).formatted(.list(type: .and).locale(Locale(identifier: "en_US")))
    }

    /// Sets a phone's level. Reads the current state first and asks when another phone would gain.
    func setLevel(_ level: PhoneLevel, for deviceId: String) async {
        await change {
            let fresh = try await client.readAccess()
            access = fresh
            guard fresh.level(of: deviceId) != level else { return }
            let plan = fresh.plan(for: deviceId, level: level)
            guard plan.wouldAlsoGain.isEmpty else {
                accessQuestion = levelQuestion(plan)
                return
            }
            await run(plan)
        }
    }

    private func levelQuestion(_ plan: PhoneLevelPlan) -> AccessQuestion {
        let others = phoneNames(plan.wouldAlsoGain)
        var message = "\(others.sentenceStart) was set up for this before. Switching it on would give it access again."
        if !plan.wouldLose.isEmpty {
            let rights = plan.wouldLose.reduce(into: Set<PhoneRight>()) { $0.formUnion(access.rights(of: $1)) }
            let lost = [rights.contains(.handoff) ? "handoffs" : nil, rights.contains(.openReply) ? "replies to open sessions" : nil]
            message += " Leaving it out also takes away \(lost.compactMap { $0 }.joined(separator: " and ")) from \(phoneNames(plan.wouldLose))."
        }
        return AccessQuestion(
            subject: .level(deviceId: plan.deviceId, plan.level),
            phoneIds: plan.wouldAlsoGain,
            title: "Only \(phoneName(plan.deviceId))?",
            message: message
        )
    }

    /// The answer to `accessQuestion`. Asks again if the situation changed in the meantime.
    func answerAccessQuestion(_ question: AccessQuestion, others: OtherPhones) async {
        accessQuestion = nil
        await change {
            let fresh = try await client.readAccess()
            access = fresh
            switch question.subject {
            case .level(let deviceId, let level):
                let plan = fresh.plan(for: deviceId, level: level, others: others)
                guard Set(plan.wouldAlsoGain).isSubset(of: question.phoneIds) else {
                    accessQuestion = levelQuestion(plan)
                    return
                }
                await run(plan)
            case .switches(let changes):
                let gaining = fresh.phonesGaining(from: changes)
                guard Set(gaining).isSubset(of: question.phoneIds) else {
                    accessQuestion = switchQuestion(changes, gaining: gaining)
                    return
                }
                try await send(changes)
            }
        }
    }

    private func run(_ plan: PhoneLevelPlan) async {
        let result = await carryOut(plan, with: client)
        if let state = result.state { access = state }
        setupMessage = result.problem
    }

    /// Host-wide switches. Asks first when they would give any phone more than it has now.
    func changeSwitches(_ changes: [AccessChange]) async {
        await change {
            let fresh = try await client.readAccess()
            access = fresh
            let gaining = fresh.phonesGaining(from: changes)
            guard gaining.isEmpty else {
                accessQuestion = switchQuestion(changes, gaining: gaining)
                return
            }
            try await send(changes)
        }
    }

    private func switchQuestion(_ changes: [AccessChange], gaining: [String]) -> AccessQuestion {
        let next = access.applying(changes)
        let isOpenReply = gaining.contains { next.rights(of: $0).subtracting(access.rights(of: $0)).contains(.openReply) }
        return AccessQuestion(
            subject: .switches(changes),
            phoneIds: gaining,
            title: "Give phones more access?",
            message: isOpenReply
                ? "This also lets \(phoneNames(gaining)) reply to open sessions, as if you typed in that window."
                : "This also lets \(phoneNames(gaining)) do more. You can change one phone at a time in Phones."
        )
    }

    private func send(_ changes: [AccessChange]) async throws {
        let setsUpAgents = changes.contains {
            if case .handoff(let patch) = $0 { return patch.openReplyEnabled != nil } else { return false }
        }
        if setsUpAgents { isSettingUpOpenReplies = true }
        defer {
            if setsUpAgents { isSettingUpOpenReplies = false }
            Task { await refreshAccess() }
        }
        for item in changes { try await client.send(item) }
        access = try await client.readAccess()
    }

    private func refreshAccess() async {
        if let fresh = try? await client.readAccess() { access = fresh }
        if let fresh = try? await client.fetchOpenReplyStatus() { openReplyStatus = fresh }
    }

    func addWorkFolder(_ path: String) async {
        await change { access.handoff = try await client.updateHandoffConfig(HandoffPatch(addRepoRoot: path)) }
    }

    func removeWorkFolder(_ path: String) async {
        await change { access.handoff = try await client.updateHandoffConfig(HandoffPatch(removeRepoRoot: path)) }
    }

    func revokeDevice(_ deviceId: String) async {
        await change { try await client.revokeDevice(deviceId: deviceId) }
        await refreshSetupAndDevices()
    }

    // MARK: - Answering on this Mac

    /// Phones that will answer for this agent too, because every phone shares the Mac's list of agents.
    func phonesJoining(_ offer: AnswerOffer) -> String? {
        let ids = access.answeringDeviceIds.filter { id in pairedDevices.contains { $0.deviceId == id } }
        return ids.isEmpty ? nil : "\(phoneNames(ids).sentenceStart) can answer \(offer.agentName) too."
    }

    /// "Turn on answering" for one agent. No switch for phones is touched; `phonesJoining` says who shares the list.
    func turnOnAnswering(for session: SessionSnapshot) {
        let agent = session.agent
        let key = session.sessionKey
        progress[key] = .sending
        Task {
            do {
                try await turnOnAnswering(agent)
                answeredOffers.insert(agent.rawValue)
                show(
                    AnswerOffer(agent: agent, agentName: session.plainAgentName)?.nextStep
                        ?? "On. You can answer the next request here.",
                    for: key
                )
            } catch {
                showProblem(explain(error), for: key)
            }
        }
    }

    func setAnswering(_ agent: AgentKind, on: Bool) async {
        await change {
            if on {
                let current = try await client.fetchGateConfig()
                if current.enabled {
                    // Whether this Mac or a phone may answer stays as it is; only the agent joins.
                    access.gate = try await client.updateGateConfig(GatePatch(addAgent: agent))
                    guard access.gate.enabledAgents.contains(agent) else { throw SettingsError.onlyInAgent(agent) }
                } else {
                    try await turnOnAnswering(agent)
                }
            } else {
                access.gate = try await client.updateGateConfig(GatePatch(removeAgent: agent))
            }
        }
    }

    private func turnOnAnswering(_ agent: AgentKind) async throws {
        let current = try await client.fetchGateConfig()
        access.gate = try await client.updateGateConfig(AnswerSetup.turnOn(agent, gate: current))
        guard AnswerSetup.isOn(agent, gate: access.gate) else {
            throw SettingsError.onlyInAgent(agent)
        }
    }

    func setNotesOnThisMac(_ on: Bool) async {
        await change {
            let current = try await client.fetchSteeringConfig()
            let patch = on ? AnswerSetup.turnOnNotes(steering: current) : SteeringPatch(allowLocalMac: false)
            access.steering = try await client.updateSteeringConfig(patch)
        }
    }

    /// "Turn on replies" next to a session that is still open. No phone gets anything by it.
    func turnOnOpenReplies(for session: SessionSnapshot) {
        guard !isSettingUpOpenReplies else { return }
        let key = session.sessionKey
        isSettingUpOpenReplies = true
        if case .problem = progress[key] { progress[key] = nil }
        Task {
            do {
                let current = try await client.fetchHandoffConfig()
                access.handoff = try await client.updateHandoffConfig(AnswerSetup.turnOnOpenReplies(handoff: current))
                show("Replies to open sessions are on.", for: key)
            } catch {
                showProblem(explain(error), for: key)
            }
            isSettingUpOpenReplies = false
            await refreshAccess()
        }
    }

    // MARK: - Agents, network and the rest

    /// The daemon removes its hook from every agent that is not in the list, so all ticks go along.
    func syncHooks(enabledAgents: [AgentKind]) async {
        await change { _ = try await client.syncHooks(agents: enabledAgents, installBin: true) }
        await refreshSetupAndDevices()
    }

    func updateFilePreviewConfig(_ next: FilePreviewConfig) async {
        await change { filePreviewConfig = try await client.updateFilePreviewConfig(next) }
    }

    func setRelayEnabled(_ enabled: Bool) async {
        await change { relayStatus = try await client.updateRelayConfig(enabled: enabled) }
    }

    func setRelayPrivacyMode(_ enabled: Bool) async {
        await change { relayStatus = try await client.updateRelayConfig(pushPrivacyMode: enabled) }
    }

    func setRelayUrl(_ url: String) async {
        await change {
            relayStatus = try await client.updateRelayConfig(url: url)
            setupMessage = "Relay address saved."
        }
    }

    func rotateRelayRoom() async {
        await change {
            relayStatus = try await client.rotateRelayRoom()
            setupMessage = "Done. Pair your phones again to use them away from this network."
        }
    }

    func setBridgeEnabled(_ enabled: Bool) async {
        await change {
            let result = try await client.updateBridgeConfig(enabled: enabled, advertiseMdns: true)
            if result.restartRequired {
                _ = await daemon.restartDaemon()
                startStreamLoop()
            }
        }
        await refreshSetupAndDevices()
    }

    func setLoginItem(enabled: Bool) {
        do { try daemon.setLoginItem(enabled: enabled) } catch { setupMessage = explain(error) }
    }

    /// The last step of the setup window.
    func applySetup(agents: [AgentKind], phonesNearby: Bool, loginItem: Bool) async -> Bool {
        await change {
            _ = await daemon.ensureDaemonRunning()
            _ = try await client.syncHooks(agents: agents, installBin: true)
            let bridge = try await client.updateBridgeConfig(enabled: phonesNearby, advertiseMdns: true)
            if bridge.restartRequired {
                _ = await daemon.restartDaemon()
                startStreamLoop()
            }
            // Last, so a refusal by the system does not stop the rest.
            if daemon.isBundledApp, loginItem != daemon.isLoginItemEnabled { try daemon.setLoginItem(enabled: loginItem) }
        }
        await refreshSetupAndDevices()
        return setupMessage == nil
    }
}

enum SettingsError: LocalizedError {
    case onlyInAgent(AgentKind)

    var errorDescription: String? {
        switch self {
        case .onlyInAgent(let agent): return "\(agent.plainName) only takes answers in its own window."
        }
    }
}

extension String {
    /// First letter as a capital, the rest untouched.
    var sentenceStart: String { prefix(1).uppercased() + dropFirst() }
}
