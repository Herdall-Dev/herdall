import Foundation

// The shared inbox model: one flat list ordered by whose move it is. Mirrors
// `mobile/shared/.../model/InboxModels.kt` one to one (same rules, same texts); change both together.
// The Mac app is English only today, so every `locale` defaults to `.en`.

public enum InboxSection: String, CaseIterable, Hashable, Identifiable, Sendable {
    case needsYou
    case failed
    case done
    case working
    case earlier

    public var id: String { rawValue }

    /// Section title and state word ("Needs you", "Failed", "Done", "Working", "Earlier").
    public var title: String { title(locale: .en) }

    public func title(locale: HerdallLocale) -> String { InboxStrings(locale).sectionTitle(self) }
}

/// One session as the inbox shows it. Every text is final: plain and without Markdown.
public struct InboxRow: Hashable, Identifiable, Sendable {
    public var id: String { session.sessionKey }
    public var sessionKey: String { session.sessionKey }
    public let session: SessionSnapshot
    public let section: InboxSection
    public let title: String
    /// One plain sentence: what it wants, what went wrong, how it ended, or what it does now.
    public let line: String
    /// "Step 4 of 5" while it works through real steps, else nil.
    public let stepText: String?
    public let repoName: String
    public let agentName: String
    /// "repo · Agent", plus the host when a host name was passed.
    public let place: String
    /// The time `timeLabel` counts from (waiting since, working since, or last change).
    public let sinceMs: Int64
    /// "now", "1m", "2h", "3d"; empty when the time is unknown.
    public let timeLabel: String
    /// Full spoken text. Starts with the state word, so state is never colour alone.
    public let accessibilityLabel: String
    public let isMuted: Bool
    public let isPinned: Bool
    /// True for a finished result that was not opened yet.
    public let isUnread: Bool
}

/// A non-empty inbox section with its rows in display order.
public struct InboxGroup: Hashable, Identifiable, Sendable {
    public var id: InboxSection { section }
    public let section: InboxSection
    public let rows: [InboxRow]

    public var title: String { section.title }

    /// Rows that count: muted sessions stay listed but never add to a number.
    public var count: Int { rows.filter { !$0.isMuted }.count }
}

/// Whether and where a waiting session can be answered.
public enum AnswerCapability: String, CaseIterable, Hashable, Sendable {
    /// A live request that may be answered here: show the actions.
    case answerHere
    /// The time to answer here ran out; the agent still asks in the terminal.
    case timedOut
    /// Somebody answered it on the computer.
    case answeredElsewhere
    /// The agent never takes answers from outside its own window.
    case onlyInAgent
    /// Answering is off here and can be switched on in Settings.
    case offForThisDevice
    /// The agent asks in its terminal and there is nothing to answer here.
    case inTerminal
}

public struct AnswerState: Hashable, Sendable {
    public let capability: AnswerCapability
    /// Plain sentence for the place where the actions would be.
    public let sentence: String
    /// Optional second sentence ("This one waits for you on studio-mac.").
    public let detail: String?

    public var canAnswerHere: Bool { capability == .answerHere }

    /// True when the UI may offer the way to the setting. It never switches it on by itself.
    public var canBeSwitchedOn: Bool { capability == .offForThisDevice }
}

/// What the text box at the bottom of a session does right now.
public enum MessageBoxKind: String, CaseIterable, Hashable, Sendable {
    /// Queue a note (`enqueueSteering` with `MessageBox.noteMode`).
    case runningNote
    /// Send the next message to a finished session, open or closed (`replyIdleSession`).
    case reply
    /// Free text answer to the open question (`decideGate` with `.allow` and `answers`).
    case answer
    /// No box; `MessageBox.reason` says why in one line.
    case unavailable
}

public struct MessageBox: Hashable, Sendable {
    public let kind: MessageBoxKind
    /// Label and placeholder; empty for `.unavailable`.
    public let placeholder: String
    /// Why there is no box; nil for every other kind.
    public let reason: String?
    /// The delivery mode a note needs for this agent. Set for `.runningNote`, and for a waiting
    /// session whose agent could still take a note (offer it in the menu, not as a box).
    public let noteMode: SteeringMode?
    /// What to say once a note is queued; set together with `noteMode`.
    public let noteConfirmation: String?
    /// True on the computer itself when only its switch for replies to open sessions is missing.
    public let canTurnOnOpenReplies: Bool

    public var isAvailable: Bool { kind != .unavailable }

    init(
        kind: MessageBoxKind,
        placeholder: String = "",
        reason: String? = nil,
        noteMode: SteeringMode? = nil,
        noteConfirmation: String? = nil,
        canTurnOnOpenReplies: Bool = false
    ) {
        self.kind = kind
        self.placeholder = placeholder
        self.reason = reason
        self.noteMode = noteMode
        self.noteConfirmation = noteConfirmation
        self.canTurnOnOpenReplies = canTurnOnOpenReplies
    }
}

/// What this app may do. Phones get it from the computer; the Mac app builds it from the settings
/// with `local(gate:steering:handoff:agent:)`.
public struct HostCapabilities: Hashable, Sendable {
    public var canApprove: Bool
    public var canSteer: Bool
    public var idleReplyEnabled: Bool
    /// The computer's switch for messages into open sessions.
    public var openReplyEnabled: Bool
    /// Whether this app may use it. The same as `openReplyEnabled` on the computer itself.
    public var remoteOpenReplyEnabled: Bool
    /// True on the computer itself, where `PendingGateInfo.remoteAllowed` (about phones) does not apply.
    public var isLocal: Bool

    public init(
        canApprove: Bool = false,
        canSteer: Bool = false,
        idleReplyEnabled: Bool = false,
        openReplyEnabled: Bool = false,
        remoteOpenReplyEnabled: Bool = false,
        isLocal: Bool = false
    ) {
        self.canApprove = canApprove
        self.canSteer = canSteer
        self.idleReplyEnabled = idleReplyEnabled
        self.openReplyEnabled = openReplyEnabled
        self.remoteOpenReplyEnabled = remoteOpenReplyEnabled
        self.isLocal = isLocal
    }

    /// The Mac app's own rights for one agent. Continuing a closed session is always open on loopback.
    public static func local(
        gate: GateConfig, steering: SteeringConfig, handoff: HandoffConfig, agent: AgentKind
    ) -> HostCapabilities {
        HostCapabilities(
            // `herdall acp` is an explicit opt-in bridge and is not part of `enabledAgents`.
            canApprove: gate.enabled && gate.allowLocalMac && (agent == .custom || gate.enabledAgents.contains(agent)),
            canSteer: steering.enabled && steering.allowLocalMac,
            idleReplyEnabled: true,
            openReplyEnabled: handoff.openReplyEnabled,
            remoteOpenReplyEnabled: handoff.openReplyEnabled,
            isLocal: true
        )
    }
}

/// One limit window ("5-hour", "Weekly", "Monthly spend").
public struct LimitWindow: Hashable, Identifiable, Sendable {
    public var id: String { label }
    public let label: String
    public let title: String
    public let percentLeft: Int
    public let isLow: Bool
    public let resetsAtMs: Int64?
    /// "24% left".
    public let leftLine: String
}

/// What is left on one agent account. The wire value is already percent left, never percent used.
public struct LimitSummary: Hashable, Identifiable, Sendable {
    public var id: AgentKind { agent }
    public let agent: AgentKind
    public let agentName: String
    /// The window the short line talks about, see `AgentQuota.limitSummary`.
    public let headline: LimitWindow
    public let windows: [LimitWindow]
    public let isStale: Bool
    /// Age of stale numbers ("Updated 2h ago"), nil while they are fresh.
    public let staleText: String?
    /// "Claude 24%", for a bar that already said "left" once.
    public let shortBarLine: String

