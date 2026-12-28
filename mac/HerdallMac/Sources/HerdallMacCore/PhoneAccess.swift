import Foundation

// What each paired phone may do, and how to change it without giving another phone more than it has.
//
// The daemon keeps three device lists (gate, notes, reply/handoff) and host-wide switches. A phone
// can act only when it is in a list AND that list's switches are on, so turning a switch on for one
// phone also wakes every other phone that is still in the list. Everything here is pure; the calls
// go out through `AccessAdmin`, which tests replace.

// MARK: - Changes, as the daemon merges them

/// `POST /v1/admin/gate`. Fields left nil stay as they are.
public struct GatePatch: Equatable, Sendable {
    public var enabled: Bool?
    public var allowLocalMac: Bool?
    public var allowRemoteLan: Bool?
    public var allowRemoteRelay: Bool?
    public var timeoutSec: Int?
    public var addDeviceId: String?
    public var removeDeviceId: String?
    /// Replaces the whole list.
    public var enabledAgents: [AgentKind]?
    public var addAgent: AgentKind?
    public var removeAgent: AgentKind?

    public init(
        enabled: Bool? = nil,
        allowLocalMac: Bool? = nil,
        allowRemoteLan: Bool? = nil,
        allowRemoteRelay: Bool? = nil,
        timeoutSec: Int? = nil,
        addDeviceId: String? = nil,
        removeDeviceId: String? = nil,
        enabledAgents: [AgentKind]? = nil,
        addAgent: AgentKind? = nil,
        removeAgent: AgentKind? = nil
    ) {
        self.enabled = enabled
        self.allowLocalMac = allowLocalMac
        self.allowRemoteLan = allowRemoteLan
        self.allowRemoteRelay = allowRemoteRelay
        self.timeoutSec = timeoutSec
        self.addDeviceId = addDeviceId
        self.removeDeviceId = removeDeviceId
        self.enabledAgents = enabledAgents
        self.addAgent = addAgent
        self.removeAgent = removeAgent
    }

    /// The config the daemon stores after this patch (`GateBroker::update_config`).
    public func applied(to config: GateConfig) -> GateConfig {
        // The daemon turns the Mac on by itself when `enabled` arrives while every scope is off.
        let wakesMac = enabled == true && !config.allowLocalMac && !config.allowRemoteLan && !config.allowRemoteRelay
        var agents = enabledAgents ?? config.enabledAgents
        if let addAgent, !agents.contains(addAgent) { agents.append(addAgent) }
        agents.removeAll { $0 == removeAgent || GateConfig.isPassiveOnlyAgent($0) }
        return GateConfig(
            enabled: enabled ?? config.enabled,
            allowLocalMac: allowLocalMac ?? (wakesMac || config.allowLocalMac),
            allowRemoteLan: allowRemoteLan ?? config.allowRemoteLan,
            allowRemoteRelay: allowRemoteRelay ?? config.allowRemoteRelay,
            timeoutSec: timeoutSec ?? config.timeoutSec,
            approvedDeviceIds: config.approvedDeviceIds.changed(adding: addDeviceId, removing: removeDeviceId),
            enabledAgents: agents
        )
    }
}

/// `POST /v1/admin/steering`.
public struct SteeringPatch: Equatable, Sendable {
    public var enabled: Bool?
    public var allowLocalMac: Bool?
    public var allowRemoteLan: Bool?
    public var allowRemoteRelay: Bool?
    public var addDeviceId: String?
    public var removeDeviceId: String?

    public init(
        enabled: Bool? = nil,
        allowLocalMac: Bool? = nil,
        allowRemoteLan: Bool? = nil,
        allowRemoteRelay: Bool? = nil,
        addDeviceId: String? = nil,
        removeDeviceId: String? = nil
    ) {
        self.enabled = enabled
        self.allowLocalMac = allowLocalMac
        self.allowRemoteLan = allowRemoteLan
        self.allowRemoteRelay = allowRemoteRelay
        self.addDeviceId = addDeviceId
        self.removeDeviceId = removeDeviceId
    }