    public var percentLeft: Int { headline.percentLeft }
    /// 25% or less: show the reset time and emphasise it.
    public var isLow: Bool { headline.isLow }
    public var resetsAtMs: Int64? { headline.resetsAtMs }
    /// "24% left".
    public var leftLine: String { headline.leftLine }
    /// "Claude 24% left", for the bottom bar.
    public var barLine: String { "\(agentName) \(leftLine)" }

    /// Spoken summary of every window. The UI appends the reset time in the system's format.
    public var accessibilityLabel: String {
        ([agentName] + windows.map { "\($0.title), \($0.leftLine)" } + [staleText].compactMap { $0 })
            .joined(separator: ". ")
    }
}

/// What to do about a session that its limit stopped.
public enum LimitAdviceKind: String, CaseIterable, Hashable, Sendable {
    /// Claude usually goes on by itself after the reset. Handing off stays possible, but second.
    case wait
    /// Nothing goes on by itself soon: another agent is the way forward.
    case handOff
}

public struct LimitAdvice: Hashable, Sendable {
    public let kind: LimitAdviceKind
    /// When the last exhausted window resets; nil when that is not known.
    public let resetAtMs: Int64?

    public init(kind: LimitAdviceKind, resetAtMs: Int64?) {
        self.kind = kind
        self.resetAtMs = resetAtMs
    }

    /// The first thing to say about the session. `when` comes from `resetMoment`. Says "usually",
    /// because Herdall cannot know that Claude goes on.
    public func sentence(when: String, locale: HerdallLocale = .en) -> String {
        let strings = InboxStrings(locale)
        switch kind {
        case .wait:
            return strings.pick(
                "The limit resets \(when). Claude usually continues by itself then if you leave it open.",
                "Sınır \(when) saatinde yenilenir. Açık bırakırsan Claude genellikle kendisi devam eder."
            )
        case .handOff:
            return strings.pick(
                "The limit resets \(when).",
                "Sınır \(when) saatinde yenilenir."
            )
        }
    }

    /// Shown above the handoff choices while Claude would go on by itself; nil otherwise.
    public func handoffWarning(when: String, locale: HerdallLocale = .en) -> String? {
        guard kind == .wait else { return nil }
        return InboxStrings(locale).pick(
            "Press Esc in Claude or close it first. Otherwise it continues \(when) and both agents change the same files.",
            "Önce Claude'da Esc'e bas ya da pencereyi kapat. Yoksa \(when) saatinde kendisi devam eder ve iki ajan aynı dosyaları değiştirir."
        )
    }
}

/// One "Continue with" row.
public struct HandoffChoice: Hashable, Identifiable, Sendable {
    public var id: AgentKind { agent }
    public let agent: AgentKind
    /// "Codex", or "New Claude session" for the agent the session already runs in.
    public let name: String
    /// Nil when there is no limit data for the agent.
    public let percentLeft: Int?
    /// "82% left", "Limit reached" or "No limit data".
    public let limitLine: String
    public let isLow: Bool
    public let isExhausted: Bool
    public let isRecommended: Bool
    /// The session's own agent, starting over with the brief and an empty context.
    public var isSameAgent = false

    /// "Hand off to Codex", or "Continue in a new session" for the same agent.
    public var actionTitle: String { actionTitle(locale: .en) }

    public func actionTitle(locale: HerdallLocale) -> String {
        let strings = InboxStrings(locale)
        return isSameAgent
            ? strings.pick("Continue in a new session", "Yeni oturumda sürdür")
            : strings.pick("Hand off to \(name)", "\(name) ajanına devret")
    }
}

/// At or below this, a limit is low. Same threshold as the handoff suggestion.
public let lowLimitPercent = 25

/// Claude goes on a minute or two after the reset, so the advice holds a little longer than that.
let limitResetGraceMs: Int64 = 10 * 60_000

/// Waiting is only good advice when the limit resets within a day.
let limitWaitMaxMs: Int64 = 24 * 3_600_000

/// Time and duration words the inbox uses.
public enum InboxFormat {
    /// "now", "1m", "2h", "3d"; empty when unknown.
    public static func timeLabel(sinceMs: Int64, nowMs: Int64, locale: HerdallLocale = .en) -> String {
        sinceMs <= 0 ? "" : InboxStrings(locale).compactAge(minutes: minutes(from: sinceMs, to: nowMs))
    }

    /// "just now", "1 minute", "2 hours", "3 days"; empty when unknown.
    public static func spokenTime(sinceMs: Int64, nowMs: Int64, locale: HerdallLocale = .en) -> String {
        sinceMs <= 0 ? "" : InboxStrings(locale).spokenAge(minutes: minutes(from: sinceMs, to: nowMs))
    }

    /// "45 sec", "18 min", "1 h 12 min".
    public static func duration(ms: Int64, locale: HerdallLocale = .en) -> String {
        InboxStrings(locale).plainDuration(seconds: max(0, ms / 1000))
    }

    static func minutes(from sinceMs: Int64, to nowMs: Int64) -> Int64 {
        max(0, (nowMs - sinceMs) / 60_000)
    }
}

// MARK: - Agent facts (verified against src/gate.rs, src/steering.rs and src/handoff.rs)

extension AgentKind {
    /// Everyday name for sentences: "Gemini", not "Gemini CLI".
    public var plainName: String { plainName(locale: .en) }

    public func plainName(locale: HerdallLocale) -> String {
        switch self {
        case .gemini: return "Gemini"
        case .custom: return InboxStrings(locale).pick("Agent", "Ajan")
        default: return displayName
        }
    }

    /// Agents whose approvals can only be answered in their own window. `is_passive_only_agent`
    /// names Antigravity and Cline; the hooks of Windsurf and Devin are passive as well.
    var takesAnswersOnlyInItsWindow: Bool {
        switch self {
        case .antigravity, .cline, .windsurf, .devin: return true
        default: return false
        }
    }

    /// The delivery mode that reaches the agent soonest, or nil when it takes no notes at all.
    var preferredNoteMode: SteeringMode? {
        switch self {
        case .claude, .antigravity, .gemini, .opencode, .cline: return .whisper
        // Codex reads notes only when a turn ends; a whisper note would never be delivered.
        case .codex: return .turnEnd
        case .grok, .windsurf, .devin, .custom: return nil
        }
    }
}

// MARK: - Public entry points

extension MissionControlState {
    /// The inbox: non-empty sections in fixed order (needs you, failed, done, working, earlier),
    /// each session exactly once. Needs you: pinned first, then the longest wait. Working: pinned
    /// first, then by session start, so rows never move while agents work. The others: newest first.
    /// Muted sessions stay in their section after the others. Pass `hostName` only to name the computer.
    public func inboxSections(
        seenOutcomes: [String: Int64],
        nowMs: Int64,
        hostName: String? = nil,
        locale: HerdallLocale = .en
    ) -> [InboxGroup] {
        let bySection = Dictionary(grouping: orderedSessions) { $0.inboxSection(seenOutcomes: seenOutcomes) }
        return InboxSection.allCases.compactMap { section in
            guard let members = bySection[section] else { return nil }
            let presenter = InboxPresenter(nowMs: nowMs, hostName: hostName, locale: locale)
            return InboxGroup(
                section: section,
                rows: members
                    .sorted { InboxPresenter.precedes($0, $1, in: section) }
                    .map { presenter.row($0, section: section) }
            )
        }
    }

    /// Unmuted sessions that wait for the user: the badge number.
    public var needsYouCount: Int {
        sessions.values.filter { $0.status == .waitingInput && !$0.muted }.count
    }