    public func applied(to config: SteeringConfig) -> SteeringConfig {
        let wakesMac = enabled == true && !config.allowLocalMac && !config.allowRemoteLan && !config.allowRemoteRelay
        return SteeringConfig(
            enabled: enabled ?? config.enabled,
            allowLocalMac: allowLocalMac ?? (wakesMac || config.allowLocalMac),
            allowRemoteLan: allowRemoteLan ?? config.allowRemoteLan,
            allowRemoteRelay: allowRemoteRelay ?? config.allowRemoteRelay,
            approvedDeviceIds: config.approvedDeviceIds.changed(adding: addDeviceId, removing: removeDeviceId),
            allowSigintFallback: config.allowSigintFallback
        )
    }
}

/// `POST /v1/admin/handoff-config`.
public struct HandoffPatch: Equatable, Sendable {
    public var allowRemotePlanHandoff: Bool?
    public var allowRemoteIdleReply: Bool?
    public var openReplyEnabled: Bool?
    public var allowRemoteOpenReply: Bool?
    public var addRepoRoot: String?
    public var removeRepoRoot: String?
    public var addDeviceId: String?
    public var removeDeviceId: String?

    public init(
        allowRemotePlanHandoff: Bool? = nil,
        allowRemoteIdleReply: Bool? = nil,
        openReplyEnabled: Bool? = nil,
        allowRemoteOpenReply: Bool? = nil,
        addRepoRoot: String? = nil,
        removeRepoRoot: String? = nil,
        addDeviceId: String? = nil,
        removeDeviceId: String? = nil
    ) {
        self.allowRemotePlanHandoff = allowRemotePlanHandoff
        self.allowRemoteIdleReply = allowRemoteIdleReply
        self.openReplyEnabled = openReplyEnabled
        self.allowRemoteOpenReply = allowRemoteOpenReply
        self.addRepoRoot = addRepoRoot
        self.removeRepoRoot = removeRepoRoot
        self.addDeviceId = addDeviceId
        self.removeDeviceId = removeDeviceId
    }

    public func applied(to config: HandoffConfig) -> HandoffConfig {
        HandoffConfig(
            allowRemotePlanHandoff: allowRemotePlanHandoff ?? config.allowRemotePlanHandoff,
            allowRemoteIdleReply: allowRemoteIdleReply ?? config.allowRemoteIdleReply,
            openReplyEnabled: openReplyEnabled ?? config.openReplyEnabled,
            allowRemoteOpenReply: allowRemoteOpenReply ?? config.allowRemoteOpenReply,
            allowedRepoRoots: config.allowedRepoRoots.changed(adding: addRepoRoot, removing: removeRepoRoot),
            approvedDeviceIds: config.approvedDeviceIds.changed(adding: addDeviceId, removing: removeDeviceId),
            // The switch is for all phones that may send messages, so it ends the list of its own.
            openReplyDeviceIds: allowRemoteOpenReply == nil
                ? config.openReplyDeviceIds?.changed(adding: addDeviceId, removing: removeDeviceId)
                : nil
        )
    }
}

public enum AccessChange: Equatable, Sendable {
    case gate(GatePatch)
    case steering(SteeringPatch)
    case handoff(HandoffPatch)
}

private extension [String] {
    func changed(adding: String?, removing: String?) -> [String] {
        var next = self
        if let adding, !next.contains(adding) { next.append(adding) }
        next.removeAll { $0 == removing }
        return next
    }
}

// MARK: - Rights

/// One thing a phone can really do right now.
public enum PhoneRight: String, CaseIterable, Hashable, Sendable {
    case answerNearby
    case answerAway
    case notesNearby
    case notesAway
    case reply
    /// Into a session that is still open. Has its own switch and is not part of any level.
    case openReply
    case handoff

    static let answering: Set<PhoneRight> = [.answerNearby, .answerAway]
    static let notes: Set<PhoneRight> = [.notesNearby, .notesAway]
}

/// The one choice per phone.
public enum PhoneLevel: String, CaseIterable, Hashable, Sendable {
    case watch
    case watchAndAnswer
    case watchAnswerAndMessage
    /// Any other mix. Shown as it is and never rewritten until the user picks a level.
    case custom