    /// What is left per account, tightest first. Accounts without a current window are left out.
    public func limitSummaries(nowMs: Int64, locale: HerdallLocale = .en) -> [LimitSummary] {
        let agentOrder = AgentKind.allCases
        return quotas
            .compactMap { $0.limitSummary(nowMs: nowMs, locale: locale) }
            .sorted { a, b in
                if a.percentLeft != b.percentLeft { return a.percentLeft < b.percentLeft }
                return (agentOrder.firstIndex(of: a.agent) ?? 0) < (agentOrder.firstIndex(of: b.agent) ?? 0)
            }
    }

    /// "Continue with" rows for a handoff response, with the same percent the limits show.
    public func handoffChoices(
        response: HandoffResponse,
        nowMs: Int64,
        locale: HerdallLocale = .en
    ) -> [HandoffChoice] {
        let limits = limitSummaries(nowMs: nowMs, locale: locale)
        let strings = InboxStrings(locale)
        return response.candidates.map { candidate in
            // The limit list and this list must never show two numbers for one account.
            let known = limits.first { $0.agent == candidate.agent }?.percentLeft
            let left = candidate.exhausted ? 0 : known ?? candidate.bindingRemainingPct.map { min(100, max(0, $0)) }
            let line: String
            switch left {
            case nil: line = strings.pick("No limit data", "Sınır bilgisi yok")
            case 0?: line = strings.pick("Limit reached", "Sınıra ulaştı")
            case let value?: line = strings.percentLeft(value)
            }
            let agentName = candidate.agent.plainName(locale: locale)
            // Older daemons never list the source agent.
            let isSameAgent = candidate.agent == response.sourceAgent
            return HandoffChoice(
                agent: candidate.agent,
                name: isSameAgent ? strings.pick("New \(agentName) session", "Yeni \(agentName) oturumu") : agentName,
                percentLeft: left,
                limitLine: line,
                isLow: left.map { $0 <= lowLimitPercent } ?? false,
                isExhausted: left == 0,
                isRecommended: candidate.agent == response.recommendedTarget,
                isSameAgent: isSameAgent
            )
        }
    }
}

extension AgentQuota {
    /// What is left on this account, or nil when no window is current.
    ///
    /// The headline is the shortest running window (the 5-hour one), because that is what stops the
    /// next request. A longer window takes over once it is low (`lowLimitPercent`) and tighter.
    public func limitSummary(nowMs: Int64, locale: HerdallLocale = .en) -> LimitSummary? {
        let strings = InboxStrings(locale)
        let limits = visibleWindows(nowMs: nowMs).map { window -> LimitWindow in
            let left = min(100, max(0, window.remainingPct))
            return LimitWindow(
                label: window.label,
                title: strings.limitWindowTitle(window),
                percentLeft: left,
                isLow: left <= lowLimitPercent,
                resetsAtMs: window.resetsAtMs,
                leftLine: strings.percentLeft(left)
            )
        }
        guard let first = limits.first, let tightest = limits.min(by: { $0.percentLeft < $1.percentLeft }) else {
            return nil
        }
        let headline = tightest.isLow && tightest.percentLeft < first.percentLeft ? tightest : first
        let stale = isStale(nowMs: nowMs)
        let age = InboxFormat.timeLabel(sinceMs: max(1, updatedAtMs), nowMs: nowMs, locale: locale)
        let name = agent.plainName(locale: locale)
        return LimitSummary(
            agent: agent,
            agentName: name,
            headline: headline,
            windows: limits,
            isStale: stale,
            staleText: stale ? strings.pick("Updated \(age) ago", "\(age) önce güncellendi") : nil,
            shortBarLine: "\(name) \(strings.percent(headline.percentLeft))"
        )
    }
}

extension PendingGateInfo {
    /// "Answer here for 0:47": how long this app can still answer.
    public func answerWindowLabel(nowMs: Int64, locale: HerdallLocale = .en) -> String {
        let rem = gateRemainingSeconds(expiresAtMs: expiresAtMs, nowMs: nowMs)
        let secs = rem % 60
        let clock = "\(rem / 60):\(secs < 10 ? "0" : "")\(secs)"
        return InboxStrings(locale).pick("Answer here for \(clock)", "Buradan cevaplamak için \(clock) kaldı")
    }
}

extension SessionSnapshot {
    /// Agent name for sentences: the run's harness, "Cursor", or `AgentKind.plainName`.
    public var plainAgentName: String { plainAgentName(locale: .en) }

    public func plainAgentName(locale: HerdallLocale) -> String {
        if let harness = run?.harness?.trimmed { return harness }
        return agent == .grok && surface != .cli ? "Cursor" : agent.plainName(locale: locale)
    }

    /// "Claude in the cloud", nil for a session that runs on this computer.
    public var cloudAgentName: String? { cloud == nil ? nil : InboxStrings(.en).agentInCloud(plainAgentName) }

    /// Which inbox section the session belongs to right now.
    public func inboxSection(seenOutcomes: [String: Int64]) -> InboxSection {
        switch status {
        case .waitingInput: return .needsYou
        case _ where keptOpen: return .earlier
        case .error: return .failed
        case .running: return .working
        default: return hasUnseenOutcome(self, seenOutcomes: seenOutcomes) ? .done : .earlier
        }
    }

    /// Which content the session's own page shows. Old news still says there how it ended.
    public func pageSection(seenOutcomes: [String: Int64]) -> InboxSection {
        var fresh = self
        fresh.keptOpen = false
        return fresh.inboxSection(seenOutcomes: seenOutcomes)
    }

    /// The session as one inbox row. Pass `hostName` only where the row should name the computer.
    public func inboxRow(
        seenOutcomes: [String: Int64],
        nowMs: Int64,
        hostName: String? = nil,
        locale: HerdallLocale = .en
    ) -> InboxRow {
        InboxPresenter(nowMs: nowMs, hostName: hostName, locale: locale)
            .row(self, section: inboxSection(seenOutcomes: seenOutcomes))
    }

    /// The one plain line ("Wants to edit src/routes/login.ts", "Finished in 18 min").
    public var inboxLine: String { inboxLine(locale: .en) }

    public func inboxLine(locale: HerdallLocale) -> String {
        InboxPresenter(nowMs: 0, hostName: nil, locale: locale).line(self)
    }

    /// "Step 4 of 5" (or "Round 14 of 20" for a loop), nil without real steps.
    public var stepText: String? { stepText(locale: .en) }

    public func stepText(locale: HerdallLocale) -> String? {
        let strings = InboxStrings(locale)
        if !planSteps.isEmpty {
            let active = planSteps.firstIndex { $0.state.lowercased() == "active" }
            let current = active.map { $0 + 1 } ?? min(completedStepsCount + 1, planSteps.count)
            return strings.pick("Step \(current) of \(planSteps.count)", "Adım \(current)/\(planSteps.count)")
        }
        guard let round = run?.iterationCurrent, let total = run?.iterationTotal, total > 0 else { return nil }
        let current = min(total, max(0, round))
        return strings.pick("Round \(current) of \(total)", "Tur \(current)/\(total)")
    }

    /// First header line of the detail view: "repo · branch".
    public var repoBranchLine: String {
        [repoName, branchLabel].compactMap { $0 }.joined(separator: " · ")
    }

    /// Agents that read notes at a step and at the end of a turn (`hook_supports_whisper` and
    /// `hook_supports_turn_end`). Codex and Cline know one of the two, so there is nothing to choose.
    public var canChooseNoteTime: Bool {
        switch agent {
        case .claude, .antigravity, .gemini, .opencode: return true
        default: return false
        }
    }

    /// What to say once a note is queued in `mode`.
    public func noteConfirmation(mode: SteeringMode, locale: HerdallLocale = .en) -> String {
        InboxStrings(locale).noteConfirmation(
            agent: plainAgentName(locale: locale), mode: mode, inTurn: status == .running || status == .waitingInput
        )
    }

    /// The repository, else the project; nil when neither is known. Never the agent, whose name follows.
    var repoName: String? { lastPathComponent(of: repoRoot) ?? projectName.trimmed }

    /// Second header line: "Claude on studio-mac · waiting 1m". A nil `hostName` leaves the host out.
    public func detailStatusLine(hostName: String?, nowMs: Int64, locale: HerdallLocale = .en) -> String {
        InboxPresenter(nowMs: nowMs, hostName: hostName, locale: locale).detailStatus(self)
    }

    /// Whether and where the open request can be answered; nil unless the session is waiting.
    /// The computer itself passes a nil `hostName`.
    public func answerState(
        capabilities: HostCapabilities,
        hostName: String?,
        nowMs: Int64,
        locale: HerdallLocale = .en
    ) -> AnswerState? {
        InboxPresenter(nowMs: nowMs, hostName: hostName, locale: locale).answerState(self, capabilities)
    }

    /// What the text box does right now, or why there is none. `quotas` decide what a session
    /// stopped by its limit says; without them it names another agent.
    public func messageBox(
        capabilities: HostCapabilities,
        hostName: String?,
        nowMs: Int64,
        quotas: [AgentQuota] = [],
        locale: HerdallLocale = .en
    ) -> MessageBox {
        InboxPresenter(nowMs: nowMs, hostName: hostName, locale: locale)
            .messageBox(self, capabilities, advice: limitAdvice(quotas: quotas, nowMs: nowMs))
    }

    /// Wait or hand off, for a session stopped by its limit; nil for every other session.
    ///
    /// Reads `windows` and not `visibleWindows`, which drops a window one minute after its reset. Once
    /// the daemon has sent numbers without the window, the reset time is gone and the answer is `.handOff`.
    public func limitAdvice(quotas: [AgentQuota], nowMs: Int64) -> LimitAdvice? {
        guard isQuotaLimitError, cloud == nil else { return nil }
        let exhausted = (quotas.first { $0.agent == agent }?.windows ?? []).filter { window in
            window.remainingPct <= 0 && window.resetsAtMs.map { $0 + limitResetGraceMs >= nowMs } ?? true
        }
        guard let resetAtMs = exhausted.compactMap(\.resetsAtMs).max() else {
            return LimitAdvice(kind: .handOff, resetAtMs: nil)
        }
        let autoResume = quotaAutoResume?.state
        let continuesByItself = agent == .claude
            && resetAtMs - nowMs <= limitWaitMaxMs
            && !exhausted.contains(where: \.isSpend)
            && autoResume != .disabled && autoResume != .stale
        return LimitAdvice(kind: continuesByItself ? .wait : .handOff, resetAtMs: resetAtMs)
    }

    /// "Claude continued." after Allow or an answer, "Denied. Claude continued." after Deny.
    public func continuedNotice(denied: Bool, locale: HerdallLocale = .en) -> String {
        let agent = plainAgentName(locale: locale)
        let continued = InboxStrings(locale).pick("\(agent) continued.", "\(agent) devam etti.")
        return denied ? InboxStrings(locale).pick("Denied. ", "Reddedildi. ") + continued : continued
    }
}

// MARK: - Presenter

/// Builds the inbox texts. Kept apart from `SessionSnapshot` so the wire model stays readable.
struct InboxPresenter {
    /// A fallback belongs to the current request when it was recorded at most this much earlier.
    private static let fallbackMatchMs: Int64 = 60_000
    private static let maxInlinePath = 48
    private static let maxLine = 200

    private static let editTools: Set<String> = [
        "edit", "write", "multiedit", "edit_file", "write_file", "write_to_file", "replace_file_content",
        "multi_replace_file_content", "replace_in_file", "apply_patch", "write_code", "notebookedit",
        "replace", "patch", "create_file",
    ]
    private static let commandTools: Set<String> = [
        "bash", "run_command", "shell", "exec", "terminal", "run_shell_command",
    ]
    private static let readTools: Set<String> = ["read", "read_file", "view_file", "view"]
    private static let planTools: Set<String> = ["exitplanmode", "exit_plan_mode", "approve_plan", "submit_plan"]

    let nowMs: Int64
    let hostName: String?
    let locale: HerdallLocale

    private var strings: InboxStrings { InboxStrings(locale) }
    /// The host as sentences name it, nil when no name was passed.
    private var host: String? { hostName.map { hostDisplayName($0, locale: locale) } }

    static func precedes(_ a: SessionSnapshot, _ b: SessionSnapshot, in section: InboxSection) -> Bool {
        if a.muted != b.muted { return !a.muted }
        switch section {
        case .needsYou, .working:
            if a.pinned != b.pinned { return a.pinned }
            // Working rows sort by session start, not the last event: they must not move.
            let aMs = section == .working ? firstKnown(a.startedAtMs, a.statusChangedAtMs) : sinceMs(a, section)
            let bMs = section == .working ? firstKnown(b.startedAtMs, b.statusChangedAtMs) : sinceMs(b, section)
            if aMs != bMs { return aMs < bMs }
        case .failed, .done, .earlier:
            let aMs = sinceMs(a, section)
            let bMs = sinceMs(b, section)
            if aMs != bMs { return aMs > bMs }
        }
        return a.sessionKey < b.sessionKey
    }

    private static func firstKnown(_ candidates: Int64?...) -> Int64 {
        candidates.compactMap { $0 }.first { $0 > 0 } ?? 0
    }

    static func sinceMs(_ session: SessionSnapshot, _ section: InboxSection) -> Int64 {
        switch section {
        case .needsYou: return firstKnown(session.waiting?.sinceMs, session.statusChangedAtMs, session.lastEventAtMs)
        case .working: return firstKnown(session.statusChangedAtMs, session.startedAtMs, session.lastEventAtMs)
        case .failed, .done, .earlier: return firstKnown(session.lastEventAtMs, session.statusChangedAtMs)
        }
    }

    func row(_ session: SessionSnapshot, section: InboxSection) -> InboxRow {
        let agent = session.plainAgentName(locale: locale)
        let plainTitle = plain(session.displayTitle)
        let title = plainTitle.isEmpty ? agent : plainTitle
        let text = line(session)
        let step = section == .working ? session.stepText(locale: locale) : nil
        let since = Self.sinceMs(session, section)
        let place = [session.repoName, agentOnHost(session)].compactMap { $0 }.joined(separator: " · ")
        let spoken = [
            section.title(locale: locale),
            title,
            text,
            step ?? "",
            place.replacingOccurrences(of: " · ", with: ", "),
            InboxFormat.spokenTime(sinceMs: since, nowMs: nowMs, locale: locale),
            session.pinned ? strings.pick("Pinned", "Sabitlendi") : "",
            session.muted ? strings.pick("Muted", "Sessizde") : "",
        ]
        return InboxRow(
            session: session,
            section: section,
            title: title,
            line: text,
            stepText: step,
            repoName: session.repoName ?? agent,
            agentName: agent,
            place: place,
            sinceMs: since,
            timeLabel: InboxFormat.timeLabel(sinceMs: since, nowMs: nowMs, locale: locale),
            accessibilityLabel: spoken
                .compactMap { part -> String? in
                    var clean = part.trimmingCharacters(in: .whitespacesAndNewlines)
                    while clean.hasSuffix(".") { clean.removeLast() }
                    return clean.isEmpty ? nil : clean
                }
                .joined(separator: ". "),
            isMuted: session.muted,
            isPinned: session.pinned,
            isUnread: section == .done
        )
    }