    /// The levels a user can pick.
    public static let choices: [PhoneLevel] = [.watch, .watchAndAnswer, .watchAnswerAndMessage]

    public var title: String {
        switch self {
        case .watch: return "Watch"
        case .watchAndAnswer: return "Watch and answer"
        case .watchAnswerAndMessage: return "Watch, answer and send messages"
        case .custom: return "Custom"
        }
    }

    public var explanation: String {
        switch self {
        case .watch: return "See what every agent is doing. Nothing else."
        case .watchAndAnswer: return "Allow, deny and answer questions. Risky commands take a second step."
        case .watchAnswerAndMessage: return "Also send notes, pause an agent and continue finished work."
        case .custom: return "Set up differently on this Mac. Pick a level to replace it."
        }
    }
}

/// The three configs that decide what phones may do, read together.
public struct AccessState: Equatable, Sendable {
    public var gate: GateConfig
    public var steering: SteeringConfig
    public var handoff: HandoffConfig

    public init(
        gate: GateConfig = GateConfig(),
        steering: SteeringConfig = SteeringConfig(),
        handoff: HandoffConfig = HandoffConfig()
    ) {
        self.gate = gate
        self.steering = steering
        self.handoff = handoff
    }

    public func applying(_ changes: [AccessChange]) -> AccessState {
        changes.reduce(into: self) { state, change in
            switch change {
            case .gate(let patch): state.gate = patch.applied(to: state.gate)
            case .steering(let patch): state.steering = patch.applied(to: state.steering)
            case .handoff(let patch): state.handoff = patch.applied(to: state.handoff)
            }
        }
    }

    /// What the phone can do right now: in the list AND the list switched on AND reachable.
    /// Reply and handoff count without a folder, because adding one is all that is missing.
    public func rights(of deviceId: String) -> Set<PhoneRight> {
        var rights: Set<PhoneRight> = []
        if gate.enabled, gate.approvedDeviceIds.contains(deviceId) {
            if gate.allowRemoteLan { rights.insert(.answerNearby) }
            if gate.allowRemoteRelay { rights.insert(.answerAway) }
        }
        if steering.enabled, steering.approvedDeviceIds.contains(deviceId) {
            if steering.allowRemoteLan { rights.insert(.notesNearby) }
            if steering.allowRemoteRelay { rights.insert(.notesAway) }
        }
        if handoff.approvedDeviceIds.contains(deviceId) {
            if handoff.allowRemoteIdleReply { rights.insert(.reply) }
            if handoff.allowRemotePlanHandoff { rights.insert(.handoff) }
        }
        if handoff.mayReplyToOpenSessions(deviceId) { rights.insert(.openReply) }
        return rights
    }

    /// The effective level, not list membership.
    public func level(of deviceId: String) -> PhoneLevel {
        let rights = self.rights(of: deviceId)
        let answers = !rights.isDisjoint(with: PhoneRight.answering)
        let notes = !rights.isDisjoint(with: PhoneRight.notes)
        let reply = rights.contains(.reply)
        if rights.isEmpty { return .watch }
        if answers && notes && reply { return lacksOnlyOpenReply(deviceId) ? .custom : .watchAnswerAndMessage }
        if rights.isSubset(of: PhoneRight.answering) { return .watchAndAnswer }
        return .custom
    }

    /// `herdall replies` can take this one right from a phone that may send messages. The level gives
    /// it, so the phone has some other mix and the user can pick the level again.
    private func lacksOnlyOpenReply(_ deviceId: String) -> Bool {
        handoff.openReplyEnabled && handoff.allowRemoteOpenReply && !handoff.mayReplyToOpenSessions(deviceId)
    }