    private func agentOnHost(_ session: SessionSnapshot) -> String {
        let agent = session.plainAgentName(locale: locale)
        // The computer that lists a cloud session is not the one it runs on.
        if session.cloud != nil { return strings.agentInCloud(agent) }
        guard hostName?.trimmed != nil, let host else { return agent }
        let trHost = strings.isDefaultHost(host) ? "bilgisayarında" : host
        return strings.pick("\(agent) on \(host)", "\(agent), \(trHost)")
    }

    func detailStatus(_ session: SessionSnapshot) -> String {
        // Seen or unseen makes no difference to the words here: both finished. How it ended does.
        let section = session.pageSection(seenOutcomes: [:])
        let since = Self.sinceMs(session, section)
        guard since > 0 else { return agentOnHost(session) }
        let minutes = InboxFormat.minutes(from: since, to: nowMs)
        let state: String
        if session.status == .stale {
            state = strings.noNewsFor(minutes: minutes)
        } else if session.status == .idle && !hasFinishedSomething(session) {
            state = strings.idleFor(minutes: minutes)
        } else {
            state = strings.stateWithTime(section, minutes: minutes)
        }
        return "\(agentOnHost(session)) · \(state)"
    }

    /// False for a session that was only opened: it is idle, not finished.
    private func hasFinishedSomething(_ session: SessionSnapshot) -> Bool {
        session.isCompletedState || (session.lastTurnDurationMs ?? 0) >= 1000 || session.outcomeCollapsedLead != nil
    }

    // MARK: The one plain line

    func line(_ session: SessionSnapshot) -> String {
        switch session.status {
        case .waitingInput: return waitingLine(session.waiting)
        case .error: return failedLine(session)
        case .running: return workingLine(session)
        case .idle, .ended: return finishedLine(session)
        case .stale: return strings.pick("No news for a while", "Bir süredir haber yok")
        }
    }

    private func waitingLine(_ waiting: WaitingState?) -> String {
        guard let waiting else { return waitingReasonLabel(.unknown, locale: locale) }
        let questions = (waiting.gate?.questions ?? []) + waiting.questions
        if let first = questions.first(where: { $0.question.trimmed != nil }) {
            let question = plain(first.question)
            if !question.isEmpty { return question }
        }
        if let gate = waiting.gate { return gateLine(gate) }

        let tool = waiting.toolName?.trimmed
        let target = waiting.targetSummary?.trimmed
        let message = waiting.messagePreview?.trimmed.flatMap { isGenericMessage($0) ? nil : $0 }
        if let tool, Self.planTools.contains(tool.lowercased()) { return strings.wantsPlanReview }
        if waiting.messagePreview?.trimmed?.lowercased() == "waiting for your review" {
            return strings.pick("Has something for you to review", "İncelemeni bekliyor")
        }
        if waiting.reason == .permission, let tool {
            if target == nil, let message, !isCommandTool(tool) { return plain(message) }
            return toolLine(tool, target: target ?? message)
        }
        if waiting.reason == .permission, let target { return strings.wantsToRun(oneLineCommand(target)) }
        if let message {
            let text = plain(message)
            if !text.isEmpty { return text }
        }
        return waitingReasonLabel(waiting.reason, locale: locale)
    }

    private func gateLine(_ gate: PendingGateInfo) -> String {
        switch gate.kind {
        case .planApproval: return strings.wantsPlanReview
        case .question:
            let text = plain(gate.commandPreview)
            return text.isEmpty || text.hasPrefix("{") ? waitingReasonLabel(.question, locale: locale) : text
        case .fileEdit: return toolLine("edit", target: gate.targetPath)
        case .command: return strings.wantsToRun(oneLineCommand(gate.commandPreview))
        // The preview of an unknown tool is its raw JSON input: name the tool instead.
        case .generic: return toolLine(gate.toolName, target: gate.targetPath)
        }
    }

    private func toolLine(_ tool: String, target: String?) -> String {
        let low = tool.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let clean = target?.trimmed
        if Self.editTools.contains(low) {
            guard let clean else { return strings.pick("Wants to edit a file", "Bir dosyayı düzenlemek istiyor") }
            let path = Self.inlinePath(clean)
            return strings.pick("Wants to edit \(path)", "\(path) dosyasını düzenlemek istiyor")
        }
        if isCommandTool(low) { return strings.wantsToRun(clean.map(oneLineCommand) ?? "") }
        if Self.readTools.contains(low), let clean {
            let path = Self.inlinePath(clean)
            return strings.pick("Wants to read \(path)", "\(path) dosyasını okumak istiyor")
        }
        let name = plainToolName(tool)
        return strings.pick("Wants to use \(name)", "\(name) aracını kullanmak istiyor")
    }

    private func isCommandTool(_ tool: String) -> Bool {
        let low = tool.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return Self.commandTools.contains(low) || low.contains("command")
    }

    /// `mcp__tracker__create_issue` reads as "create issue"; plain names stay as they are.
    private func plainToolName(_ tool: String) -> String {
        let clean = tool.trimmingCharacters(in: .whitespacesAndNewlines)
        guard clean.hasPrefix("mcp__"), let last = clean.components(separatedBy: "__").last else { return clean }
        return last.replacingOccurrences(of: "_", with: " ").trimmed ?? clean
    }

    /// Texts the daemon or an adapter writes when it knows nothing more than "it is waiting".
    private func isGenericMessage(_ message: String) -> Bool {
        let low = message.lowercased()
        return low.hasPrefix("tool approval needed") ||
            ["waiting for your review", "waiting for approval", "waiting for your answer", "waiting for input"].contains(low) ||
            (message.hasPrefix("Approve ") && message.hasSuffix("?") && !message.contains("\n"))
    }

    private func failedLine(_ session: SessionSnapshot) -> String {
        if session.isQuotaLimitError { return strings.pick("Hit its usage limit", "Kullanım sınırına ulaştı") }
        return session.lastError.flatMap(firstLine)
            ?? session.digest.flatMap { firstLine($0.headline) }
            ?? strings.pick("Stopped with an error", "Bir hatayla durdu")
    }

    private func workingLine(_ session: SessionSnapshot) -> String {
        let subagents = session.runningSubagentsCount
        if subagents > 0 {
            return strings.pick(
                subagents == 1 ? "1 subagent running" : "\(subagents) subagents running",
                "\(subagents) alt ajan çalışıyor"
            )
        }
        if let step = session.activeStepHeadline.flatMap({ plain($0).trimmed }) { return step }
        if let pulse = session.run?.pulse.flatMap(firstLine) { return pulse }
        // Written by the daemon and never Markdown: `__init__.py` must keep its underscores.
        if let headline = session.digest.flatMap({ oneLineCommand($0.headline).trimmed }) {
            return strings.activityLine(headline)
        }
        guard let tool = session.activeTools.last, let target = tool.targetSummary?.trimmed else {
            return InboxSection.working.title(locale: locale)
        }
        let low = tool.name.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if Self.editTools.contains(low) { return strings.activityLine("Editing \(Self.inlinePath(target))") }
        if Self.readTools.contains(low) { return strings.activityLine("Reading \(Self.inlinePath(target))") }
        if isCommandTool(low) { return strings.activityLine("Running \(oneLineCommand(target))") }
        return InboxSection.working.title(locale: locale)
    }

    private func finishedLine(_ session: SessionSnapshot) -> String {
        if let ms = session.lastTurnDurationMs, ms >= 1000 {
            let duration = InboxFormat.duration(ms: ms, locale: locale)
            return strings.pick("Finished in \(duration)", "\(duration) içinde bitti")
        }
        if let lead = session.outcomeCollapsedLead.flatMap({ plain($0).trimmed }) { return lead }
        if let pulse = session.run?.pulse.flatMap(firstLine) { return pulse }
        return session.isCompletedState
            ? strings.pick("Finished", "Bitti")
            : strings.pick("Ready for the next task", "Yeni göreve hazır")
    }

    private func plain(_ raw: String) -> String { capped(stripOutcomeMarkdownToPlainText(raw)) }

    private func firstLine(_ raw: String) -> String? {
        raw.components(separatedBy: .newlines).lazy.map(plain).first { !$0.isEmpty }
    }

    private func oneLineCommand(_ raw: String) -> String {
        let lines = raw.components(separatedBy: .newlines).compactMap(\.trimmed)
        guard let first = lines.first else { return "" }
        return capped(lines.count > 1 ? "\(first) \u{2026}" : first)
    }

    private func capped(_ text: String) -> String {
        // Counted like the shared Kotlin model does, but never cut inside a character.
        guard text.utf16.count > Self.maxLine else { return text }
        var kept = "", length = 0
        for character in text {
            length += String(character).utf16.count
            guard length < Self.maxLine else { break }
            kept.append(character)
        }
        return kept.trimmingCharacters(in: .whitespacesAndNewlines) + "\u{2026}"
    }

    /// Paths inside the repository stay whole while they fit; long or absolute ones keep two parts.
    static func inlinePath(_ raw: String) -> String {
        let clean = raw.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "\\", with: "/")
        let isInsideRepo = !clean.hasPrefix("/") && !clean.hasPrefix("~") && !clean.contains(":/")
        return isInsideRepo && clean.count <= maxInlinePath ? clean : shortenFilePath(clean)
    }

    // MARK: Answering

    func answerState(_ session: SessionSnapshot, _ capabilities: HostCapabilities) -> AnswerState? {
        guard session.status == .waitingInput else { return nil }
        if session.cloud != nil {
            return AnswerState(
                capability: .inTerminal, sentence: strings.answerInCloud(session.plainAgentName(locale: locale)), detail: nil
            )
        }
        let capability = answerCapability(session, capabilities)
        return AnswerState(
            capability: capability,
            sentence: strings.answerSentence(
                capability,
                agent: session.plainAgentName(locale: locale),
                host: host,
                // Desktop and editor sessions ask in the app's window, not in a terminal.
                inWindow: session.surface == .ide || session.surface == .desktop
            ),
            detail: capability == .onlyInAgent ? host.map {
                let place = strings.hostPlace($0)
                return strings.pick("This one waits for you \(place).", "Bu istek \(place) seni bekliyor.")
            } : nil
        )
    }

    private func answerCapability(_ session: SessionSnapshot, _ capabilities: HostCapabilities) -> AnswerCapability {
        if let gate = session.waiting?.gate {
            // 0 means an older daemon sent no deadline; the daemon stays the judge of it.
            if gate.expiresAtMs > 0 && gate.expiresAtMs <= nowMs { return .timedOut }
            let mayAnswer = capabilities.canApprove && (capabilities.isLocal || gate.remoteAllowed)
            return mayAnswer ? .answerHere : .offForThisDevice
        }
        if session.agent.takesAnswersOnlyInItsWindow { return .onlyInAgent }
        if let fallback = session.visibleGateFallback(nowMs: nowMs),
           fallback.atMs + Self.fallbackMatchMs >= session.waiting?.sinceMs ?? 0 {
            switch fallback.reason {
            case .timeout: return .timedOut
            case .answeredOnHost: return .answeredElsewhere
            case .shutdown, .unknown: return .inTerminal
            }
        }
        return !capabilities.canApprove && !session.isRemoteApprovalOff ? .offForThisDevice : .inTerminal
    }

    // MARK: Message box

    func messageBox(_ session: SessionSnapshot, _ capabilities: HostCapabilities, advice: LimitAdvice?) -> MessageBox {
        let agent = session.plainAgentName(locale: locale)
        let noteMode = capabilities.canSteer ? session.agent.preferredNoteMode : nil
        let confirmation = noteMode.map { session.noteConfirmation(mode: $0, locale: locale) }
        let note = MessageBox(
            kind: .runningNote,
            placeholder: strings.pick("Note for \(agent)'s next step", "Sonraki adım için not yaz"),
            noteMode: noteMode,
            noteConfirmation: confirmation
        )
        let reply = MessageBox(kind: .reply, placeholder: strings.pick("Reply to \(agent)", "Yanıtını yaz"))
        func unavailable(_ reason: String, canTurnOnOpenReplies: Bool = false) -> MessageBox {
            MessageBox(kind: .unavailable, reason: reason, canTurnOnOpenReplies: canTurnOnOpenReplies)
        }

        if session.cloud != nil {
            return unavailable(
                session.status == .waitingInput ? strings.answerInCloud(agent) : strings.replyInCloud(agent)
            )
        }
        switch session.status {
        case .waitingInput:
            let answer = answerState(session, capabilities)
            let gate = session.waiting?.gate
            let questions = gate?.questions ?? []
            let canAnswer = answer?.canAnswerHere == true
            let isLiveQuestion = canAnswer && gate?.kind == .question
            if isLiveQuestion && questions.count == 1 {
                return MessageBox(
                    kind: .answer,
                    placeholder: questions[0].options.isEmpty
                        ? strings.pick("Your answer", "Cevabın")
                        : strings.pick("Another answer", "Başka bir cevap")
                )
            }
            let reason: String
            if isLiveQuestion && questions.count > 1 {
                reason = strings.pick("Answer each question above.", "Yukarıdaki her soruyu cevapla.")
            } else if canAnswer {
                reason = strings.pick("Answer the request first.", "Önce isteği cevapla.")
            } else {
                reason = answer?.sentence ?? ""
            }
            return MessageBox(kind: .unavailable, reason: reason, noteMode: noteMode, noteConfirmation: confirmation)

        case .running:
            if session.agent.preferredNoteMode == nil {
                return unavailable(strings.pick(
                    "\(agent) does not take notes while it works.", "\(agent) çalışırken not kabul etmiyor."
                ))
            }
            return noteMode == nil ? unavailable(strings.notesOff(host: host)) : note

        case .error, .idle, .ended, .stale:
            if advice?.kind == .wait {
                return unavailable(strings.pick(
                    "\(agent) hit its usage limit.", "\(agent) kullanım sınırına ulaştı."
                ))
            }
            if session.isQuotaLimitError {
                return unavailable(strings.pick(
                    "\(agent) hit its usage limit. Continue with another agent.",
                    "\(agent) kullanım sınırına ulaştı. Başka bir ajanla devam et."
                ))
            }
            let isSwitchMissing = capabilities.isLocal && !capabilities.openReplyEnabled
            switch session.replyRoute {
            case nil, "closed":
                break
            case "open":
                return capabilities.remoteOpenReplyEnabled
                    ? reply
                    : unavailable(strings.openRepliesOff(host: host), canTurnOnOpenReplies: isSwitchMissing)
            case "setup":
                return capabilities.openReplyEnabled
                    ? unavailable(strings.pick(
                        "This session does not take messages yet. Reply in its window, or open it again once.",
                        "Bu oturum henüz mesaj almıyor. Penceresinden yanıtla ya da oturumu bir kez yeniden aç."
                    ))
                    : unavailable(
                        strings.openReplyNeedsSwitch(agent: agent, host: host), canTurnOnOpenReplies: isSwitchMissing
                    )
            case "stopped":
                return unavailable(strings.pick(
                    "You stopped \(agent). Type in its window to go on.",
                    "\(agent) durduruldu. Devam etmek için penceresine yaz."
                ))
            default:
                return unavailable(strings.pick(
                    "\(agent) is still open. Reply in its window.", "\(agent) hâlâ açık. Penceresinden yanıtla."
                ))
            }
            // Without a route (an older daemon) nobody knows whether a stale session is still open.
            let isClosed = session.replyRoute != nil
            let canResume = session.supportsIdleCliResume && (isClosed || session.status != .stale)
            if canResume && capabilities.idleReplyEnabled { return reply }
            // An older daemon still takes a note for the next step.
            if !isClosed && noteMode != nil && session.status != .ended { return note }
            if canResume { return unavailable(strings.repliesOff(host: host)) }
            return unavailable(strings.cannotContinueHere(agent: agent, host: host))
        }
    }
}