    /// Plain list of what a phone can do, for "Custom".
    public func rightsLine(of deviceId: String) -> String {
        let rights = self.rights(of: deviceId)
        var parts: [String] = []
        if !rights.isDisjoint(with: PhoneRight.answering) { parts.append("answer") }
        if !rights.isDisjoint(with: PhoneRight.notes) { parts.append("send notes and pause") }
        if rights.contains(.reply) { parts.append("continue finished work") }
        if rights.contains(.openReply) { parts.append("reply to open sessions") }
        if rights.contains(.handoff) { parts.append("start handoffs") }
        guard let last = parts.popLast() else { return "It can only watch." }
        return "It can \(parts.isEmpty ? last : parts.joined(separator: ", ") + " and " + last)."
    }

    /// What picking a level gives. The highest one joins the list that replies to open sessions use
    /// too, so it says so while their switch for phones is on.
    public func explanation(of level: PhoneLevel) -> String {
        guard level == .watchAnswerAndMessage, handoff.openReplyEnabled, handoff.allowRemoteOpenReply else {
            return level.explanation
        }
        return "Also send notes, pause an agent, continue finished work and reply to open sessions."
    }

    /// "Only on this network." when a phone's rights stop at Wi-Fi, or the other way round.
    public func reachLine(of deviceId: String) -> String? {
        let rights = self.rights(of: deviceId)
        let nearby = !rights.isDisjoint(with: [.answerNearby, .notesNearby])
        let away = !rights.isDisjoint(with: [.answerAway, .notesAway])
        if nearby && !away { return "Answers and notes work on this network only. You can change that in Advanced." }
        if away && !nearby { return "Answers and notes work through the relay only. You can change that in Advanced." }
        return nil
    }

    /// Phones that could do something after `changes` which they cannot do now.
    public func phonesGaining(from changes: [AccessChange], except deviceId: String? = nil) -> [String] {
        let next = applying(changes)
        return listedDeviceIds.filter { id in
            id != deviceId && !next.rights(of: id).isSubset(of: rights(of: id))
        }
    }

    /// Phones that can answer now. They can also answer for every agent that joins `enabledAgents`.
    public var answeringDeviceIds: [String] {
        listedDeviceIds.filter { !rights(of: $0).isDisjoint(with: PhoneRight.answering) }
    }

    private var listedDeviceIds: [String] {
        Set(
            gate.approvedDeviceIds + steering.approvedDeviceIds + handoff.approvedDeviceIds
                + (handoff.openReplyDeviceIds ?? [])
        ).sorted()
    }
}

// MARK: - Plan

/// The calls that bring one phone to a level.
public struct PhoneLevelPlan: Equatable, Sendable {
    public let deviceId: String
    public let level: PhoneLevel
    /// Take access away. Every one of them is tried, also after a failure.
    public let removals: [AccessChange]
    /// Give access. The first failure ends the plan.
    public let additions: [AccessChange]
    /// Other phones that would gain something if they stayed in the lists. Ask before going on.
    public let wouldAlsoGain: [String]
    /// Other phones that lose something they can do now, because they share a list with this one.
    public let wouldLose: [String]
}

public enum OtherPhones: Sendable {
    /// Take phones that would gain access out of the list first.
    case keepOut
    /// The user saw them and said yes.
    case letThemGain
}