// MARK: - Texts

/// English and Turkish texts, the same as `HerdallSharedStrings.kt`.
struct InboxStrings {
    let locale: HerdallLocale

    init(_ locale: HerdallLocale) { self.locale = locale }

    func pick(_ en: String, _ tr: String) -> String { locale == .tr ? tr : en }

    func sectionTitle(_ section: InboxSection) -> String {
        switch section {
        case .needsYou: return pick("Needs you", "Seni bekliyor")
        case .failed: return pick("Failed", "Başarısız")
        case .done: return pick("Done", "Bitti")
        case .working: return pick("Working", "Çalışıyor")
        case .earlier: return pick("Earlier", "Daha önce")
        }
    }

    var wantsPlanReview: String { pick("Has a plan for you to review", "Hazırladığı planı incelemeni bekliyor") }

    func wantsToRun(_ command: String) -> String {
        command.isEmpty
            ? pick("Wants to run a command", "Bir komut çalıştırmak istiyor")
            : pick("Wants to run \(command)", "Çalıştırmak istiyor: \(command)")
    }

    func percent(_ value: Int) -> String { pick("\(value)%", "%\(value)") }

    func percentLeft(_ value: Int) -> String { pick("\(value)% left", "%\(value) kaldı") }

    func compactAge(minutes: Int64) -> String {
        let hours = minutes / 60
        let days = hours / 24
        if minutes < 1 { return pick("now", "şimdi") }
        if hours < 1 { return pick("\(minutes)m", "\(minutes) dk") }
        if days < 1 { return pick("\(hours)h", "\(hours) sa") }
        return pick("\(days)d", "\(days) g")
    }

    func spokenAge(minutes: Int64) -> String {
        let hours = minutes / 60
        let days = hours / 24
        if minutes < 1 { return pick("just now", "az önce") }
        if hours < 1 { return pick(minutes == 1 ? "1 minute" : "\(minutes) minutes", "\(minutes) dakika") }
        if days < 1 { return pick(hours == 1 ? "1 hour" : "\(hours) hours", "\(hours) saat") }
        return pick(days == 1 ? "1 day" : "\(days) days", "\(days) gün")
    }

    func plainDuration(seconds: Int64) -> String {
        let minutes = seconds / 60
        let hours = minutes / 60
        let rest = minutes % 60
        let (min, hour) = (pick("min", "dk"), pick("h", "sa"))
        if minutes < 1 { return "\(seconds) \(pick("sec", "sn"))" }
        if hours < 1 { return "\(minutes) \(min)" }
        return rest == 0 ? "\(hours) \(hour)" : "\(hours) \(hour) \(rest) \(min)"
    }

    /// How long something has lasted, as Turkish says it: "5 dakikadır", "2 saattir", "3 gündür".
    private func lastingTr(_ minutes: Int64) -> String {
        let hours = minutes / 60
        if hours < 1 { return "\(minutes) dakikadır" }
        return hours < 24 ? "\(hours) saattir" : "\(hours / 24) gündür"
    }

    /// A session that went quiet: nobody knows whether it finished.
    func noNewsFor(minutes: Int64) -> String {
        if minutes < 1 { return pick("no news", "haber yok") }
        return pick("no news for \(compactAge(minutes: minutes))", "\(lastingTr(minutes)) haber yok")
    }

    /// An open session that has not done anything yet.
    func idleFor(minutes: Int64) -> String {
        if minutes < 1 { return pick("idle", "boşta") }
        return pick("idle \(compactAge(minutes: minutes))", "\(lastingTr(minutes)) boşta")
    }

    func stateWithTime(_ section: InboxSection, minutes: Int64) -> String {
        let time = compactAge(minutes: minutes)
        let isNow = minutes < 1
        switch section {
        case .needsYou: return pick("waiting \(time)", isNow ? "az önce sordu" : "\(lastingTr(minutes)) bekliyor")
        case .working: return pick("working \(time)", isNow ? "az önce başladı" : "\(lastingTr(minutes)) çalışıyor")
        case .failed:
            return isNow ? pick("failed just now", "az önce durdu") : pick("failed \(time) ago", "\(time) önce durdu")
        case .done, .earlier:
            return isNow ? pick("finished just now", "az önce bitti") : pick("finished \(time) ago", "\(time) önce bitti")
        }
    }

    /// The daemon writes activity in English. Known phrases become plain words in both languages;
    /// anything else is the agent's own text and stays as it is.
    func activityLine(_ raw: String) -> String {
        if let fixed = Self.activityPhrases[raw] { return pick(fixed.en, fixed.tr) }
        guard locale == .tr else { return raw }
        if let rest = raw.dropping(prefix: "Editing ") { return "\(rest) düzenleniyor" }
        if let rest = raw.dropping(prefix: "Reading ") { return "\(rest) okunuyor" }
        if let rest = raw.dropping(prefix: "Searching ") { return "\(rest) içinde arıyor" }
        if let rest = raw.dropping(prefix: "Running "), rest.hasSuffix(" tests") {
            return "\(rest.dropLast(" tests".count)) testlerini çalıştırıyor"
        }
        if let rest = raw.dropping(prefix: "Running ") { return "Çalıştırılıyor: \(rest)" }
        return raw
    }

    private static let activityPhrases: [String: (en: String, tr: String)] = [
        "Thinking on task": ("Planning the next step", "Sonraki adımı planlıyor"),
        "Planning next steps": ("Planning the next steps", "Sonraki adımları planlıyor"),
        "Trying another way": ("Trying another way", "Başka bir yol deniyor"),
        "Reading your reply": ("Reading your reply", "Yanıtını okuyor"),
        "Working on task": ("Working", "Çalışıyor"),
        "Building & testing": ("Building and testing", "Derliyor ve test ediyor"),
        "Editing code": ("Editing code", "Kodu düzenliyor"),
        "Exploring codebase": ("Reading the code", "Kodu okuyor"),
        "Inspecting codebase": ("Reading the code", "Kodu okuyor"),
        "Searching codebase": ("Searching the code", "Kodda arıyor"),
        "Running command": ("Running a command", "Bir komut çalıştırıyor"),
        "Running test suite": ("Running the tests", "Testleri çalıştırıyor"),
        "Running subagent": ("Running a subagent", "Bir alt ajan çalıştırıyor"),
        "Building web bundle": ("Building the web bundle", "Web paketini derliyor"),
        "Installing dependencies": ("Installing dependencies", "Bağımlılıkları kuruyor"),
        "Committing changes": ("Committing changes", "Değişiklikleri kaydediyor"),
        "Staging git changes": ("Staging changes", "Değişiklikleri hazırlıyor"),
        "Checking git status": ("Checking git status", "Git durumuna bakıyor"),
        "Pushing branch": ("Pushing to the remote", "Uzak depoya gönderiyor"),
    ]

    func isDefaultHost(_ host: String) -> Bool { host == hostDisplayName(nil, locale: locale) }

    /// "on studio-mac" in English, "studio-mac üzerinde" or "bilgisayarında" in Turkish.
    func hostPlace(_ host: String) -> String {
        pick("on \(host)", isDefaultHost(host) ? "bilgisayarında" : "\(host) üzerinde")
    }

    private func switchOnPlaceTr(_ host: String) -> String {
        isDefaultHost(host) ? "Bilgisayarındaki Herdall'dan" : "\(host) üzerindeki Herdall'dan"
    }

    /// Capital for our own words at the start of a sentence; a computer's name keeps its case.
    private func sentenceStartTr(_ place: String) -> String {
        for (word, capital) in [("bilgisayarında", "Bilgisayarında"), ("terminalde", "Terminalde"), ("kendi", "Kendi")]
        where place.hasPrefix(word) {
            return capital + place.dropFirst(word.count)
        }
        return place
    }

    /// Where the agent asks. `host` is nil on the computer itself, where naming it adds nothing.
    private func askingPlace(host: String?, inWindow: Bool) -> String {
        let place = inWindow ? pick("in its own window", "kendi penceresinde") : pick("in the terminal", "terminalde")
        guard let host else { return place }
        let trHost = inWindow
            ? hostPlace(host)
            : isDefaultHost(host) ? "bilgisayarındaki" : "\(host) üzerindeki"
        return pick("\(place) \(hostPlace(host))", "\(trHost) \(place)")
    }

    func answerSentence(_ capability: AnswerCapability, agent: String, host: String?, inWindow: Bool) -> String {
        let asking = askingPlace(host: host, inWindow: inWindow)
        switch capability {
        case .answerHere:
            return pick("You can answer here.", "Buradan cevaplayabilirsin.")
        case .timedOut:
            return pick(
                "Not answered in time. \(agent) is still asking \(asking).",
                "Zamanında cevaplanmadı. \(agent) hâlâ \(asking) cevap bekliyor."
            )
        case .answeredElsewhere:
            let place = host.map(hostPlace) ?? asking
            return pick("Answered \(place).", "\(sentenceStartTr(place)) cevaplandı.")
        case .onlyInAgent:
            return pick(
                "\(agent) only takes answers in its own window.",
                "\(agent) yalnızca kendi penceresinden cevap alıyor."
            )
        case .offForThisDevice:
            guard let host else {
                return pick(
                    "Answering from Herdall is off. You can switch it on in Settings.",
                    "Herdall'dan cevaplama kapalı. Ayarlar'dan açabilirsin."
                )
            }
            return pick(
                "Answering from this device is off. You can switch it on in Herdall \(hostPlace(host)).",
                "Bu cihazdan cevaplama kapalı. \(switchOnPlaceTr(host)) açabilirsin."
            )
        case .inTerminal:
            return pick("\(agent) is asking \(asking).", "\(agent) \(asking) cevap bekliyor.")
        }
    }

    /// `inTurn` is false for an idle session, where the turn that delivers the note has yet to start.
    func noteConfirmation(agent: String, mode: SteeringMode, inTurn: Bool) -> String {
        switch mode {
        case .whisper: return pick("\(agent) gets it at the next step.", "\(agent) bunu sonraki adımda alacak.")
        case .turnEnd:
            return inTurn
                ? pick("\(agent) gets it when this turn ends.", "\(agent) bunu bu tur bitince alacak.")
                : pick("\(agent) gets it when its next turn ends.", "\(agent) bunu bir sonraki tur bitince alacak.")
        }
    }

    func notesOff(host: String?) -> String {
        guard let host else {
            return pick("Notes are off. You can switch them on in Settings.", "Notlar kapalı. Ayarlar'dan açabilirsin.")
        }
        return pick(
            "Notes from this device are off. You can switch them on in Herdall \(hostPlace(host)).",
            "Bu cihazdan not gönderme kapalı. \(switchOnPlaceTr(host)) açabilirsin."
        )
    }

    func repliesOff(host: String?) -> String {
        guard let host else {
            return pick("Replies are off. You can switch them on in Settings.", "Yanıtlar kapalı. Ayarlar'dan açabilirsin.")
        }
        return pick(
            "Replies from this device are off. You can switch them on in Herdall \(hostPlace(host)).",
            "Bu cihazdan yanıt gönderme kapalı. \(switchOnPlaceTr(host)) açabilirsin."
        )
    }

    func openRepliesOff(host: String?) -> String {
        guard let host else {
            return pick(
                "Replies to open sessions are off. You can switch them on in Settings.",
                "Açık oturumlara yanıt kapalı. Ayarlar'dan açabilirsin."
            )
        }
        return pick(
            "Replies to open sessions are off for this phone. You can switch them on in Herdall \(hostPlace(host)).",
            "Açık oturumlara yanıt bu telefon için kapalı. \(switchOnPlaceTr(host)) açabilirsin."
        )
    }

    /// The session is open and the computer's switch is off.
    func openReplyNeedsSwitch(agent: String, host: String?) -> String {
        guard let host else {
            return pick(
                "\(agent) is still open. Herdall can send your reply there once that is switched on.",
                "\(agent) hâlâ açık. Bu özellik açılınca Herdall yanıtını oraya gönderebilir."
            )
        }
        return pick(
            "\(agent) is still open. Herdall \(hostPlace(host)) can send your reply there once that is switched on.",
            "\(agent) hâlâ açık. Bu özellik \(hostPlace(host)) açılınca Herdall yanıtını oraya gönderebilir."
        )
    }

    func agentInCloud(_ agent: String) -> String { pick("\(agent) in the cloud", "\(agent), bulutta") }

    func replyInCloud(_ agent: String) -> String {
        pick(
            "\(agent) runs in the cloud. Open the session there to write to it.",
            "\(agent) bulutta çalışıyor. Yazmak için oturumu orada aç."
        )
    }

    func answerInCloud(_ agent: String) -> String {
        pick(
            "\(agent) runs in the cloud. Open the session there to answer.",
            "\(agent) bulutta çalışıyor. Cevaplamak için oturumu orada aç."
        )
    }

    func cannotContinueHere(agent: String, host: String?) -> String {
        guard let host else {
            return pick(
                "\(agent) cannot continue from here. Use its own window.",
                "\(agent) buradan devam edemez. Kendi penceresinden devam et."
            )
        }
        return pick(
            "\(agent) cannot continue from here. Use it \(hostPlace(host)).",
            "\(agent) buradan devam edemez. \(isDefaultHost(host) ? "Bilgisayarından" : "\(host) üzerinden") devam et."
        )
    }

    func limitWindowTitle(_ window: QuotaWindow) -> String {
        if window.isSpend {
            switch window.period?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
            case "monthly": return pick("Monthly spend", "Aylık harcama")
            case "weekly": return pick("Weekly spend", "Haftalık harcama")
            case "daily": return pick("Daily spend", "Günlük harcama")
            default: return pick("Spend limit", "Harcama sınırı")
            }
        }
        let clean = window.label.trimmingCharacters(in: .whitespacesAndNewlines)
        switch clean.lowercased() {
        case "5h": return pick("5-hour", "5 saatlik")
        case "7d": return pick("Weekly", "Haftalık")
        case "24h", "1d": return pick("Daily", "Günlük")
        case "30d": return pick("Monthly", "Aylık")
        case "", "quota": return pick("Limit", "Sınır")
        default: return clean
        }
    }
}

private extension String {
    /// Trimmed text, nil when nothing is left.
    var trimmed: String? {
        let clean = trimmingCharacters(in: .whitespacesAndNewlines)
        return clean.isEmpty ? nil : clean
    }

    func dropping(prefix: String) -> String? {
        hasPrefix(prefix) ? String(dropFirst(prefix.count)).trimmed : nil
    }
}