extension AccessState {
    public func plan(for deviceId: String, level: PhoneLevel, others: OtherPhones = .keepOut) -> PhoneLevelPlan {
        var removals: [AccessChange] = []
        var additions: [AccessChange] = []
        guard level != .custom else {
            return PhoneLevelPlan(
                deviceId: deviceId, level: level, removals: [], additions: [], wouldAlsoGain: [], wouldLose: []
            )
        }
        let wantsAnswers = level != .watch
        let wantsMessages = level == .watchAnswerAndMessage

        if !wantsMessages {
            if handoff.lists(deviceId) {
                removals.append(.handoff(HandoffPatch(removeDeviceId: deviceId)))
            }
            if steering.approvedDeviceIds.contains(deviceId) {
                removals.append(.steering(SteeringPatch(removeDeviceId: deviceId)))
            }
        }
        if !wantsAnswers, gate.approvedDeviceIds.contains(deviceId) {
            removals.append(.gate(GatePatch(removeDeviceId: deviceId)))
        }

        let rights = self.rights(of: deviceId)
        if wantsAnswers, rights.isDisjoint(with: PhoneRight.answering) {
            var patch = GatePatch(addDeviceId: deviceId)
            // A list that already works stays as it is: only this phone joins.
            if !gate.enabled || !(gate.allowRemoteLan || gate.allowRemoteRelay) {
                patch.enabled = true
                patch.allowRemoteLan = true
                patch.allowRemoteRelay = true
                // Left out, the daemon could switch the Mac on too. A flag kept from a gate that is
                // off has no effect today, so it must not start to have one.
                patch.allowLocalMac = gate.enabled && gate.allowLocalMac
            }
            additions.append(.gate(patch))
        }
        if wantsMessages, rights.isDisjoint(with: PhoneRight.notes) {
            var patch = SteeringPatch(addDeviceId: deviceId)
            if !steering.enabled || !(steering.allowRemoteLan || steering.allowRemoteRelay) {
                patch.enabled = true
                patch.allowRemoteLan = true
                patch.allowRemoteRelay = true
                patch.allowLocalMac = steering.enabled && steering.allowLocalMac
            }
            additions.append(.steering(patch))
        }
        if wantsMessages, !rights.contains(.reply) || lacksOnlyOpenReply(deviceId) {
            additions.append(.handoff(HandoffPatch(
                allowRemoteIdleReply: handoff.allowRemoteIdleReply ? nil : true,
                addDeviceId: deviceId
            )))
        }

        let gaining = phonesGaining(from: additions, except: deviceId)
        if others == .keepOut {
            removals.append(contentsOf: removalsKeepingOut(gaining, additions: additions))
        }
        let after = applying(removals)
        return PhoneLevelPlan(
            deviceId: deviceId,
            level: level,
            removals: removals,
            additions: additions,
            wouldAlsoGain: gaining,
            wouldLose: gaining.filter { !self.rights(of: $0).isSubset(of: after.rights(of: $0)) }
        )
    }

    /// Takes each phone out of exactly the lists whose switch would wake it.
    private func removalsKeepingOut(_ deviceIds: [String], additions: [AccessChange]) -> [AccessChange] {
        deviceIds.flatMap { id in
            additions.compactMap { addition -> AccessChange? in
                guard phonesGaining(from: [addition]).contains(id) else { return nil }
                switch addition {
                case .gate: return .gate(GatePatch(removeDeviceId: id))
                case .steering: return .steering(SteeringPatch(removeDeviceId: id))
                case .handoff: return .handoff(HandoffPatch(removeDeviceId: id))
                }
            }
        }
    }
}

// MARK: - Carrying it out

/// The daemon calls a plan needs. `LocalHerdallClient` is the real one.
public protocol AccessAdmin {
    func readAccess() async throws -> AccessState
    func send(_ change: AccessChange) async throws
}

public struct AccessResult: Equatable, Sendable {
    /// What the daemon says now; nil when it could not be read.
    public let state: AccessState?
    /// Plain message, nil when everything worked.
    public let problem: String?
}

/// Runs a plan. The three configs are separate calls, so a failure can leave a mix behind: removals
/// always run to the end, additions stop at the first failure, and the result is read back either way.
public func carryOut(_ plan: PhoneLevelPlan, with admin: AccessAdmin) async -> AccessResult {
    var failure: String?
    for change in plan.removals {
        do { try await admin.send(change) } catch { failure = failure ?? plainSentence(for: error) }
    }
    if failure == nil {
        for change in plan.additions {
            do {
                try await admin.send(change)
            } catch {
                failure = plainSentence(for: error)
                break
            }
        }
    }
    guard let state = try? await admin.readAccess() else {
        return AccessResult(state: nil, problem: failure ?? "Could not check the result. Open this page again.")
    }
    if let failure { return AccessResult(state: state, problem: "Not everything was changed. \(failure)") }
    guard state.level(of: plan.deviceId) == plan.level else {
        return AccessResult(state: state, problem: "The change did not take effect. The current level is shown.")
    }
    return AccessResult(state: state, problem: nil)
}
