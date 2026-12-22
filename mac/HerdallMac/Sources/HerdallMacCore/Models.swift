import Foundation

public enum AgentKind: String, Codable, CaseIterable, Hashable, Sendable {
    case antigravity
    case claude
    case grok
    case codex
    case gemini
    case opencode
    case windsurf
    case cline
    case custom

    public var displayName: String {
        switch self {
        case .antigravity: return "Antigravity"
        case .claude: return "Claude"
        case .grok: return "Grok Build"
        case .codex: return "Codex"
        case .gemini: return "Gemini CLI"
        case .opencode: return "OpenCode"
        case .windsurf: return "Windsurf"
        case .cline: return "Cline"
        case .custom: return "Harness"
        }
    }

    public var shortTag: String {
        switch self {
        case .antigravity: return "AG"
        case .claude: return "CL"
        case .grok: return "GK"
        case .codex: return "CX"
        case .gemini: return "GM"
        case .opencode: return "OC"
        case .windsurf: return "WS"
        case .cline: return "CN"
        case .custom: return "RN"
        }
    }

    public var defaultBundleIds: [String] {
        switch self {
        case .antigravity: return ["com.google.antigravity", "com.google.antigravity.ide"]
        case .claude: return ["com.anthropic.claudefordesktop"]
        case .grok: return ["com.todesktop.230313mzl4w4u92", "ai.x.grokbuild"]
        case .codex: return ["com.openai.codex"]
        case .gemini: return []
        case .opencode: return ["ai.opencode.desktop"]
        case .windsurf: return ["com.exafunction.windsurf"]
        case .cline: return ["com.microsoft.VSCode"]
        case .custom: return []
        }
    }

    public var fallbackAppNames: [String] {
        switch self {
        case .antigravity: return ["Antigravity"]
        case .claude: return ["Claude"]
        case .grok: return ["Cursor", "Grok Build"]
        case .codex: return ["Codex"]
        case .gemini: return []
        case .opencode: return ["OpenCode"]
        case .windsurf: return ["Windsurf"]
        case .cline: return ["Visual Studio Code"]
        case .custom: return []
        }
    }
}

public enum RunKind: String, Codable, Hashable, Sendable {
    case agent
    case loop
    case graph
    case workflow

    public var label: String {
        switch self {
        case .agent: return "AGENT"
        case .loop: return "LOOP"
        case .graph: return "GRAPH"
        case .workflow: return "FLOW"
        }
    }
}

public enum PulseOutcome: String, Codable, Hashable, Sendable {
    case ok
    case warn
    case error
}

public struct RunNode: Codable, Hashable, Sendable {
    public let id: String
    public let label: String
    public let state: String

    public init(id: String, label: String, state: String = "pending") {
        self.id = id
        self.label = label
        self.state = state
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.id = try c.decode(String.self, forKey: .id)
        self.label = try c.decode(String.self, forKey: .label)
        self.state = try c.decodeIfPresent(String.self, forKey: .state) ?? "pending"
    }
}

public struct RunMetadata: Codable, Hashable, Sendable {
    public let kind: RunKind?
    public let title: String?
    public let harness: String?
    public let badge: String?
    public let accent: String?
    public let progressPct: Int?
    public let iterationCurrent: Int?
    public let iterationTotal: Int?
    public let nodes: [RunNode]
    public let currentNode: String?
    public let pulse: String?
    public let heartbeatTtlSec: Int64?
    public let metrics: [String: String]
    public let rhythm: [PulseOutcome]

    enum CodingKeys: String, CodingKey {
        case kind, title, harness, badge, accent, nodes, pulse, metrics, rhythm
        case progressPct = "progress_pct"
        case iterationCurrent = "iteration_current"
        case iterationTotal = "iteration_total"
        case currentNode = "current_node"
        case heartbeatTtlSec = "heartbeat_ttl_sec"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.kind = try c.decodeIfPresent(RunKind.self, forKey: .kind)
        self.title = try c.decodeIfPresent(String.self, forKey: .title)
        self.harness = try c.decodeIfPresent(String.self, forKey: .harness)
        self.badge = try c.decodeIfPresent(String.self, forKey: .badge)
        self.accent = try c.decodeIfPresent(String.self, forKey: .accent)
        self.progressPct = try c.decodeIfPresent(Int.self, forKey: .progressPct)
        self.iterationCurrent = try c.decodeIfPresent(Int.self, forKey: .iterationCurrent)
        self.iterationTotal = try c.decodeIfPresent(Int.self, forKey: .iterationTotal)
        self.nodes = try c.decodeIfPresent([RunNode].self, forKey: .nodes) ?? []
        self.currentNode = try c.decodeIfPresent(String.self, forKey: .currentNode)
        self.pulse = try c.decodeIfPresent(String.self, forKey: .pulse)
        self.heartbeatTtlSec = try c.decodeIfPresent(Int64.self, forKey: .heartbeatTtlSec)
        self.metrics = try c.decodeIfPresent([String: String].self, forKey: .metrics) ?? [:]
        self.rhythm = try c.decodeIfPresent([PulseOutcome].self, forKey: .rhythm) ?? []
    }

    public var effectiveProgressFraction: Double? {
        if let pct = progressPct {
            return Double(max(0, min(100, pct))) / 100.0
        }
        if let cur = iterationCurrent, let tot = iterationTotal, tot > 0 {
            return max(0.0, min(1.0, Double(cur) / Double(tot)))
        }
        if !nodes.isEmpty {
            let doneCount = nodes.filter { $0.state.lowercased() == "done" }.count
            let boost = nodes.contains(where: { $0.state.lowercased() == "active" }) ? 0.45 : 0.0
            return max(0.08, min(1.0, (Double(doneCount) + boost) / Double(nodes.count)))
        }
        return nil
    }

    public var derivedBadge: String? {
        if let b = badge?.trimmingCharacters(in: .whitespacesAndNewlines), !b.isEmpty {
            return String(b.uppercased().prefix(3))
        }
        guard let h = harness?.trimmingCharacters(in: .whitespacesAndNewlines), !h.isEmpty else {
            return nil
        }
        let words = h.split(whereSeparator: { $0 == " " || $0 == "-" || $0 == "_" })
        if words.count >= 2, let a = words[0].first, let b = words[1].first {
            return "\(a)\(b)".uppercased()
        }
        return String(h.prefix(2)).uppercased()
    }
}

public enum AgentSurface: String, Codable, Hashable, Sendable {
    case cli
    case desktop
    case ide
    case unknown

    public var displayName: String {
        switch self {
        case .cli: return "CLI"
        case .desktop: return "Desktop"
        case .ide: return "IDE"
        case .unknown: return "Local"
        }
    }
}

public enum SessionStatus: String, Codable, Hashable, Sendable {
    case running
    case waitingInput = "waiting_input"
    case idle
    case error
    case stale
    case ended

    public var isAttentionRequired: Bool {
        self == .waitingInput || self == .error
    }

    public var isActive: Bool {
        self == .running || self == .waitingInput
    }

    public var badge: String {
        switch self {
        case .running: return "RUN"
        case .waitingInput: return "WAIT"
        case .idle: return "IDLE"
        case .error: return "ERR"
        case .stale: return "STALE"
        case .ended: return "END"
        }
    }

    public var priority: Int {
        switch self {
        case .waitingInput: return 0
        case .error: return 1
        case .running: return 2
        case .idle: return 3
        case .stale: return 4
        case .ended: return 5
        }
    }
}

public enum WaitReason: String, Codable, Hashable, Sendable {
    case permission
    case question
    case unknown
}

public enum ActivityPhase: String, Codable, Hashable, Sendable {
    case planning
    case exploring
    case editing
    case buildingTesting = "building_testing"
    case delegating
    case waitingApproval = "waiting_approval"
    case waitingAnswer = "waiting_answer"
    case error
    case idle
    case stale
    case ended

    public var badge: String {
        switch self {
        case .planning: return "PLAN"
        case .exploring: return "READ"
        case .editing: return "EDIT"
        case .buildingTesting: return "BUILD"
        case .delegating: return "SUB"
        case .waitingApproval, .waitingAnswer: return "WAIT"
        case .error: return "ERR"
        case .idle: return "IDLE"
        case .stale: return "STALE"
        case .ended: return "END"
        }
    }
}

public enum StageStep: Int, CaseIterable, Hashable, Sendable {
    case read = 0
    case edit = 1
    case build = 2
    case done = 3

    public var label: String {
        switch self {
        case .read: return "Read"
        case .edit: return "Edit"
        case .build: return "Build"
        case .done: return "Done"
        }
    }
}

public struct InstrumentFact: Hashable, Sendable {
    public let label: String
    public let value: String
    /// Spoken text for the whole cell when the value needs words (e.g. "+156 −23").
    public let accessibilityLabel: String?

    public init(label: String, value: String, accessibilityLabel: String? = nil) {
        self.label = label
        self.value = value
        self.accessibilityLabel = accessibilityLabel
    }
}

public struct InstrumentStage: Hashable, Sendable {
    public let label: String
    public let state: String

    public init(label: String, state: String) {
        self.label = label
        self.state = state
    }
}

public struct InstrumentTrailItem: Hashable, Sendable {
    public let tag: String
    public let title: String
    public let detail: String?
    public let isAlert: Bool

    public init(tag: String, title: String, detail: String? = nil, isAlert: Bool = false) {
        self.tag = tag
        self.title = title
        self.detail = detail
        self.isAlert = isAlert
    }
}

public struct ActiveTool: Codable, Hashable, Sendable {
    public let toolCallId: String?
    public let name: String
    public let targetSummary: String?
    public let startedAtMs: Int64

    enum CodingKeys: String, CodingKey {
        case toolCallId = "tool_call_id"
        case name
        case targetSummary = "target_summary"
        case startedAtMs = "started_at_ms"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.toolCallId = try c.decodeIfPresent(String.self, forKey: .toolCallId)
        self.name = try c.decode(String.self, forKey: .name)
        self.targetSummary = try c.decodeIfPresent(String.self, forKey: .targetSummary)
        self.startedAtMs = try c.decodeIfPresent(Int64.self, forKey: .startedAtMs) ?? 0
    }
}

public enum GateDecision: String, Codable, Hashable, Sendable {
    case allow
    case deny
    case deferToTerminal = "defer"
}

public enum GatePromptKind: String, Codable, Hashable, Sendable {
    case command
    case fileEdit = "file_edit"
    case planApproval = "plan_approval"
    case question
    case generic
}

public enum GateRiskLevel: String, Codable, Hashable, Sendable {
    case low
    case medium
    case high

    public init(from decoder: Decoder) throws {
        let raw = (try? decoder.singleValueContainer().decode(String.self)) ?? ""
        self = GateRiskLevel(rawValue: raw) ?? .medium
    }

    public var badgeLabel: String {
        switch self {
        case .low: return "LOW RISK"
        case .medium: return "MED RISK"
        case .high: return "HIGH RISK"
        }
    }
}

public struct GateQuestionOption: Codable, Hashable, Identifiable, Sendable {
    public var id: String { label }
    public let label: String
    public let description: String?

    public init(label: String, description: String? = nil) {
        self.label = label
        self.description = description
    }
}

public struct GateQuestionItem: Codable, Hashable, Identifiable, Sendable {
    public var id: String { header ?? question }
    public let header: String?
    public let question: String
    public let multiSelect: Bool
    public let options: [GateQuestionOption]

    enum CodingKeys: String, CodingKey {
        case header, question, options
        case multiSelect = "multi_select"
    }

    public init(
        header: String? = nil,
        question: String,
        multiSelect: Bool = false,
        options: [GateQuestionOption] = []
    ) {
        self.header = header
        self.question = question
        self.multiSelect = multiSelect
        self.options = options
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.header = try c.decodeIfPresent(String.self, forKey: .header)
        self.question = try c.decodeIfPresent(String.self, forKey: .question) ?? ""
        self.multiSelect = try c.decodeIfPresent(Bool.self, forKey: .multiSelect) ?? false
        self.options = try c.decodeIfPresent([GateQuestionOption].self, forKey: .options) ?? []
    }
}

public struct FileLineDelta: Codable, Hashable, Sendable {
    public let added: Int
    public let removed: Int

    public init(added: Int = 0, removed: Int = 0) {
        self.added = added
        self.removed = removed
    }
}

public enum AdvisoryKind: String, Codable, Hashable, Sendable {
    case fileCollision = "file_collision"
    case repoConcurrentEdit = "repo_concurrent_edit"
    case fixLoop = "fix_loop"
    case toolStall = "tool_stall"
    case contextRot = "context_rot"
    case unknown

    public init(from decoder: Decoder) throws {
        let raw = (try? decoder.singleValueContainer().decode(String.self)) ?? ""
        self = AdvisoryKind(rawValue: raw) ?? .unknown
    }
}

public enum AdvisorySeverity: String, Codable, Hashable, Sendable {
    case info
    case warning
    case critical

    public init(from decoder: Decoder) throws {
        let raw = (try? decoder.singleValueContainer().decode(String.self)) ?? ""
        self = AdvisorySeverity(rawValue: raw) ?? .warning
    }
}

public enum ProactiveHandoffSignal: String, Equatable, Sendable {
    case quotaExhausted
    case fixLoop
    case toolStall
    case lowRunway
    case contextRot

    public var isCritical: Bool {
        self == .quotaExhausted || self == .fixLoop
    }

    public var nudgeLabel: String {
        switch self {
        case .quotaExhausted: return "Quota limit reached · Baton Pass handoff"
        case .fixLoop: return "Fix loop detected · Hand off to fresh agent"
        case .toolStall: return "Tool stalled · Hand off to backup agent"
        case .lowRunway: return "Low runway · Hand off to backup agent"
        case .contextRot: return "Context heavy · Hand off with clean brief"
        }
    }
}

public struct SessionAdvisory: Codable, Hashable, Identifiable, Sendable {
    public let id: String
    public let kind: AdvisoryKind
    public let severity: AdvisorySeverity
    public let title: String
    public let detail: String?
    public let relatedSessions: [String]
    public let targetPath: String?
    public let sinceMs: Int64

    enum CodingKeys: String, CodingKey {
        case id, kind, severity, title, detail
        case relatedSessions = "related_sessions"
        case targetPath = "target_path"
        case sinceMs = "since_ms"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.id = try c.decode(String.self, forKey: .id)
        self.kind = try c.decodeIfPresent(AdvisoryKind.self, forKey: .kind) ?? .unknown
        self.severity = try c.decodeIfPresent(AdvisorySeverity.self, forKey: .severity) ?? .warning
        self.title = try c.decodeIfPresent(String.self, forKey: .title) ?? ""
        self.detail = try c.decodeIfPresent(String.self, forKey: .detail)
        self.relatedSessions = try c.decodeIfPresent([String].self, forKey: .relatedSessions) ?? []
        self.targetPath = try c.decodeIfPresent(String.self, forKey: .targetPath)
        self.sinceMs = try c.decodeIfPresent(Int64.self, forKey: .sinceMs) ?? 0
    }
}

public struct HostPowerState: Codable, Hashable, Sendable {
    public let onAc: Bool
    public let batteryPct: Int?
    public let awakeGuardActive: Bool
    public let updatedAtMs: Int64

    enum CodingKeys: String, CodingKey {
        case onAc = "on_ac"
        case batteryPct = "battery_pct"
        case awakeGuardActive = "awake_guard_active"
        case updatedAtMs = "updated_at_ms"
    }

    public init(onAc: Bool, batteryPct: Int?, awakeGuardActive: Bool, updatedAtMs: Int64) {
        self.onAc = onAc
        self.batteryPct = batteryPct
        self.awakeGuardActive = awakeGuardActive
        self.updatedAtMs = updatedAtMs
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.onAc = try c.decodeIfPresent(Bool.self, forKey: .onAc) ?? false
        self.batteryPct = try c.decodeIfPresent(Int.self, forKey: .batteryPct)
        self.awakeGuardActive = try c.decodeIfPresent(Bool.self, forKey: .awakeGuardActive) ?? false
        self.updatedAtMs = try c.decodeIfPresent(Int64.self, forKey: .updatedAtMs) ?? 0
    }
}

public struct LocalTeleportHints: Codable, Hashable, Sendable {
    public let sessionKey: String
    public let agent: AgentKind
    public let surface: AgentSurface
    public let projectRoot: String?
    public let cwd: String?
    public let termProgram: String?
    public let tmuxPane: String?
    public let tmuxSocket: String?
    public let itermSessionId: String?
    public let termSessionId: String?
    public let kittyWindowId: String?
    public let weztermPane: String?
    public let zellijSession: String?
    public let updatedAtMs: Int64

    enum CodingKeys: String, CodingKey {
        case sessionKey = "session_key"
        case agent, surface, cwd
        case projectRoot = "project_root"
        case termProgram = "term_program"
        case tmuxPane = "tmux_pane"
        case tmuxSocket = "tmux_socket"
        case itermSessionId = "iterm_session_id"
        case termSessionId = "term_session_id"
        case kittyWindowId = "kitty_window_id"
        case weztermPane = "wezterm_pane"
        case zellijSession = "zellij_session"
        case updatedAtMs = "updated_at_ms"
    }
}

public struct PendingGateInfo: Codable, Hashable, Sendable {
    public let gateId: String
    public let payloadDigest: String
    public let toolName: String
    public let commandPreview: String
    public let expiresAtMs: Int64
    public let remoteAllowed: Bool
    public let kind: GatePromptKind
    public let targetPath: String?
    public let diffPreview: String?
    public let planPreview: String?
    public let linesAdded: Int?
    public let linesRemoved: Int?
    public let riskLevel: GateRiskLevel
    public let riskReasons: [String]
    public let sessionRuleSuggestion: String?
    public let questions: [GateQuestionItem]
    /// Latest deadline "More time" can reach. Present only for lease-capable gates (Claude Code on
    /// a daemon that supports `/v1/gate/extend`); absent on older daemons and other agents.
    public let maxExpiresAtMs: Int64?

    enum CodingKeys: String, CodingKey {
        case gateId = "gate_id"
        case payloadDigest = "payload_digest"
        case toolName = "tool_name"
        case commandPreview = "command_preview"
        case expiresAtMs = "expires_at_ms"
        case remoteAllowed = "remote_allowed"
        case kind
        case targetPath = "target_path"
        case diffPreview = "diff_preview"
        case planPreview = "plan_preview"
        case linesAdded = "lines_added"
        case linesRemoved = "lines_removed"
        case riskLevel = "risk_level"
        case riskReasons = "risk_reasons"
        case sessionRuleSuggestion = "session_rule_suggestion"
        case questions
        case maxExpiresAtMs = "max_expires_at_ms"
    }

    public init(
        gateId: String,
        payloadDigest: String,
        toolName: String,
        commandPreview: String,
        expiresAtMs: Int64,
        remoteAllowed: Bool = false,
        kind: GatePromptKind = .command,
        targetPath: String? = nil,
        diffPreview: String? = nil,
        planPreview: String? = nil,
        linesAdded: Int? = nil,
        linesRemoved: Int? = nil,
        riskLevel: GateRiskLevel = .medium,
        riskReasons: [String] = [],
        sessionRuleSuggestion: String? = nil,
        questions: [GateQuestionItem] = [],
        maxExpiresAtMs: Int64? = nil
    ) {
        self.gateId = gateId
        self.payloadDigest = payloadDigest
        self.toolName = toolName
        self.commandPreview = commandPreview
        self.expiresAtMs = expiresAtMs
        self.remoteAllowed = remoteAllowed
        self.kind = kind
        self.targetPath = targetPath
        self.diffPreview = diffPreview
        self.planPreview = planPreview
        self.linesAdded = linesAdded
        self.linesRemoved = linesRemoved
        self.riskLevel = riskLevel
        self.riskReasons = riskReasons
        self.sessionRuleSuggestion = sessionRuleSuggestion
        self.questions = questions
        self.maxExpiresAtMs = maxExpiresAtMs
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.gateId = try c.decode(String.self, forKey: .gateId)
        self.payloadDigest = try c.decode(String.self, forKey: .payloadDigest)
        self.toolName = try c.decodeIfPresent(String.self, forKey: .toolName) ?? "Tool"
        self.commandPreview = try c.decodeIfPresent(String.self, forKey: .commandPreview) ?? ""
        self.expiresAtMs = try c.decodeIfPresent(Int64.self, forKey: .expiresAtMs) ?? 0
        self.remoteAllowed = try c.decodeIfPresent(Bool.self, forKey: .remoteAllowed) ?? false
        self.kind = (try? c.decodeIfPresent(GatePromptKind.self, forKey: .kind)) ?? .command
        self.targetPath = try c.decodeIfPresent(String.self, forKey: .targetPath)
        self.diffPreview = try c.decodeIfPresent(String.self, forKey: .diffPreview)
        self.planPreview = try c.decodeIfPresent(String.self, forKey: .planPreview)
        self.linesAdded = try c.decodeIfPresent(Int.self, forKey: .linesAdded)
        self.linesRemoved = try c.decodeIfPresent(Int.self, forKey: .linesRemoved)
        self.riskLevel = (try? c.decodeIfPresent(GateRiskLevel.self, forKey: .riskLevel)) ?? .medium
        self.riskReasons = try c.decodeIfPresent([String].self, forKey: .riskReasons) ?? []
        self.sessionRuleSuggestion = try c.decodeIfPresent(String.self, forKey: .sessionRuleSuggestion)
        self.questions = try c.decodeIfPresent([GateQuestionItem].self, forKey: .questions) ?? []
        self.maxExpiresAtMs = try? c.decodeIfPresent(Int64.self, forKey: .maxExpiresAtMs)
    }

    /// True while "More time" can still move the deadline (the lease is below its cap).
    public var isExtendable: Bool {
        guard let cap = maxExpiresAtMs else { return false }
        return cap > expiresAtMs
    }

    /// Whole seconds left in the window, never negative.
    public func remainingSeconds(nowMs: Int64) -> Int64 {
        gateRemainingSeconds(expiresAtMs: expiresAtMs, nowMs: nowMs)
    }

    /// Visible countdown, e.g. "2:54 left".
    public func countdownLabel(nowMs: Int64) -> String {
        formatGateCountdown(expiresAtMs: expiresAtMs, nowMs: nowMs)
    }

    /// Spoken countdown, e.g. "Expires in 2 minutes 54 seconds".
    public func countdownAccessibilityLabel(nowMs: Int64) -> String {
        formatGateCountdownAccessibility(expiresAtMs: expiresAtMs, nowMs: nowMs)
    }

    public var contextualSteerChips: [String] {
        switch kind {
        case .command:
            return [
                "Run read-only first",
                "Run tests first",
                "Don't push or reset git",
                "Explain command first",
            ]
        case .fileEdit:
            return [
                "Keep changes narrow",
                "Explain plan first",
                "Don't touch unrelated files",
                "Add tests alongside",
            ]
        case .planApproval:
            return [
                "Simplify the plan",
                "Split into smaller steps",
                "Avoid breaking API changes",
                "Focus on core fix only",
            ]
        case .question, .generic:
            return [
                "Explain tradeoffs first",
                "Take safest approach",
                "Pause and summarize",
            ]
        }
    }
}

public struct GateConfig: Codable, Hashable, Sendable {
    public let enabled: Bool
    public let allowLocalMac: Bool
    public let allowRemoteLan: Bool
    public let allowRemoteRelay: Bool
    public let timeoutSec: Int
    public let approvedDeviceIds: [String]
    public let enabledAgents: [AgentKind]

    enum CodingKeys: String, CodingKey {
        case enabled
        case allowLocalMac = "allow_local_mac"
        case allowRemoteLan = "allow_remote_lan"
        case allowRemoteRelay = "allow_remote_relay"
        case timeoutSec = "timeout_sec"
        case approvedDeviceIds = "approved_device_ids"
        case enabledAgents = "enabled_agents"
    }

    public init(
        enabled: Bool = false,
        allowLocalMac: Bool = false,
        allowRemoteLan: Bool = false,
        allowRemoteRelay: Bool = false,
        timeoutSec: Int = 60,
        approvedDeviceIds: [String] = [],
        enabledAgents: [AgentKind] = [.claude]
    ) {
        self.enabled = enabled
        self.allowLocalMac = allowLocalMac
        self.allowRemoteLan = allowRemoteLan
        self.allowRemoteRelay = allowRemoteRelay
        self.timeoutSec = timeoutSec
        self.approvedDeviceIds = approvedDeviceIds
        self.enabledAgents = enabledAgents
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.enabled = try c.decodeIfPresent(Bool.self, forKey: .enabled) ?? false
        self.allowLocalMac = try c.decodeIfPresent(Bool.self, forKey: .allowLocalMac) ?? false
        self.allowRemoteLan = try c.decodeIfPresent(Bool.self, forKey: .allowRemoteLan) ?? false
        self.allowRemoteRelay = try c.decodeIfPresent(Bool.self, forKey: .allowRemoteRelay) ?? false
        self.timeoutSec = try c.decodeIfPresent(Int.self, forKey: .timeoutSec) ?? 60
        self.approvedDeviceIds = try c.decodeIfPresent([String].self, forKey: .approvedDeviceIds) ?? []
        self.enabledAgents = try c.decodeIfPresent([AgentKind].self, forKey: .enabledAgents) ?? [.claude]
    }

    /// Agents Herdall never gates, mirroring the daemon's `gate::is_passive_only_agent`:
    /// Antigravity and Cline answer approvals in their own app, and Herdall only watches them.
    public static func isPassiveOnlyAgent(_ agent: AgentKind) -> Bool {
        agent == .antigravity || agent == .cline
    }

    /// Agents the settings offer as gate toggles, in display order.
    public static let gateCapableAgents: [AgentKind] = [.claude, .codex, .opencode, .gemini, .grok]

    /// `enabledAgents` without passive-only agents (an older daemon may still report them).
    public var activeGateAgents: [AgentKind] {
        enabledAgents.filter { !Self.isPassiveOnlyAgent($0) }
    }
}

public struct GateDecideResponse: Codable, Hashable, Sendable {
    public let ok: Bool
    public let decision: GateDecision
}

/// Response of `POST /v1/gate/extend` (and of the relay `gate_extend_res` op).
public struct GateExtendResponse: Codable, Hashable, Sendable {
    public let ok: Bool
    public let expiresAtMs: Int64
    public let maxExpiresAtMs: Int64?

    enum CodingKeys: String, CodingKey {
        case ok
        case expiresAtMs = "expires_at_ms"
        case maxExpiresAtMs = "max_expires_at_ms"
    }

    public init(ok: Bool, expiresAtMs: Int64, maxExpiresAtMs: Int64? = nil) {
        self.ok = ok
        self.expiresAtMs = expiresAtMs
        self.maxExpiresAtMs = maxExpiresAtMs
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.ok = try c.decodeIfPresent(Bool.self, forKey: .ok) ?? false
        self.expiresAtMs = try c.decodeIfPresent(Int64.self, forKey: .expiresAtMs) ?? 0
        self.maxExpiresAtMs = try c.decodeIfPresent(Int64.self, forKey: .maxExpiresAtMs)
    }
}

// MARK: - Approval flow: gate fallback, approval posture, quota auto-resume

/// How long clients show a `lastGateFallback` banner after `atMs`.
public let gateFallbackVisibleMs: Int64 = 10 * 60_000

/// How long clients show a `quotaAutoResume` line after `atMs` (daemon `QUOTA_AUTO_RESUME_VISIBLE_MS`).
public let quotaAutoResumeVisibleMs: Int64 = 30 * 60_000

/// Line shown in the gate area when the session's approvals cannot reach the phone.
public let remoteApprovalsOffLine = "Remote approvals are off for this session."

/// Host names the daemon or pairing use when the real name is unknown.
private let hostNamePlaceholders: Set<String> = ["herdall host", "this mac"]

/// Why the session's last remote approval ended without a remote decision. Decodes leniently: an
/// unknown wire value maps to `.unknown` and never throws.
public enum GateFallbackReason: String, Codable, Hashable, Sendable {
    case timeout
    case answeredOnHost = "answered_on_host"
    case shutdown
    case unknown

    public init(from decoder: Decoder) throws {
        let raw = (try? decoder.singleValueContainer().decode(String.self)) ?? ""
        self = GateFallbackReason(rawValue: raw) ?? .unknown
    }
}

/// Why the session's last remote approval fell back to the computer.
public struct GateFallbackInfo: Codable, Hashable, Sendable {
    public let gateId: String
    public let reason: GateFallbackReason
    public let atMs: Int64

    enum CodingKeys: String, CodingKey {
        case gateId = "gate_id"
        case reason
        case atMs = "at_ms"
    }

    public init(gateId: String, reason: GateFallbackReason, atMs: Int64) {
        self.gateId = gateId
        self.reason = reason
        self.atMs = atMs
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.gateId = (try? c.decodeIfPresent(String.self, forKey: .gateId)) ?? ""
        self.reason = (try? c.decodeIfPresent(GateFallbackReason.self, forKey: .reason)) ?? .unknown
        self.atMs = (try? c.decodeIfPresent(Int64.self, forKey: .atMs)) ?? 0
    }
}

/// Whether a session's tool approvals can reach the phone. Decodes leniently like `AdvisoryKind`.
public enum ApprovalPostureKind: String, Codable, Hashable, Sendable {
    case gated
    case editsAuto = "edits_auto"
    case planOnly = "plan_only"
    case ungated
    case unknown

    public init(from decoder: Decoder) throws {
        let raw = (try? decoder.singleValueContainer().decode(String.self)) ?? ""
        self = ApprovalPostureKind(rawValue: raw) ?? .unknown
    }
}

/// The agent's own permission mode, as the daemon reports it for a session.
public struct ApprovalPosture: Codable, Hashable, Sendable {
    public let posture: ApprovalPostureKind
    public let label: String

    public init(posture: ApprovalPostureKind, label: String) {
        self.posture = posture
        self.label = label
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.posture = (try? c.decodeIfPresent(ApprovalPostureKind.self, forKey: .posture)) ?? .unknown
        self.label = (try? c.decodeIfPresent(String.self, forKey: .label)) ?? ""
    }
}

/// State of the last usage-limit auto-resume notice. Decodes leniently like `AdvisoryKind`.
public enum QuotaAutoResumeState: String, Codable, Hashable, Sendable {
    case fired
    case stale
    case disabled
    case unknown

    public init(from decoder: Decoder) throws {
        let raw = (try? decoder.singleValueContainer().decode(String.self)) ?? ""
        self = QuotaAutoResumeState(rawValue: raw) ?? .unknown
    }
}

/// The last usage-limit auto-resume notice the agent reported for a session.
public struct QuotaAutoResumeInfo: Codable, Hashable, Sendable {
    public let state: QuotaAutoResumeState
    public let message: String?
    public let atMs: Int64

    enum CodingKeys: String, CodingKey {
        case state, message
        case atMs = "at_ms"
    }

    public init(state: QuotaAutoResumeState, message: String? = nil, atMs: Int64) {
        self.state = state
        self.message = message
        self.atMs = atMs
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.state = (try? c.decodeIfPresent(QuotaAutoResumeState.self, forKey: .state)) ?? .unknown
        self.message = try? c.decodeIfPresent(String.self, forKey: .message)
        self.atMs = (try? c.decodeIfPresent(Int64.self, forKey: .atMs)) ?? 0
    }
}

/// Active RAM-only low-risk session allow rule for audit and 1-tap revoke (Phase 4 D3).
public struct ActiveAllowRuleInfo: Codable, Hashable, Sendable {
    public let toolKind: String
    public let pattern: String
    public let expiresAtMs: Int64
    public let createdBy: String?

    enum CodingKeys: String, CodingKey {
        case toolKind = "tool_kind"
        case pattern
        case expiresAtMs = "expires_at_ms"
        case createdBy = "created_by"
    }

    public init(toolKind: String = "tool", pattern: String, expiresAtMs: Int64, createdBy: String? = nil) {
        self.toolKind = toolKind
        self.pattern = pattern
        self.expiresAtMs = expiresAtMs
        self.createdBy = createdBy
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.toolKind = (try? c.decodeIfPresent(String.self, forKey: .toolKind)) ?? "tool"
        self.pattern = (try? c.decodeIfPresent(String.self, forKey: .pattern)) ?? ""
        self.expiresAtMs = (try? c.decodeIfPresent(Int64.self, forKey: .expiresAtMs)) ?? 0
        self.createdBy = try? c.decodeIfPresent(String.self, forKey: .createdBy)
    }
}

/// Whole seconds left until `expiresAtMs`, never negative.
public func gateRemainingSeconds(expiresAtMs: Int64, nowMs: Int64) -> Int64 {
    max(0, (expiresAtMs - nowMs) / 1000)
}

/// Visible gate countdown, e.g. "2:54 left". Separate from `MacFormatting.countdown`, which
/// pairing uses and whose format must not change.
public func formatGateCountdown(expiresAtMs: Int64, nowMs: Int64) -> String {
    let rem = gateRemainingSeconds(expiresAtMs: expiresAtMs, nowMs: nowMs)
    return String(format: "%lld:%02lld left", rem / 60, rem % 60)
}

/// Spoken gate countdown, e.g. "Expires in 2 minutes 54 seconds".
public func formatGateCountdownAccessibility(expiresAtMs: Int64, nowMs: Int64) -> String {
    let rem = gateRemainingSeconds(expiresAtMs: expiresAtMs, nowMs: nowMs)
    let mins = rem / 60
    let secs = rem % 60
    var parts: [String] = []
    if mins > 0 { parts.append(mins == 1 ? "1 minute" : "\(mins) minutes") }
    if secs > 0 || mins == 0 { parts.append(secs == 1 ? "1 second" : "\(secs) seconds") }
    return "Expires in \(parts.joined(separator: " "))"
}

public enum HerdallLocale: Sendable, Equatable {
    case en
    case tr

    public static func fromLanguageTag(_ tag: String?) -> HerdallLocale {
        let clean = tag?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() ?? ""
        return (clean == "tr" || clean.hasPrefix("tr-") || clean.hasPrefix("tr_")) ? .tr : .en
    }
}

/// The paired host's name for approval copy ("Decide on {name}"), or "your computer" when every
/// candidate is blank or a placeholder ("Herdall Host", "This Mac").
public func hostDisplayName(
    _ pairedHostName: String?,
    _ missionHostName: String? = nil,
    locale: HerdallLocale = .en
) -> String {
    for candidate in [pairedHostName, missionHostName] {
        guard let name = candidate?.trimmingCharacters(in: .whitespacesAndNewlines), !name.isEmpty else {
            continue
        }
        if hostNamePlaceholders.contains(name.lowercased()) { continue }
        return name
    }
    return locale == .tr ? "bilgisayarın" : "your computer"
}

/// Short label for the "decide at the computer" (`deferToTerminal`) action. "Decide on Mac" only
/// when the host platform is known to be macOS. No host platform field exists on the wire yet, so
/// callers pass nothing and get "Decide on computer".
public func deferActionLabel(hostPlatform: String? = nil, locale: HerdallLocale = .en) -> String {
    let platform = hostPlatform?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    let isMacOs = platform == "macos"
    switch locale {
    case .en: return isMacOs ? "Decide on Mac" : "Decide on computer"
    case .tr: return isMacOs ? "Mac'te cevapla" : "Bilgisayarda cevapla"
    }
}

/// Accessibility label for the defer action, with the full host name.
public func deferActionAccessibilityLabel(hostName: String?, locale: HerdallLocale = .en) -> String {
    let host = hostDisplayName(hostName, locale: locale)
    switch locale {
    case .en: return "Decide on \(host)"
    case .tr: return "\(host) üzerinde cevapla"
    }
}

/// Text shown in place of the gate buttons once the countdown hits 0 with the gate still open.
public func gateWaitingForHostLabel(hostName: String?, locale: HerdallLocale = .en) -> String {
    let host = hostDisplayName(hostName, locale: locale)
    switch locale {
    case .en: return "Waiting for \(host)\u{2026}"
    case .tr: return "\(host) bekleniyor\u{2026}"
    }
}

/// One-line pre-expiry explanation shown inside the approval card before the countdown reaches 0.
public func gateTimeoutHint(hostName: String?, locale: HerdallLocale = .en) -> String {
    let host = hostDisplayName(hostName, locale: locale)
    let defaultName = locale == .tr ? "bilgisayarın" : "your computer"
    switch locale {
    case .en:
        return "When time runs out, approval moves to \(host); the agent waits."
    case .tr:
        if host == defaultName {
            return "Süre dolarsa onay bilgisayarına geçer; ajan bekler."
        }
        return "Süre dolarsa onay \(host) üzerine geçer; ajan bekler."
    }
}

/// Human-readable label for `WaitReason` (never leaks raw enum names like "UNKNOWN").
public func waitingReasonLabel(_ reason: WaitReason, locale: HerdallLocale = .en) -> String {
    switch locale {
    case .en:
        switch reason {
        case .permission: return "Waiting for your approval"
        case .question: return "Waiting for your answer"
        case .unknown: return "Waiting for you"
        }
    case .tr:
        switch reason {
        case .permission: return "Onayını bekliyor"
        case .question: return "Cevabını bekliyor"
        case .unknown: return "Seni bekliyor"
        }
    }
}

public enum SteeringMode: String, Codable, Hashable, Sendable {
    case whisper
    case turnEnd = "turn_end"
}

public struct SteeringConfig: Codable, Hashable, Sendable {
    public let enabled: Bool
    public let allowLocalMac: Bool
    public let allowRemoteLan: Bool
    public let allowRemoteRelay: Bool
    public let approvedDeviceIds: [String]
    public let allowSigintFallback: Bool

    enum CodingKeys: String, CodingKey {
        case enabled
        case allowLocalMac = "allow_local_mac"
        case allowRemoteLan = "allow_remote_lan"
        case allowRemoteRelay = "allow_remote_relay"
        case approvedDeviceIds = "approved_device_ids"
        case allowSigintFallback = "allow_sigint_fallback"
    }

    public init(
        enabled: Bool = false,
        allowLocalMac: Bool = false,
        allowRemoteLan: Bool = false,
        allowRemoteRelay: Bool = false,
        approvedDeviceIds: [String] = [],
        allowSigintFallback: Bool = false
    ) {
        self.enabled = enabled
        self.allowLocalMac = allowLocalMac
        self.allowRemoteLan = allowRemoteLan
        self.allowRemoteRelay = allowRemoteRelay
        self.approvedDeviceIds = approvedDeviceIds
        self.allowSigintFallback = allowSigintFallback
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.enabled = try c.decodeIfPresent(Bool.self, forKey: .enabled) ?? false
        self.allowLocalMac = try c.decodeIfPresent(Bool.self, forKey: .allowLocalMac) ?? false
        self.allowRemoteLan = try c.decodeIfPresent(Bool.self, forKey: .allowRemoteLan) ?? false
        self.allowRemoteRelay = try c.decodeIfPresent(Bool.self, forKey: .allowRemoteRelay) ?? false
        self.approvedDeviceIds = try c.decodeIfPresent([String].self, forKey: .approvedDeviceIds) ?? []
        self.allowSigintFallback = try c.decodeIfPresent(Bool.self, forKey: .allowSigintFallback) ?? false
    }
}

public struct SteeringOpResponse: Codable, Hashable, Sendable {
    public let ok: Bool
    public let sessionKey: String
    public let noteId: String?
    public let pendingSteeringCount: Int
    public let brakePending: Bool

    enum CodingKeys: String, CodingKey {
        case ok
        case sessionKey = "session_key"
        case noteId = "note_id"
        case pendingSteeringCount = "pending_steering_count"
        case brakePending = "brake_pending"
    }
}

public struct CatchUpDigest: Codable, Hashable, Sendable {
    public let sinceMs: Int64
    public let generatedAtMs: Int64
    public let completedTurns: Int
    public let filesTouchedCount: Int
    public let waitingCount: Int
    public let errorCount: Int
    public let quotaExhaustedCount: Int
    public let highlights: [String]

    enum CodingKeys: String, CodingKey {
        case sinceMs = "since_ms"
        case generatedAtMs = "generated_at_ms"
        case completedTurns = "completed_turns"
        case filesTouchedCount = "files_touched_count"
        case waitingCount = "waiting_count"
        case errorCount = "error_count"
        case quotaExhaustedCount = "quota_exhausted_count"
        case highlights
    }

    public var hasNoteworthyActivity: Bool {
        completedTurns > 0 || waitingCount > 0 || errorCount > 0 || filesTouchedCount > 0
    }
}

public struct HandoffConfig: Codable, Hashable, Sendable {
    public let allowRemotePlanHandoff: Bool
    public let allowRemoteIdleReply: Bool
    public let allowedRepoRoots: [String]
    public let approvedDeviceIds: [String]

    enum CodingKeys: String, CodingKey {
        case allowRemotePlanHandoff = "allow_remote_plan_handoff"
        case allowRemoteIdleReply = "allow_remote_idle_reply"
        case allowedRepoRoots = "allowed_repo_roots"
        case approvedDeviceIds = "approved_device_ids"
    }

    public init(
        allowRemotePlanHandoff: Bool = false,
        allowRemoteIdleReply: Bool = false,
        allowedRepoRoots: [String] = [],
        approvedDeviceIds: [String] = []
    ) {
        self.allowRemotePlanHandoff = allowRemotePlanHandoff
        self.allowRemoteIdleReply = allowRemoteIdleReply
        self.allowedRepoRoots = allowedRepoRoots
        self.approvedDeviceIds = approvedDeviceIds
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.allowRemotePlanHandoff = try c.decodeIfPresent(Bool.self, forKey: .allowRemotePlanHandoff) ?? false
        self.allowRemoteIdleReply = try c.decodeIfPresent(Bool.self, forKey: .allowRemoteIdleReply) ?? false
        self.allowedRepoRoots = try c.decodeIfPresent([String].self, forKey: .allowedRepoRoots) ?? []
        self.approvedDeviceIds = try c.decodeIfPresent([String].self, forKey: .approvedDeviceIds) ?? []
    }
}

public struct FilePreviewConfig: Codable, Equatable, Hashable, Sendable {
    public var mode: String
    public var allowRemote: Bool

    enum CodingKeys: String, CodingKey {
        case mode
        case allowRemote = "allow_remote"
    }

    public init(mode: String = "off", allowRemote: Bool = false) {
        self.mode = mode
        self.allowRemote = allowRemote
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.mode = try c.decodeIfPresent(String.self, forKey: .mode) ?? "off"
        self.allowRemote = try c.decodeIfPresent(Bool.self, forKey: .allowRemote) ?? false
    }
}

public struct HealthResponse: Codable, Equatable, Sendable {
    public let ok: Bool
    public let version: String
    public let daemonEpoch: String
    public let uptimeSec: Int
    public let activeSessions: Int
    public let sseClients: Int
    public let gateEnabled: Bool
    public let canApprove: Bool
    public let steeringEnabled: Bool
    public let canSteer: Bool
    public let inboxEnabled: Bool
    public let remoteHandoffEnabled: Bool
    public let remoteIdleReplyEnabled: Bool
    public let filePreviewMode: String?
    public let filePreviewRemoteEnabled: Bool?

    enum CodingKeys: String, CodingKey {
        case ok, version
        case daemonEpoch = "daemon_epoch"
        case uptimeSec = "uptime_sec"
        case activeSessions = "active_sessions"
        case sseClients = "sse_clients"
        case gateEnabled = "gate_enabled"
        case canApprove = "can_approve"
        case steeringEnabled = "steering_enabled"
        case canSteer = "can_steer"
        case inboxEnabled = "inbox_enabled"
        case remoteHandoffEnabled = "remote_handoff_enabled"
        case remoteIdleReplyEnabled = "remote_idle_reply_enabled"
        case filePreviewMode = "file_preview_mode"
        case filePreviewRemoteEnabled = "file_preview_remote_enabled"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.ok = try c.decode(Bool.self, forKey: .ok)
        self.version = try c.decode(String.self, forKey: .version)
        self.daemonEpoch = try c.decode(String.self, forKey: .daemonEpoch)
        self.uptimeSec = try c.decodeIfPresent(Int.self, forKey: .uptimeSec) ?? 0
        self.activeSessions = try c.decodeIfPresent(Int.self, forKey: .activeSessions) ?? 0
        self.sseClients = try c.decodeIfPresent(Int.self, forKey: .sseClients) ?? 0
        self.gateEnabled = try c.decodeIfPresent(Bool.self, forKey: .gateEnabled) ?? false
        self.canApprove = try c.decodeIfPresent(Bool.self, forKey: .canApprove) ?? false
        self.steeringEnabled = try c.decodeIfPresent(Bool.self, forKey: .steeringEnabled) ?? false
        self.canSteer = try c.decodeIfPresent(Bool.self, forKey: .canSteer) ?? false
        self.inboxEnabled = try c.decodeIfPresent(Bool.self, forKey: .inboxEnabled) ?? false
        self.remoteHandoffEnabled = try c.decodeIfPresent(Bool.self, forKey: .remoteHandoffEnabled) ?? false
        self.remoteIdleReplyEnabled = try c.decodeIfPresent(Bool.self, forKey: .remoteIdleReplyEnabled) ?? false
        self.filePreviewMode = try c.decodeIfPresent(String.self, forKey: .filePreviewMode)
        self.filePreviewRemoteEnabled = try c.decodeIfPresent(Bool.self, forKey: .filePreviewRemoteEnabled)
    }
}

public struct HandoffLaunchResponse: Codable, Hashable, Sendable {
    public let ok: Bool
    public let targetAgent: AgentKind
    public let launched: String
    public let briefPath: String

    enum CodingKeys: String, CodingKey {
        case ok, launched
        case targetAgent = "target_agent"
        case briefPath = "brief_path"
    }
}

public struct WaitingState: Codable, Hashable, Sendable {
    public let reason: WaitReason
    public let messagePreview: String?
    public let toolName: String?
    public let targetSummary: String?
    public let sinceMs: Int64
    public let gate: PendingGateInfo?
    public let questions: [GateQuestionItem]
    public let escalatedFromSubagentId: String?

    enum CodingKeys: String, CodingKey {
        case reason
        case messagePreview = "message_preview"
        case toolName = "tool_name"
        case targetSummary = "target_summary"
        case sinceMs = "since_ms"
        case gate
        case questions
        case escalatedFromSubagentId = "escalated_from_subagent_id"
    }

    public init(
        reason: WaitReason = .unknown,
        messagePreview: String? = nil,
        toolName: String? = nil,
        targetSummary: String? = nil,
        sinceMs: Int64 = 0,
        gate: PendingGateInfo? = nil,
        questions: [GateQuestionItem] = [],
        escalatedFromSubagentId: String? = nil
    ) {
        self.reason = reason
        self.messagePreview = messagePreview
        self.toolName = toolName
        self.targetSummary = targetSummary
        self.sinceMs = sinceMs
        self.gate = gate
        self.questions = questions
        self.escalatedFromSubagentId = escalatedFromSubagentId
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.reason = try c.decodeIfPresent(WaitReason.self, forKey: .reason) ?? .unknown
        self.messagePreview = try c.decodeIfPresent(String.self, forKey: .messagePreview)
        self.toolName = try c.decodeIfPresent(String.self, forKey: .toolName)
        self.targetSummary = try c.decodeIfPresent(String.self, forKey: .targetSummary)
        self.sinceMs = try c.decodeIfPresent(Int64.self, forKey: .sinceMs) ?? 0
        self.gate = try c.decodeIfPresent(PendingGateInfo.self, forKey: .gate)
        self.questions = try c.decodeIfPresent([GateQuestionItem].self, forKey: .questions) ?? []
        self.escalatedFromSubagentId = try c.decodeIfPresent(String.self, forKey: .escalatedFromSubagentId)
    }

    public var passiveApprovalToolBadge: String? {
        guard let trimmed = toolName?.trimmingCharacters(in: .whitespacesAndNewlines),
              !trimmed.isEmpty else { return nil }
        return trimmed.uppercased()
    }

    public var passiveApprovalCodePreview: String? {
        guard let trimmed = targetSummary?.trimmingCharacters(in: .whitespacesAndNewlines),
              !trimmed.isEmpty else { return nil }
        return trimmed
    }

    public var passiveApprovalCaption: String? {
        guard let trimmed = messagePreview?.trimmingCharacters(in: .whitespacesAndNewlines),
              !trimmed.isEmpty,
              trimmed != passiveApprovalCodePreview else { return nil }
        return trimmed
    }

    public var hasPassiveApprovalDetail: Bool {
        gate == nil &&
            questions.isEmpty &&
            reason == .permission &&
            (passiveApprovalToolBadge != nil ||
                passiveApprovalCodePreview != nil ||
                passiveApprovalCaption != nil)
    }
}

public enum SubagentStatus: String, Codable, Hashable, Sendable {
    case running
    case waiting
    case done
    case error
}

public func formatSubagentDuration(startMs: Int64, endMs: Int64) -> String {
    guard startMs > 0 else { return "" }
    let totalSec = max(0, (endMs - startMs) / 1000)
    if totalSec < 60 {
        return "\(totalSec)s"
    }
    let totalMin = totalSec / 60
    let remSec = totalSec % 60
    if totalMin < 60 {
        return remSec == 0 ? "\(totalMin)m" : "\(totalMin)m \(remSec)s"
    }
    let hours = totalMin / 60
    let remMin = totalMin % 60
    return remMin == 0 ? "\(hours)h" : "\(hours)h \(remMin)m"
}

public struct ActiveSubagent: Codable, Hashable, Sendable {
    public let id: String?
    public let label: String?
    public let startedAtMs: Int64
    public let status: SubagentStatus
    public let activity: String?
    public let updatedAtMs: Int64?

    enum CodingKeys: String, CodingKey {
        case id
        case label
        case startedAtMs = "started_at_ms"
        case status
        case activity
        case updatedAtMs = "updated_at_ms"
    }

    public init(
        id: String? = nil,
        label: String? = nil,
        startedAtMs: Int64,
        status: SubagentStatus = .running,
        activity: String? = nil,
        updatedAtMs: Int64? = nil
    ) {
        self.id = id
        self.label = label
        self.startedAtMs = startedAtMs
        self.status = status
        self.activity = activity
        self.updatedAtMs = updatedAtMs
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.id = try c.decodeIfPresent(String.self, forKey: .id)
        self.label = try c.decodeIfPresent(String.self, forKey: .label)
        self.startedAtMs = try c.decodeIfPresent(Int64.self, forKey: .startedAtMs) ?? 0
        self.status = (try? c.decodeIfPresent(SubagentStatus.self, forKey: .status)) ?? .running
        self.activity = try c.decodeIfPresent(String.self, forKey: .activity)
        self.updatedAtMs = try c.decodeIfPresent(Int64.self, forKey: .updatedAtMs)
    }

    public var isActive: Bool {
        status == .running || status == .waiting
    }

    public var displayLabel: String {
        let trimmed = label?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return trimmed.isEmpty ? "Subagent" : trimmed
    }

    public var cleanActivity: String? {
        let trimmed = activity?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return trimmed.isEmpty ? nil : trimmed
    }

    public func stableId(index: Int) -> String {
        let trimmed = id?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return trimmed.isEmpty ? "idx-\(index)-\(startedAtMs)" : trimmed
    }

    public func formattedDuration(nowMs: Int64) -> String {
        let endMs = isActive ? nowMs : (updatedAtMs ?? startedAtMs)
        return formatSubagentDuration(startMs: startedAtMs, endMs: endMs)
    }
}

public struct SessionDigestStats: Codable, Hashable, Sendable {
    public let reads: Int
    public let edits: Int
    public let commands: Int
    public let filesEdited: Int

    enum CodingKeys: String, CodingKey {
        case reads, edits, commands
        case filesEdited = "files_edited"
    }

    public init(reads: Int = 0, edits: Int = 0, commands: Int = 0, filesEdited: Int = 0) {
        self.reads = reads
        self.edits = edits
        self.commands = commands
        self.filesEdited = filesEdited
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.reads = try c.decodeIfPresent(Int.self, forKey: .reads) ?? 0
        self.edits = try c.decodeIfPresent(Int.self, forKey: .edits) ?? 0
        self.commands = try c.decodeIfPresent(Int.self, forKey: .commands) ?? 0
        self.filesEdited = try c.decodeIfPresent(Int.self, forKey: .filesEdited) ?? 0
    }
}

public struct SessionDigest: Codable, Hashable, Sendable {
    public let phase: ActivityPhase
    public let headline: String
    public let goal: String?
    public let detail: String?
    public let stats: SessionDigestStats

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.phase = try c.decode(ActivityPhase.self, forKey: .phase)
        self.headline = try c.decodeIfPresent(String.self, forKey: .headline) ?? ""
        self.goal = try c.decodeIfPresent(String.self, forKey: .goal)
        self.detail = try c.decodeIfPresent(String.self, forKey: .detail)
        self.stats = try c.decodeIfPresent(SessionDigestStats.self, forKey: .stats) ?? SessionDigestStats()
    }
}

public struct Milestone: Codable, Hashable, Identifiable, Sendable {
    public let id: String
    public let phase: ActivityPhase
    public let title: String
    public let detail: String?
    public let count: Int
    public let startedAtMs: Int64
    public let endedAtMs: Int64
    public let ok: Bool

    enum CodingKeys: String, CodingKey {
        case id, phase, title, detail, count, ok
        case startedAtMs = "started_at_ms"
        case endedAtMs = "ended_at_ms"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.id = try c.decode(String.self, forKey: .id)
        self.phase = try c.decode(ActivityPhase.self, forKey: .phase)
        self.title = try c.decode(String.self, forKey: .title)
        self.detail = try c.decodeIfPresent(String.self, forKey: .detail)
        self.count = try c.decodeIfPresent(Int.self, forKey: .count) ?? 1
        self.startedAtMs = try c.decodeIfPresent(Int64.self, forKey: .startedAtMs) ?? 0
        self.endedAtMs = try c.decodeIfPresent(Int64.self, forKey: .endedAtMs) ?? 0
        self.ok = try c.decodeIfPresent(Bool.self, forKey: .ok) ?? true
    }
}

public struct SessionUsage: Codable, Hashable, Sendable {
    public let contextTokens: Int64?
    public let contextWindowTokens: Int64?
    public let contextUsedPct: Int?
    public let costUsdMicros: Int64?

    enum CodingKeys: String, CodingKey {
        case contextTokens = "context_tokens"
        case contextWindowTokens = "context_window_tokens"
        case contextUsedPct = "context_used_pct"
        case costUsdMicros = "cost_usd_micros"
    }

    public init(
        contextTokens: Int64? = nil,
        contextWindowTokens: Int64? = nil,
        contextUsedPct: Int? = nil,
        costUsdMicros: Int64? = nil
    ) {
        self.contextTokens = contextTokens
        self.contextWindowTokens = contextWindowTokens
        self.contextUsedPct = contextUsedPct
        self.costUsdMicros = costUsdMicros
    }

    public var hasDisplayableData: Bool {
        contextUsedPct != nil || (contextTokens ?? 0) > 0 || (costUsdMicros ?? 0) > 0
    }

    public var formattedTokensSummary: String? {
        guard let tokens = contextTokens, tokens > 0 else { return nil }
        if let window = contextWindowTokens, window > 0 {
            return "\(formatCompactTokens(tokens)) / \(formatCompactTokens(window))"
        }
        return "\(formatCompactTokens(tokens)) tok"
    }

    public var formattedCost: String? {
        guard let micros = costUsdMicros else { return nil }
        return formatUsdMicros(micros)
    }

    public var compactHeaderBadge: String? {
        if let pct = contextUsedPct {
            return "CTX \(max(0, min(100, pct)))%"
        }
        if let tokens = contextTokens, tokens > 0 {
            return "\(formatCompactTokens(tokens)) tok"
        }
        return nil
    }
}

public struct QuotaWindow: Codable, Hashable, Sendable {
    public let label: String
    public let remainingPct: Int
    public let resetsAtMs: Int64?
    /// Spend-window billing period (`daily` | `weekly` | `monthly`, open-ended). Nil elsewhere.
    public let period: String?

    enum CodingKeys: String, CodingKey {
        case label, period
        case remainingPct = "remaining_pct"
        case resetsAtMs = "resets_at_ms"
    }

    public init(label: String, remainingPct: Int, resetsAtMs: Int64? = nil, period: String? = nil) {
        self.label = label
        self.remainingPct = remainingPct
        self.resetsAtMs = resetsAtMs
        self.period = period
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.label = try c.decode(String.self, forKey: .label)
        self.remainingPct = try c.decode(Int.self, forKey: .remainingPct)
        self.resetsAtMs = try c.decodeIfPresent(Int64.self, forKey: .resetsAtMs)
        // `try?`: a malformed period never drops the window.
        self.period = (try? c.decodeIfPresent(String.self, forKey: .period)) ?? nil
    }

    /// The Claude spend-limit window (`label: "spend"`).
    public var isSpend: Bool {
        label.lowercased() == spendWindowLabel
    }

    /// Visible window name: `5h` / `7d` stay as is, the spend window reads "Monthly spend" etc.
    public var displayLabel: String {
        isSpend ? spendWindowTitle(period: period) : label
    }

    /// Spoken window name for quota descriptions ("5 hour window", "monthly spend").
    public var accessibilityWindowName: String {
        switch label.lowercased() {
        case "5h": return "5 hour window"
        case "7d": return "7 day window"
        case spendWindowLabel: return spendWindowTitle(period: period).lowercased()
        default: return "\(label) window"
        }
    }

    /// Display order: 5h, 7d, any other window, then spend.
    var displayRank: Int {
        switch label.lowercased() {
        case "5h": return 0
        case "7d": return 1
        case spendWindowLabel: return 3
        default: return 2
        }
    }

    public func isVisible(updatedAtMs: Int64, nowMs: Int64) -> Bool {
        if let reset = resetsAtMs {
            return nowMs < reset + 60_000
        }
        let ttl: Int64 = label.lowercased() == "5h" ? 6 * 3600 * 1000 : 24 * 3600 * 1000
        return nowMs - updatedAtMs <= ttl
    }

    public func formattedResetCountdown(nowMs: Int64) -> String? {
        guard let reset = resetsAtMs else { return nil }
        return formatResetCountdown(resetsAtMs: reset, nowMs: nowMs)
    }
}

public struct AgentQuota: Codable, Hashable, Identifiable, Sendable {
    public var id: String { agent.rawValue }
    public let agent: AgentKind
    public let windows: [QuotaWindow]
    public let updatedAtMs: Int64

    enum CodingKeys: String, CodingKey {
        case agent, windows
        case updatedAtMs = "updated_at_ms"
    }

    public init(agent: AgentKind, windows: [QuotaWindow], updatedAtMs: Int64) {
        self.agent = agent
        self.windows = windows
        self.updatedAtMs = updatedAtMs
    }

    /// Windows still worth showing, in display order (5h, 7d, others, spend; stable otherwise).
    public func visibleWindows(nowMs: Int64) -> [QuotaWindow] {
        guard nowMs - updatedAtMs <= 24 * 3600 * 1000 else { return [] }
        return windows.enumerated()
            .filter { $0.element.isVisible(updatedAtMs: updatedAtMs, nowMs: nowMs) }
            .sorted { a, b in
                a.element.displayRank != b.element.displayRank
                    ? a.element.displayRank < b.element.displayRank
                    : a.offset < b.offset
            }
            .map(\.element)
    }

    public static let staleThresholdMs: Int64 = 15 * 60 * 1000

    public func isStale(nowMs: Int64) -> Bool {
        nowMs - updatedAtMs > Self.staleThresholdMs
    }

    public func staleAgeLabel(nowMs: Int64) -> String? {
        guard isStale(nowMs: nowMs) else { return nil }
        let mins = max(1, (nowMs - updatedAtMs) / 60_000)
        if mins < 60 { return "\(mins)m ago" }
        return "\(mins / 60)h ago"
    }

    public func bindingWindow(nowMs: Int64) -> QuotaWindow? {
        let active = visibleWindows(nowMs: nowMs)
        return active.min { a, b in
            if a.remainingPct != b.remainingPct {
                return a.remainingPct < b.remainingPct
            }
            let aIs5h = a.label.lowercased() == "5h"
            let bIs5h = b.label.lowercased() == "5h"
            if aIs5h != bIs5h { return aIs5h }
            return a.label < b.label
        }
    }

    public func accessibilityDescription(nowMs: Int64) -> String {
        let active = visibleWindows(nowMs: nowMs)
        let parts = active.map { w -> String in
            let windowName = w.accessibilityWindowName
            if let cd = w.formattedResetCountdown(nowMs: nowMs) {
                return "\(w.remainingPct) percent remaining in \(windowName), resets in \(cd)"
            }
            return "\(w.remainingPct) percent remaining in \(windowName)"
        }
        return "\(agent.displayName) quota: \(parts.joined(separator: "; "))"
    }
}

public struct DailyFlightDay: Codable, Hashable, Sendable {
    public let dayLabel: String
    public let missions: Int

    enum CodingKeys: String, CodingKey {
        case dayLabel = "day_label"
        case missions
    }

    public init(dayLabel: String, missions: Int = 0) {
        self.dayLabel = dayLabel
        self.missions = missions
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.dayLabel = try c.decodeIfPresent(String.self, forKey: .dayLabel) ?? ""
        self.missions = try c.decodeIfPresent(Int.self, forKey: .missions) ?? 0
    }
}

public struct DailyFlightLog: Codable, Hashable, Sendable {
    public let todayMissions: Int
    public let todayActiveMs: Int64
    public let todayEdits: Int
    public let todayCommands: Int
    public let todayRepos: Int
    public let last7Days: [DailyFlightDay]

    enum CodingKeys: String, CodingKey {
        case todayMissions = "today_missions"
        case todayActiveMs = "today_active_ms"
        case todayEdits = "today_edits"
        case todayCommands = "today_commands"
        case todayRepos = "today_repos"
        case last7Days = "last_7_days"
    }

    public init(
        todayMissions: Int = 0,
        todayActiveMs: Int64 = 0,
        todayEdits: Int = 0,
        todayCommands: Int = 0,
        todayRepos: Int = 0,
        last7Days: [DailyFlightDay] = []
    ) {
        self.todayMissions = todayMissions
        self.todayActiveMs = todayActiveMs
        self.todayEdits = todayEdits
        self.todayCommands = todayCommands
        self.todayRepos = todayRepos
        self.last7Days = last7Days
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.todayMissions = try c.decodeIfPresent(Int.self, forKey: .todayMissions) ?? 0
        self.todayActiveMs = try c.decodeIfPresent(Int64.self, forKey: .todayActiveMs) ?? 0
        self.todayEdits = try c.decodeIfPresent(Int.self, forKey: .todayEdits) ?? 0
        self.todayCommands = try c.decodeIfPresent(Int.self, forKey: .todayCommands) ?? 0
        self.todayRepos = try c.decodeIfPresent(Int.self, forKey: .todayRepos) ?? 0
        self.last7Days = try c.decodeIfPresent([DailyFlightDay].self, forKey: .last7Days) ?? []
    }

    public var hasHistory: Bool {
        todayMissions > 0 || last7Days.contains(where: { $0.missions > 0 })
    }

    public var statsSubtitle: String? {
        var parts: [String] = []
        if todayEdits > 0 {
            parts.append(todayEdits == 1 ? "1 edit" : "\(todayEdits) edits")
        }
        if todayCommands > 0 {
            parts.append(todayCommands == 1 ? "1 command" : "\(todayCommands) commands")
        }
        if todayRepos > 0 {
            parts.append(todayRepos == 1 ? "1 repo" : "\(todayRepos) repos")
        }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }
}

public func formatFlightDuration(_ ms: Int64) -> String {
    guard ms > 0 else { return "0m" }
    let totalSec = ms / 1000
    if totalSec < 60 {
        return "\(max(1, totalSec))s"
    }
    let totalMin = totalSec / 60
    let remSec = totalSec % 60
    if totalMin < 10 {
        return remSec > 0 ? "\(totalMin)m \(remSec)s" : "\(totalMin)m"
    }
    if totalMin < 60 {
        return "\(totalMin)m"
    }
    let hours = totalMin / 60
    let remMin = totalMin % 60
    return remMin > 0 ? "\(hours)h \(remMin)m" : "\(hours)h"
}

public func formatCompactTokens(_ count: Int64) -> String {
    if count >= 999_500 {
        let tenths = (count + 50_000) / 100_000
        return "\(tenths / 10).\(tenths % 10)M"
    }
    if count >= 1_000 {
        let k = (count + 500) / 1_000
        return "\(k)k"
    }
    return "\(max(0, count))"
}

public func formatUsdMicros(_ micros: Int64) -> String? {
    guard micros > 0 else { return nil }
    if micros < 10_000 { return "<$0.01" }
    let cents = (micros + 5_000) / 10_000
    let dollars = cents / 100
    let remCents = cents % 100
    let pad = remCents < 10 ? "0\(remCents)" : "\(remCents)"
    return "$\(dollars).\(pad)"
}

public func formatResetCountdown(resetsAtMs: Int64, nowMs: Int64) -> String? {
    let deltaSec = (resetsAtMs - nowMs) / 1000
    guard deltaSec > 0 else { return nil }
    if deltaSec < 3600 {
        return "\(max(1, deltaSec / 60))m"
    }
    let hours = deltaSec / 3600
    if hours < 24 {
        let mins = (deltaSec % 3600) / 60
        return mins > 0 ? "\(hours)h \(mins)m" : "\(hours)h"
    }
    let days = hours / 24
    let remHours = hours % 24
    return remHours > 0 ? "\(days)d \(remHours)h" : "\(days)d"
}

/// `QuotaWindow.label` of the Claude spend-limit window.
public let spendWindowLabel = "spend"

/// Title for the spend window: "Monthly spend", "Weekly spend", "Daily spend",
/// or "Spend limit" when the period is missing or unknown.
public func spendWindowTitle(period: String?) -> String {
    switch period?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
    case "monthly": return "Monthly spend"
    case "weekly": return "Weekly spend"
    case "daily": return "Daily spend"
    default: return "Spend limit"
    }
}

/// The open pull request (or GitLab merge request) for the session's branch.
/// `reviewState` and `kind` are open-ended wire strings; `url` only arrives over LAN.
public struct PullRequestInfo: Codable, Hashable, Sendable {
    public let number: Int64
    public let url: String?
    public let reviewState: String?
    public let kind: String?

    enum CodingKeys: String, CodingKey {
        case number, url, kind
        case reviewState = "review_state"
    }

    public init(number: Int64, url: String? = nil, reviewState: String? = nil, kind: String? = nil) {
        self.number = number
        self.url = url
        self.reviewState = reviewState
        self.kind = kind
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.number = try c.decode(Int64.self, forKey: .number)
        self.url = (try? c.decodeIfPresent(String.self, forKey: .url)) ?? nil
        self.reviewState = (try? c.decodeIfPresent(String.self, forKey: .reviewState)) ?? nil
        self.kind = (try? c.decodeIfPresent(String.self, forKey: .kind)) ?? nil
    }

    /// GitLab merge request (`kind == "mr"`); GitHub otherwise.
    public var isMergeRequest: Bool {
        kind?.lowercased() == "mr"
    }

    /// "PR #1234" or "MR !1234".
    public var chipText: String {
        isMergeRequest ? "MR !\(number)" : "PR #\(number)"
    }

    /// Review state in sentence case; nil when absent or unknown.
    public var reviewStateLabel: String? {
        switch reviewState?.lowercased() {
        case "approved": return "Approved"
        case "changes_requested": return "Changes requested"
        case "pending": return "Review pending"
        case "draft": return "Draft"
        default: return nil
        }
    }

    /// The link to open in the browser: only a well-formed `https://` URL, checked like KMP
    /// `openableUrl` (no trimming, at most 512 UTF-8 bytes, no whitespace or control characters,
    /// lowercase `https://` prefix, non-empty host). Anything else renders as static text.
    public var openableURL: URL? {
        guard let raw = url, !raw.isEmpty, raw.utf8.count <= Self.maxURLBytes else { return nil }
        if raw.unicodeScalars.contains(where: { $0.properties.isWhitespace || $0.properties.generalCategory == .control }) {
            return nil
        }
        guard raw.hasPrefix("https://") else { return nil }
        let afterScheme = raw.dropFirst("https://".count)
        let host = afterScheme.prefix { $0 != "/" && $0 != "?" && $0 != "#" }
        guard !host.isEmpty, !host.hasPrefix("@"), !host.hasPrefix(":") else { return nil }
        guard let parsed = URL(string: raw),
              parsed.scheme == "https",
              let parsedHost = parsed.host, !parsedHost.isEmpty
        else { return nil }
        return parsed
    }

    /// Same cap as KMP `MAX_PULL_REQUEST_URL_BYTES` and the daemon's emit validation.
    static let maxURLBytes = 512

    /// "Open pull request 1234, approved" for a link, "Merge request 1234" for static text.
    public var accessibilityLabel: String {
        let noun = isMergeRequest ? "merge request" : "pull request"
        var label = openableURL != nil ? "Open \(noun) \(number)" : "\(isMergeRequest ? "Merge" : "Pull") request \(number)"
        if let state = reviewStateLabel {
            label += ", \(state.lowercased())"
        }
        return label
    }
}

/// Agent-reported line totals for the whole session.
public struct LineTotals: Codable, Hashable, Sendable {
    public let added: Int64
    public let removed: Int64

    public init(added: Int64, removed: Int64) {
        self.added = added
        self.removed = removed
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.added = max(0, (try? c.decodeIfPresent(Int64.self, forKey: .added)) ?? 0)
        self.removed = max(0, (try? c.decodeIfPresent(Int64.self, forKey: .removed)) ?? 0)
    }

    enum CodingKeys: String, CodingKey {
        case added, removed
    }

    /// "+156 \u{2212}23" (U+2212 minus sign).
    public var displayText: String {
        "+\(added) \u{2212}\(removed)"
    }

    /// "156 lines added, 23 removed".
    public var accessibilityLabel: String {
        "\(added) \(added == 1 ? "line" : "lines") added, \(removed) removed"
    }
}

/// Last path component of a filesystem path, ignoring trailing separators; nil when blank.
public func lastPathComponent(of path: String?) -> String? {
    guard let raw = path?.trimmingCharacters(in: .whitespacesAndNewlines), !raw.isEmpty else { return nil }
    let parts = raw.split(whereSeparator: { $0 == "/" || $0 == "\\" })
    guard let last = parts.last else { return nil }
    let name = String(last).trimmingCharacters(in: .whitespacesAndNewlines)
    return name.isEmpty ? nil : name
}

/// Sessions that share one repository (linked worktrees included).
public struct SessionRepositoryGroup: Hashable, Identifiable, Sendable {
    public var id: String { key }
    public let key: String
    public let title: String
    public let sessions: [SessionSnapshot]

    public init(key: String, title: String, sessions: [SessionSnapshot]) {
        self.key = key
        self.title = title
        self.sessions = sessions
    }
}

/// Groups sessions by `repoRoot ?: projectRoot ?: projectName`, groups in first-seen order.
/// Within a group, sessions are ordered by branch (sessions without a branch last), then
/// by their incoming order.
public func groupSessionsByRepository(_ sessions: [SessionSnapshot]) -> [SessionRepositoryGroup] {
    var order: [String] = []
    var buckets: [String: [(Int, SessionSnapshot)]] = [:]
    for (idx, sess) in sessions.enumerated() {
        let key = sess.repositoryGroupKey
        if buckets[key] == nil {
            order.append(key)
            buckets[key] = []
        }
        buckets[key]?.append((idx, sess))
    }
    return order.map { key in
        let members = buckets[key] ?? []
        let sorted = members.sorted { a, b in
            let ab = a.1.branchLabel?.lowercased()
            let bb = b.1.branchLabel?.lowercased()
            switch (ab, bb) {
            case let (x?, y?) where x != y: return x < y
            case (.some, nil): return true
            case (nil, .some): return false
            default: return a.0 < b.0
            }
        }
        let title = members.first?.1.repositoryGroupTitle ?? key
        return SessionRepositoryGroup(key: key, title: title, sessions: sorted.map(\.1))
    }
}

/// Repository section headers earn their space only when they group something: two or more
/// repositories, and at least one of them holding two or more runs (for example two worktrees).
/// Otherwise every header would sit over a single run, so the board stays flat (KMP parity).
public func repositorySectionsIfNeeded(_ sessions: [SessionSnapshot]) -> [SessionRepositoryGroup]? {
    let groups = groupSessionsByRepository(sessions)
    return groups.count >= 2 && groups.contains(where: { $0.sessions.count >= 2 }) ? groups : nil
}

public struct SessionSnapshot: Codable, Hashable, Identifiable, Sendable {
    public var id: String { sessionKey }

    public let sessionKey: String
    public let agent: AgentKind
    public let surface: AgentSurface
    public let projectName: String
    public let projectRoot: String?
    public let cwd: String?
    public let gitBranch: String?
    public let status: SessionStatus
    public let model: String?
    public let seq: Int64
    public let turnSeq: Int
    public let activeTools: [ActiveTool]
    public let waiting: WaitingState?
    public let activeSubagents: [ActiveSubagent]
    public let planSteps: [RunNode]
    public let filesTouched: [String]
    public let lastPromptPreview: String?
    public let initialGoal: String?
    public let activePlanPath: String?
    public let lastToolSummary: String?
    public let lastToolDurationMs: Int64?
    public let lastOutcomePreview: String?
    public let lastError: String?
    public let startedAtMs: Int64
    public let statusChangedAtMs: Int64
    public let lastEventAtMs: Int64
    public let lastTurnDurationMs: Int64?
    public let pinned: Bool
    public let muted: Bool
    public let digest: SessionDigest?
    public let run: RunMetadata?
    public let usage: SessionUsage?
    public let quotaObserved: Bool
    public let rhythm: [PulseOutcome]
    public let activeMs: Int64
    public let fileDeltas: [String: FileLineDelta]
    public let lastOutcomeDetail: String?
    public let advisories: [SessionAdvisory]
    public let pendingSteeringCount: Int
    public let brakePending: Bool
    public let lastSteeringDeliveredAtMs: Int64?
    public let watched: Bool
    /// Why the last remote approval fell back to the computer, while that is still news.
    public let lastGateFallback: GateFallbackInfo?
    /// Whether this session's approvals can reach the phone (the agent's permission mode).
    public let approvalPosture: ApprovalPosture?
    /// The last usage-limit auto-resume notice for this session, until the next prompt.
    public let quotaAutoResume: QuotaAutoResumeInfo?
    /// The agent's own session title (Claude `session_name`), redacted by the daemon.
    public let agentTitle: String?
    /// The open pull or merge request for the branch; nil once it merges or closes.
    public let pullRequest: PullRequestInfo?
    /// Agent-reported lines added and removed for the session.
    public let lineTotals: LineTotals?
    /// Main repository root (linked worktrees resolve to the same root).
    public let repoRoot: String?
    /// Active RAM-only low-risk session allow rules (never persisted; never High risk).
    public let activeAllowRules: [ActiveAllowRuleInfo]

    enum CodingKeys: String, CodingKey {
        case sessionKey = "session_key"
        case agent, surface, cwd, status, model, seq, waiting, pinned, muted, digest, run, usage, rhythm, advisories, watched
        case projectName = "project_name"
        case projectRoot = "project_root"
        case gitBranch = "git_branch"
        case turnSeq = "turn_seq"
        case activeTools = "active_tools"
        case activeSubagents = "active_subagents"
        case planSteps = "plan_steps"
        case filesTouched = "files_touched"
        case lastPromptPreview = "last_prompt_preview"
        case initialGoal = "initial_goal"
        case activePlanPath = "active_plan_path"
        case lastToolSummary = "last_tool_summary"
        case lastToolDurationMs = "last_tool_duration_ms"
        case lastOutcomePreview = "last_outcome_preview"
        case lastOutcomeDetail = "last_outcome_detail"
        case lastError = "last_error"
        case startedAtMs = "started_at_ms"
        case statusChangedAtMs = "status_changed_at_ms"
        case lastEventAtMs = "last_event_at_ms"
        case lastTurnDurationMs = "last_turn_duration_ms"
        case quotaObserved = "quota_observed"
        case activeMs = "active_ms"
        case fileDeltas = "file_deltas"
        case pendingSteeringCount = "pending_steering_count"
        case brakePending = "brake_pending"
        case lastSteeringDeliveredAtMs = "last_steering_delivered_at_ms"
        case lastGateFallback = "last_gate_fallback"
        case approvalPosture = "approval_posture"
        case quotaAutoResume = "quota_auto_resume"
        case agentTitle = "agent_title"
        case pullRequest = "pull_request"
        case lineTotals = "line_totals"
        case repoRoot = "repo_root"
        case activeAllowRules = "active_allow_rules"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.sessionKey = try c.decode(String.self, forKey: .sessionKey)
        self.agent = try c.decode(AgentKind.self, forKey: .agent)
        self.surface = try c.decodeIfPresent(AgentSurface.self, forKey: .surface) ?? .unknown
        self.projectName = try c.decodeIfPresent(String.self, forKey: .projectName) ?? "workspace"
        self.projectRoot = try c.decodeIfPresent(String.self, forKey: .projectRoot)
        self.cwd = try c.decodeIfPresent(String.self, forKey: .cwd)
        self.gitBranch = try c.decodeIfPresent(String.self, forKey: .gitBranch)
        self.status = try c.decode(SessionStatus.self, forKey: .status)
        self.model = try c.decodeIfPresent(String.self, forKey: .model)
        self.seq = try c.decodeIfPresent(Int64.self, forKey: .seq) ?? 0
        self.turnSeq = try c.decodeIfPresent(Int.self, forKey: .turnSeq) ?? 0
        self.activeTools = try c.decodeIfPresent([ActiveTool].self, forKey: .activeTools) ?? []
        self.waiting = try c.decodeIfPresent(WaitingState.self, forKey: .waiting)
        self.activeSubagents = try c.decodeIfPresent([ActiveSubagent].self, forKey: .activeSubagents) ?? []
        self.planSteps = try c.decodeIfPresent([RunNode].self, forKey: .planSteps) ?? []
        self.filesTouched = try c.decodeIfPresent([String].self, forKey: .filesTouched) ?? []
        self.lastPromptPreview = try c.decodeIfPresent(String.self, forKey: .lastPromptPreview)
        self.initialGoal = try c.decodeIfPresent(String.self, forKey: .initialGoal)
        self.activePlanPath = try c.decodeIfPresent(String.self, forKey: .activePlanPath)
        self.lastToolSummary = try c.decodeIfPresent(String.self, forKey: .lastToolSummary)
        self.lastToolDurationMs = try c.decodeIfPresent(Int64.self, forKey: .lastToolDurationMs)
        self.lastOutcomePreview = try c.decodeIfPresent(String.self, forKey: .lastOutcomePreview)
        self.lastError = try c.decodeIfPresent(String.self, forKey: .lastError)
        self.startedAtMs = try c.decodeIfPresent(Int64.self, forKey: .startedAtMs) ?? 0
        self.statusChangedAtMs = try c.decodeIfPresent(Int64.self, forKey: .statusChangedAtMs) ?? 0
        self.lastEventAtMs = try c.decodeIfPresent(Int64.self, forKey: .lastEventAtMs) ?? 0
        self.lastTurnDurationMs = try c.decodeIfPresent(Int64.self, forKey: .lastTurnDurationMs)
        self.pinned = try c.decodeIfPresent(Bool.self, forKey: .pinned) ?? false
        self.muted = try c.decodeIfPresent(Bool.self, forKey: .muted) ?? false
        self.digest = try c.decodeIfPresent(SessionDigest.self, forKey: .digest)
        self.run = try c.decodeIfPresent(RunMetadata.self, forKey: .run)
        self.usage = try c.decodeIfPresent(SessionUsage.self, forKey: .usage)
        self.quotaObserved = try c.decodeIfPresent(Bool.self, forKey: .quotaObserved) ?? false
        self.rhythm = try c.decodeIfPresent([PulseOutcome].self, forKey: .rhythm) ?? []
        self.activeMs = try c.decodeIfPresent(Int64.self, forKey: .activeMs) ?? 0
        self.fileDeltas = try c.decodeIfPresent([String: FileLineDelta].self, forKey: .fileDeltas) ?? [:]
        self.lastOutcomeDetail = try c.decodeIfPresent(String.self, forKey: .lastOutcomeDetail)
        self.advisories = try c.decodeIfPresent([SessionAdvisory].self, forKey: .advisories) ?? []
        self.pendingSteeringCount = try c.decodeIfPresent(Int.self, forKey: .pendingSteeringCount) ?? 0
        self.brakePending = try c.decodeIfPresent(Bool.self, forKey: .brakePending) ?? false
        self.lastSteeringDeliveredAtMs = try c.decodeIfPresent(Int64.self, forKey: .lastSteeringDeliveredAtMs)
        self.watched = try c.decodeIfPresent(Bool.self, forKey: .watched) ?? false
        // `try?`: a malformed approval-flow field must never drop the whole session.
        self.lastGateFallback = try? c.decodeIfPresent(GateFallbackInfo.self, forKey: .lastGateFallback)
        self.approvalPosture = try? c.decodeIfPresent(ApprovalPosture.self, forKey: .approvalPosture)
        self.quotaAutoResume = try? c.decodeIfPresent(QuotaAutoResumeInfo.self, forKey: .quotaAutoResume)
        // `try?`: Phase 4 Claude fields are additive; a malformed value reads as absent.
        func nonBlank(_ value: String?) -> String? {
            guard let trimmed = value?.trimmingCharacters(in: .whitespacesAndNewlines), !trimmed.isEmpty else {
                return nil
            }
            return trimmed
        }
        let agentTitle: String? = try? c.decodeIfPresent(String.self, forKey: .agentTitle)
        self.agentTitle = nonBlank(agentTitle)
        let pullRequest: PullRequestInfo? = try? c.decodeIfPresent(PullRequestInfo.self, forKey: .pullRequest)
        self.pullRequest = (pullRequest?.number ?? 0) > 0 ? pullRequest : nil
        self.lineTotals = try? c.decodeIfPresent(LineTotals.self, forKey: .lineTotals)
        let repoRoot: String? = try? c.decodeIfPresent(String.self, forKey: .repoRoot)
        self.repoRoot = nonBlank(repoRoot)
        self.activeAllowRules = (try? c.decodeIfPresent([ActiveAllowRuleInfo].self, forKey: .activeAllowRules)) ?? []
    }

    /// Non-expired active low-risk allow rules sorted by soonest expiry then pattern.
    public func visibleAllowRules(nowMs: Int64) -> [ActiveAllowRuleInfo] {
        activeAllowRules
            .filter { !$0.pattern.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && $0.expiresAtMs > nowMs }
            .sorted { a, b in
                if a.expiresAtMs != b.expiresAtMs { return a.expiresAtMs < b.expiresAtMs }
                return a.pattern < b.pattern
            }
    }

    /// Repository grouping key: `repoRoot ?: projectRoot ?: projectName`, matching KMP `repoGroupKey`:
    /// roots are trimmed and lose trailing `/` and `\`, and a root that ends up empty falls through.
    public var repositoryGroupKey: String {
        func normalizedRoot(_ value: String?) -> String? {
            guard var root = value?.trimmingCharacters(in: .whitespacesAndNewlines) else { return nil }
            while let last = root.last, last == "/" || last == "\\" { root.removeLast() }
            return root.isEmpty ? nil : root
        }
        if let root = normalizedRoot(repoRoot) { return root }
        if let root = normalizedRoot(projectRoot) { return root }
        return projectName.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Repository section title: last path component of `repoRoot`, else the project name.
    public var repositoryGroupTitle: String {
        if let name = lastPathComponent(of: repoRoot) { return name }
        let clean = projectName.trimmingCharacters(in: .whitespacesAndNewlines)
        return clean.isEmpty ? agent.displayName : clean
    }

    /// Flight board row meta: "feat/login · PR #1234 · Approved"; nil when neither is known.
    public var flightBoardMetaLine: String? {
        var parts: [String] = []
        if let branch = branchLabel { parts.append(branch) }
        if let pr = pullRequest {
            parts.append(pr.chipText)
            if let state = pr.reviewStateLabel { parts.append(state) }
        }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// Spoken form of `flightBoardMetaLine`: "Branch feat/login, pull request 1234, approved".
    public var flightBoardMetaAccessibilityLabel: String? {
        var parts: [String] = []
        if let branch = branchLabel { parts.append("Branch \(branch)") }
        if let pr = pullRequest {
            var spoken = "\(pr.isMergeRequest ? "merge" : "pull") request \(pr.number)"
            if let state = pr.reviewStateLabel { spoken += ", \(state.lowercased())" }
            parts.append(parts.isEmpty ? spoken.prefix(1).uppercased() + spoken.dropFirst() : spoken)
        }
        return parts.isEmpty ? nil : parts.joined(separator: ", ")
    }

    /// The git branch to show on a row; nil when unknown.
    public var branchLabel: String? {
        guard let branch = gitBranch?.trimmingCharacters(in: .whitespacesAndNewlines), !branch.isEmpty else {
            return nil
        }
        return branch
    }

    /// The fallback to show as a banner: only while no gate is open and for
    /// `gateFallbackVisibleMs` after it was recorded.
    public func visibleGateFallback(nowMs: Int64) -> GateFallbackInfo? {
        guard let fallback = lastGateFallback, waiting?.gate == nil else { return nil }
        return nowMs - fallback.atMs <= gateFallbackVisibleMs ? fallback : nil
    }

    /// Banner text for `visibleGateFallback`; nil for an unknown reason. `hostName` is the raw name.
    public func gateFallbackMessage(hostName: String?, nowMs: Int64, locale: HerdallLocale = .en) -> String? {
        guard let fallback = visibleGateFallback(nowMs: nowMs) else { return nil }
        let host = hostDisplayName(hostName, locale: locale)
        switch locale {
        case .en:
            switch fallback.reason {
            case .timeout: return "Time's up. Decide on \(host)."
            case .answeredOnHost: return "Answered on \(host)."
            case .shutdown: return "Herdall restarted. Decide on \(host)."
            case .unknown: return nil
            }
        case .tr:
            switch fallback.reason {
            case .timeout: return "Süre doldu. \(host) üzerinde cevapla."
            case .answeredOnHost: return "\(host) üzerinde cevaplandı."
            case .shutdown: return "Herdall yeniden başladı. \(host) üzerinde cevapla."
            case .unknown: return nil
            }
        }
    }

    /// True when the session's approvals never reach the phone (`ungated` posture).
    public var isRemoteApprovalOff: Bool {
        approvalPosture?.posture == .ungated
    }

    /// Small posture badge, hidden for the default "gated / Approvals on" posture.
    public var approvalPostureBadge: String? {
        guard let posture = approvalPosture else { return nil }
        let label = posture.label.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !label.isEmpty else { return nil }
        if posture.posture == .gated && label == "Approvals on" { return nil }
        return label
    }

    /// Gate-area notice for the posture: `remoteApprovalsOffLine` when ungated.
    public var approvalPostureNotice: String? {
        isRemoteApprovalOff ? remoteApprovalsOffLine : nil
    }

    /// The auto-resume notice while it is at most `quotaAutoResumeVisibleMs` old.
    public func visibleQuotaAutoResume(nowMs: Int64) -> QuotaAutoResumeInfo? {
        guard let resume = quotaAutoResume else { return nil }
        return nowMs - resume.atMs <= quotaAutoResumeVisibleMs ? resume : nil
    }

    /// One-line text for `visibleQuotaAutoResume`; nil for an unknown state.
    public func quotaAutoResumeLine(nowMs: Int64, locale: HerdallLocale = .en) -> String? {
        switch (locale, visibleQuotaAutoResume(nowMs: nowMs)?.state) {
        case (.en, .fired): return "Claude resumed after the usage limit."
        case (.en, .disabled): return "Auto-resume is off. Resume the session on your computer when the limit resets."
        case (.en, .stale): return "Auto-resume didn't run. Continue the session on your computer."
        case (.tr, .fired): return "Claude kullanım limitinden sonra devam etti."
        case (.tr, .disabled): return "Otomatik devam kapalı. Limit yenilenince oturumu bilgisayarda sürdür."
        case (.tr, .stale): return "Otomatik devam çalışmadı. Oturumu bilgisayarda sürdür."
        default: return nil
        }
    }

    /// Title priority mirrors the daemon: `run.title` > `agentTitle` > project name.
    public var displayTitle: String {
        if let t = run?.title?.trimmingCharacters(in: .whitespacesAndNewlines), !t.isEmpty {
            return t
        }
        if let t = agentTitle {
            return t
        }
        let clean = projectName.trimmingCharacters(in: .whitespacesAndNewlines)
        return clean.isEmpty ? agent.displayName : clean
    }

    public var harnessDisplayName: String {
        if let h = run?.harness?.trimmingCharacters(in: .whitespacesAndNewlines), !h.isEmpty {
            return h
        }
        if agent == .grok && surface != .cli {
            return "Cursor"
        }
        return agent.displayName
    }

    public var shortModelName: String? {
        formatShortModelName(model)
    }

    public var stageSubtitleAgent: String {
        harnessDisplayName
    }

    public var stageSubtitleBranch: String? {
        if let node = run?.currentNode?.trimmingCharacters(in: .whitespacesAndNewlines), !node.isEmpty {
            return node
        }
        if let branch = gitBranch?.trimmingCharacters(in: .whitespacesAndNewlines), !branch.isEmpty {
            return branch
        }
        if surface != .unknown {
            return surface.displayName
        }
        return nil
    }

    public var stageSubtitleModel: String? {
        shortModelName
    }

    public var repoFilesTouchedCount: Int {
        filesTouched.filter { classifyTouchedPath($0).fileClass == .repo }.count
    }

    public var sessionGoalText: String? {
        if let g = digest?.goal?.trimmingCharacters(in: .whitespacesAndNewlines), !g.isEmpty {
            return g
        }
        if let t = agentTitle {
            return t
        }
        if let initGoal = initialGoal?.trimmingCharacters(in: .whitespacesAndNewlines), !initGoal.isEmpty {
            return initGoal
        }
        if let prompt = lastPromptPreview?.trimmingCharacters(in: .whitespacesAndNewlines), !prompt.isEmpty {
            return prompt
        }
        return nil
    }

    public var distinctLatestRequest: String? {
        guard let latest = lastPromptPreview?.trimmingCharacters(in: .whitespacesAndNewlines),
              latest.count >= 4,
              let goal = sessionGoalText
        else {
            return nil
        }
        func normalize(_ text: String) -> String {
            var cur = text.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            while true {
                if cur.hasSuffix("...") {
                    cur = String(cur.dropLast(3)).trimmingCharacters(in: .whitespacesAndNewlines)
                } else if cur.hasSuffix("…") {
                    cur = String(cur.dropLast(1)).trimmingCharacters(in: .whitespacesAndNewlines)
                } else {
                    return cur
                }
            }
        }
        let latestNorm = normalize(latest)
        let goalNorm = normalize(goal)
        if latestNorm.count < 4 { return nil }
        if latestNorm == goalNorm { return nil }
        if goalNorm.count >= 4 && (goalNorm.hasPrefix(latestNorm) || latestNorm.hasPrefix(goalNorm)) {
            return nil
        }
        return latest
    }

    public var activePlanDisplayName: String? {
        guard let path = activePlanPath?.trimmingCharacters(in: .whitespacesAndNewlines), !path.isEmpty else {
            return nil
        }
        return classifyTouchedPath(path).fileName
    }

    public var prioritizedShowcaseFiles: [String] {
        guard !filesTouched.isEmpty else { return [] }
        var repo: [String] = []
        var plan: [String] = []
        var otherNonScratch: [String] = []
        var scratch: [String] = []
        var seen = Set<String>()

        for raw in filesTouched.reversed() {
            let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else { continue }
            let dedupKey = trimmed.replacingOccurrences(of: "\\", with: "/")
            guard seen.insert(dedupKey).inserted else { continue }
            if isScratchArtifactPath(trimmed) {
                scratch.append(trimmed)
            } else {
                switch classifyTouchedPath(trimmed).fileClass {
                case .repo:
                    repo.append(trimmed)
                case .plan:
                    plan.append(trimmed)
                case .artifact, .memory:
                    otherNonScratch.append(trimmed)
                }
            }
        }

        let nonScratch = repo + plan + otherNonScratch
        return nonScratch.isEmpty ? scratch : nonScratch
    }

    public var harnessBadge: String {
        run?.derivedBadge ?? agent.shortTag
    }

    public var isCustomRun: Bool {
        run != nil || agent == .custom
    }

    public var supportsIdleCliResume: Bool {
        !isCustomRun && (agent == .claude || agent == .codex || agent == .gemini)
    }

    public var isCompletedState: Bool {
        status == .ended || (status == .idle && hasCompletedWork)
    }

    public var effectiveRhythm: [PulseOutcome] {
        if let r = run?.rhythm, !r.isEmpty { return r }
        return rhythm
    }

    public var isQuotaLimitError: Bool {
        guard status == .error else { return false }
        if digest?.headline.caseInsensitiveCompare("Quota / rate limit reached") == .orderedSame {
            return true
        }
        guard let err = lastError?.lowercased() else { return false }
        return err.contains("429") || err.contains("rate limit") || err.contains("quota")
    }

    public func proactiveHandoffSignal(
        quotas: [AgentQuota],
        nowMs: Int64,
        thresholdPct: Int = 25
    ) -> ProactiveHandoffSignal? {
        if isCustomRun { return nil }
        if isQuotaLimitError { return .quotaExhausted }
        if status == .ended { return nil }
        if advisories.contains(where: { $0.kind == .fixLoop }) {
            return .fixLoop
        }
        if advisories.contains(where: { $0.kind == .toolStall }) {
            return .toolStall
        }
        if quotaObserved,
           let matched = quotas.first(where: { $0.agent == agent }),
           let binding = matched.bindingWindow(nowMs: nowMs),
           binding.remainingPct <= thresholdPct
        {
            return .lowRunway
        }
        if advisories.contains(where: { $0.kind == .contextRot }) || (usage?.contextUsedPct ?? 0) >= 85 {
            return .contextRot
        }
        return nil
    }

    public var missionReceiptLine: String? {
        guard isCompletedState else { return nil }
        let durMs = lastTurnDurationMs ?? (activeMs > 0 ? activeMs : nil)
        let hasDur = (durMs ?? 0) >= 1000
        let reads = digest?.stats.reads ?? 0
        let edits = digest?.stats.edits ?? 0
        let cost = usage?.formattedCost
        guard hasDur || reads > 0 || edits > 0 || cost != nil else { return nil }

        let filesInGrid = instrumentFacts.contains { $0.label.caseInsensitiveCompare("Files") == .orderedSame }

        var parts: [String] = []
        if let ms = durMs, ms >= 1000 {
            parts.append("Finished in \(formatFlightDuration(ms))")
        } else {
            parts.append("Finished")
        }
        if reads > 0 {
            parts.append(reads == 1 ? "1 read" : "\(reads) reads")
        }
        if edits > 0 {
            parts.append(edits == 1 ? "1 edit" : "\(edits) edits")
        } else if !filesInGrid {
            let files = max(digest?.stats.filesEdited ?? 0, repoFilesTouchedCount)
            if files > 0 {
                parts.append(files == 1 ? "1 file" : "\(files) files")
            }
        }
        if let cost {
            parts.append(cost)
        }
        return parts.joined(separator: " · ")
    }

    public var dialHeroValue: String? {
        guard let r = run else { return nil }
        if let cur = r.iterationCurrent, let tot = r.iterationTotal, tot > 0 {
            return "\(cur) / \(tot)"
        }
        if let pct = r.progressPct {
            return "\(max(0, min(100, pct)))%"
        }
        return nil
    }

    public var totalElapsedAnchorMs: Int64 {
        startedAtMs > 0 ? startedAtMs : timerAnchorMs
    }

    public var canDismiss: Bool {
        status == .idle || status == .ended || status == .stale || status == .error
    }

    public var outcomeCollapsedLead: String? {
        if let preview = lastOutcomePreview?.trimmingCharacters(in: .whitespacesAndNewlines), !preview.isEmpty {
            return preview
        }
        guard let detail = lastOutcomeDetail?.trimmingCharacters(in: .whitespacesAndNewlines), !detail.isEmpty else {
            return nil
        }
        let plain = stripOutcomeMarkdownToPlainText(detail)
        return plain.isEmpty ? nil : plain
    }

    public var outcomeClosingQuestion: String? {
        guard let detail = lastOutcomeDetail?.trimmingCharacters(in: .whitespacesAndNewlines), !detail.isEmpty else {
            return nil
        }
        guard let lastPara = extractLastProseParagraph(detail) else { return nil }
        let probe = stripInlineCodeAndLinkUrlsForQuestionProbe(lastPara)
        guard containsSentenceTerminatingQuestionMark(probe) else { return nil }
        let plain = stripOutcomeMarkdownToPlainText(lastPara)
        guard !plain.isEmpty && plain.count <= 320 else { return nil }
        return plain
    }

    public var outcomeHasRichStructure: Bool {
        guard let detail = lastOutcomeDetail?.trimmingCharacters(in: .whitespacesAndNewlines), !detail.isEmpty else {
            return false
        }
        if detail.contains("\n") { return true }
        if detail.hasPrefix("# ") || detail.hasPrefix("## ") || detail.hasPrefix("### ") { return true }
        if detail.hasPrefix("- ") || detail.hasPrefix("* ") || detail.hasPrefix("• ") || detail.hasPrefix("> ") {
            return true
        }
        if detail.contains("```") { return true }
        return outcomeClosingQuestion != nil
    }

    public var primaryActivityLine: String {
        if let h = digest?.headline, !h.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return h
        }
        if let w = waiting {
            let parts = [w.toolName, w.targetSummary].compactMap { $0 }.filter { !$0.isEmpty }
            if !parts.isEmpty { return parts.joined(separator: " → ") }
            if let msg = w.messagePreview, !msg.isEmpty { return msg }
            return "Waiting for input"
        }
        if let t = activeTools.last {
            if let target = t.targetSummary, !target.isEmpty { return "\(t.name) → \(target)" }
            return t.name
        }
        if status == .error, let err = lastError, !err.isEmpty { return err }
        if let tool = lastToolSummary, !tool.isEmpty { return tool }
        if let out = lastOutcomePreview, !out.isEmpty { return out }
        if let prompt = lastPromptPreview, !prompt.isEmpty { return prompt }
        return status.badge
    }

    public var stageStepIndex: Int {
        if let phase = digest?.phase {
            switch phase {
            case .planning, .exploring: return 0
            case .editing: return 1
            case .buildingTesting, .delegating: return 2
            case .idle, .ended: return 3
            case .waitingApproval, .waitingAnswer, .error, .stale:
                if (digest?.stats.commands ?? 0) > 0 { return 2 }
                if (digest?.stats.edits ?? 0) > 0 || !filesTouched.isEmpty { return 1 }
                return 0
            }
        }
        switch status {
        case .running: return activeTools.isEmpty ? 0 : 2
        case .idle, .ended: return 3
        default: return filesTouched.isEmpty ? 0 : 1
        }
    }

    public var stageRingProgress: Double {
        if isCompletedState { return 1.0 }
        if let frac = run?.effectiveProgressFraction {
            if status == .stale { return max(0.12, min(0.35, frac)) }
            return max(0.06, min(1.0, frac))
        }
        switch status {
        case .waitingInput: return 0.78
        case .error: return 0.38
        case .idle, .ended: return 1.0
        case .stale: return 0.25
        case .running:
            switch stageStepIndex {
            case 0: return 0.28
            case 1: return 0.56
            case 2: return 0.82
            default: return 0.94
            }
        }
    }

    public var stagePhaseLabel: String {
        switch status {
        case .waitingInput:
            return digest?.phase == .waitingAnswer ? "ANSWER" : "APPROVE"
        case .error: return "ERROR"
        case .idle: return hasCompletedWork ? "DONE" : "READY"
        case .stale: return run != nil ? "STALLED" : "STALE"
        case .ended: return "DONE"
        case .running:
            if let r = run {
                if let tot = r.iterationTotal, tot > 0 { return "ITERATION" }
                if let k = r.kind { return k.label }
                return "LIVE"
            }
            if let badge = digest?.phase.badge { return badge }
            return activeTools.isEmpty ? "LIVE" : "TOOL"
        }
    }

    public var stageCaptionLine: String {
        if let pulse = run?.pulse?.trimmingCharacters(in: .whitespacesAndNewlines), !pulse.isEmpty {
            return pulse
        }
        switch status {
        case .waitingInput:
            if let h = digest?.headline, !h.isEmpty { return h }
            if let msg = waiting?.messagePreview, !msg.isEmpty { return msg }
            return "Needs your approval"
        case .error:
            if let h = digest?.headline, !h.isEmpty { return h }
            if let err = lastError, !err.isEmpty { return err }
            return "Blocked by error"
        case .running:
            if let h = digest?.headline, !h.isEmpty { return h }
            return primaryActivityLine
        case .idle, .ended:
            if let receipt = missionReceiptLine {
                return receipt
            }
            if (lastOutcomeDetail?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ?? true),
               let preview = lastOutcomePreview?.trimmingCharacters(in: .whitespacesAndNewlines),
               !preview.isEmpty
            {
                return preview
            }
            let files = max(digest?.stats.filesEdited ?? 0, repoFilesTouchedCount)
            if files > 0 {
                return files == 1 ? "1 file updated" : "\(files) files updated"
            }
            if let h = digest?.headline, !h.isEmpty, h.lowercased() != "idle" {
                return h
            }
            return "Standing by"
        case .stale:
            return run != nil
                ? "No recent activity — check the tool running this agent on your computer."
                : "Inactive session"
        }
    }

    public var stageSubtitle: String {
        [stageSubtitleAgent, stageSubtitleBranch, stageSubtitleModel]
            .compactMap { $0 }
            .joined(separator: " · ")
    }

    public var dockLabel: String {
        displayTitle
    }

    public func smartDockLabel(in allSessions: [SessionSnapshot]) -> String {
        let base = displayTitle
        let dupes = allSessions.filter { $0.displayTitle.caseInsensitiveCompare(base) == .orderedSame }
        if dupes.count <= 1 { return base }
        if let node = run?.currentNode, !node.isEmpty { return "\(base) · \(node)" }
        if let branch = gitBranch, !branch.isEmpty,
           dupes.filter({ $0.gitBranch?.caseInsensitiveCompare(branch) == .orderedSame }).count == 1 {
            return "\(base) · \(branch)"
        }
        if let idx = dupes.firstIndex(where: { $0.sessionKey == sessionKey }) {
            return "\(base) #\(idx + 1)"
        }
        return base
    }

    public var timerAnchorMs: Int64 {
        switch status {
        case .waitingInput:
            if let s = waiting?.sinceMs, s > 0 { return s }
            return statusChangedAtMs > 0 ? statusChangedAtMs : lastEventAtMs
        case .running:
            if let s = activeTools.last?.startedAtMs, s > 0 { return s }
            return statusChangedAtMs > 0 ? statusChangedAtMs : lastEventAtMs
        default:
            return lastEventAtMs > 0 ? lastEventAtMs : statusChangedAtMs
        }
    }

    public var hasCompletedWork: Bool {
        (status == .idle || status == .ended) &&
            (!filesTouched.isEmpty || (digest?.stats.edits ?? 0) > 0 || (digest?.stats.commands ?? 0) > 0)
    }

    public var displayBadge: String {
        if status == .running, let d = digest { return d.phase.badge }
        if status == .running && !activeTools.isEmpty { return "TOOL" }
        return status.badge
    }

    public var runningSubagentsCount: Int {
        activeSubagents.filter(\.isActive).count
    }

    public var finishedSubagentsCount: Int {
        activeSubagents.count - runningSubagentsCount
    }

    public var subagentFlightPill: String? {
        guard !activeSubagents.isEmpty else { return nil }
        let total = activeSubagents.count
        let finished = finishedSubagentsCount
        return finished > 0 ? "\(finished)/\(total) SUB" : "\(total) SUB"
    }

    public var completedStepsCount: Int {
        planSteps.filter {
            $0.state.caseInsensitiveCompare("done") == .orderedSame
                || $0.state.caseInsensitiveCompare("skipped") == .orderedSame
        }.count
    }

    public var activeStepsCount: Int {
        planSteps.filter { $0.state.caseInsensitiveCompare("active") == .orderedSame }.count
    }

    public var hasFailedSteps: Bool {
        planSteps.contains { $0.state.caseInsensitiveCompare("error") == .orderedSame }
    }

    public var stepProgressFraction: Double? {
        guard !planSteps.isEmpty else { return nil }
        let raw = (Double(completedStepsCount) + 0.5 * Double(activeStepsCount)) / Double(planSteps.count)
        return max(0.06, min(1.0, raw))
    }

    public var activeStepHeadline: String? {
        let activeLabels = planSteps
            .filter { $0.state.caseInsensitiveCompare("active") == .orderedSame }
            .map { $0.label.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        guard let first = activeLabels.first else { return nil }
        if activeLabels.count >= 2 {
            let suffix = " (+\(activeLabels.count - 1))"
            if first.utf16.count + suffix.utf16.count <= 80 {
                return "\(first)\(suffix)"
            }
        }
        return first
    }

    public var hasChecklistSteps: Bool {
        !planSteps.isEmpty && (run?.nodes.isEmpty ?? true)
    }

    public func compactPlanSteps(limit: Int) -> [RunNode] {
        guard limit > 0, !planSteps.isEmpty else { return [] }
        if planSteps.count <= limit { return planSteps }

        func isError(_ n: RunNode) -> Bool { n.state.caseInsensitiveCompare("error") == .orderedSame }
        func isActive(_ n: RunNode) -> Bool { n.state.caseInsensitiveCompare("active") == .orderedSame }
        func isDone(_ n: RunNode) -> Bool {
            n.state.caseInsensitiveCompare("done") == .orderedSame
                || n.state.caseInsensitiveCompare("skipped") == .orderedSame
        }
        func isPending(_ n: RunNode) -> Bool { !isError(n) && !isActive(n) && !isDone(n) }

        var selected = Set<Int>()
        func tryAdd(_ idx: Int) {
            if idx >= 0, idx < planSteps.count, selected.count < limit {
                selected.insert(idx)
            }
        }

        // 1. All error steps
        for i in planSteps.indices where isError(planSteps[i]) {
            tryAdd(i)
        }
        // 2. All active steps
        for i in planSteps.indices where isActive(planSteps[i]) {
            tryAdd(i)
        }
        // 3. Immediately preceding done/skipped step
        let firstFocusIdx = planSteps.firstIndex { isActive($0) || isError($0) }
        if let focus = firstFocusIdx {
            if let prevDone = (0..<focus).reversed().first(where: { isDone(planSteps[$0]) }) {
                tryAdd(prevDone)
            }
        } else if let lastDone = planSteps.lastIndex(where: { isDone($0) }) {
            tryAdd(lastDone)
        }
        // 4. Immediately following pending step
        let lastFocusIdx = planSteps.lastIndex(where: { isActive($0) || isError($0) })
            ?? planSteps.lastIndex(where: { isDone($0) })
            ?? -1
        if lastFocusIdx + 1 < planSteps.count,
           let nextPending = ((lastFocusIdx + 1)..<planSteps.count).first(where: { isPending(planSteps[$0]) })
        {
            tryAdd(nextPending)
        } else if let anyPending = planSteps.firstIndex(where: { isPending($0) }) {
            tryAdd(anyPending)
        }

        // Fill remaining window slots: upcoming pending, then recent done, then any remaining
        if selected.count < limit, lastFocusIdx + 1 < planSteps.count {
            for i in (lastFocusIdx + 1)..<planSteps.count where isPending(planSteps[i]) {
                tryAdd(i)
            }
        }
        if selected.count < limit {
            let doneSearchEnd = firstFocusIdx ?? planSteps.count
            if doneSearchEnd > 0 {
                for i in (0..<doneSearchEnd).reversed() where isDone(planSteps[i]) {
                    tryAdd(i)
                }
            }
        }
        if selected.count < limit {
            for i in planSteps.indices {
                tryAdd(i)
            }
        }

        return selected.sorted().map { planSteps[$0] }
    }

    public var instrumentCompactStat: String {
        if status == .waitingInput { return "WAIT" }
        if status == .error { return "ERR" }
        if status == .stale { return "STALE" }
        if isCompletedState { return "DONE" }
        if let cur = run?.iterationCurrent, let tot = run?.iterationTotal, tot > 0 {
            return "\(cur)/\(tot)"
        }
        if let pct = run?.progressPct {
            return "\(max(0, min(100, pct)))%"
        }
        if status == .running && runningSubagentsCount > 0 {
            return runningSubagentsCount == 1 ? "SUB" : "SUB · \(runningSubagentsCount)"
        }
        return displayBadge
    }

    public var instrumentStages: [InstrumentStage] {
        let customNodes = run?.nodes ?? []
        if !customNodes.isEmpty {
            return customNodes.prefix(5).map { node in
                let lower = node.state.lowercased()
                let normalized: String
                if isCompletedState {
                    normalized = "done"
                } else if lower == "error" {
                    normalized = "error"
                } else if lower == "done" {
                    normalized = "done"
                } else if lower == "active" {
                    normalized = status == .error ? "error" : "active"
                } else {
                    normalized = "pending"
                }
                return InstrumentStage(label: node.label, state: normalized)
            }
        }
        if let r = run, let tot = r.iterationTotal, tot > 0 {
            let labels = ["Init", "Loop", "Check", "Done"]
            let frac = r.effectiveProgressFraction ?? 0.0
            let activeIdx: Int
            if isCompletedState {
                activeIdx = 4
            } else if frac >= 0.85 {
                activeIdx = 2
            } else if frac >= 0.10 {
                activeIdx = 1
            } else {
                activeIdx = 0
            }
            return labels.enumerated().map { idx, label in
                let st: String
                if isCompletedState || idx < activeIdx {
                    st = "done"
                } else if idx == activeIdx {
                    st = status == .error ? "error" : "active"
                } else {
                    st = "pending"
                }
                return InstrumentStage(label: label, state: st)
            }
        }
        return StageStep.allCases.enumerated().map { idx, step in
            let st: String
            if isCompletedState || idx < stageStepIndex {
                st = "done"
            } else if idx == stageStepIndex {
                st = status == .error ? "error" : "active"
            } else {
                st = "pending"
            }
            return InstrumentStage(label: step.label, state: st)
        }
    }

    public var instrumentFacts: [InstrumentFact] {
        var out: [InstrumentFact] = []
        func addUnique(_ label: String, _ value: String) {
            let cl = label.trimmingCharacters(in: .whitespacesAndNewlines)
            let cv = value.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !cl.isEmpty, !cv.isEmpty else { return }
            if !out.contains(where: { $0.label.caseInsensitiveCompare(cl) == .orderedSame }) {
                out.append(InstrumentFact(label: cl, value: cv))
            }
        }

        // 1. Custom run.metrics (up to 3) / Progress
        if let metrics = run?.metrics, !metrics.isEmpty {
            for k in metrics.keys.sorted().prefix(3) {
                if let v = metrics[k] {
                    addUnique(k.replacingOccurrences(of: "_", with: " "), v)
                }
            }
        }

        if out.count < 3 {
            if let cur = run?.iterationCurrent, let tot = run?.iterationTotal, tot > 0 {
                let pct = Int((Double(max(0, min(cur, tot))) / Double(tot)) * 100.0)
                addUnique("Progress", "\(pct)%")
            } else if let pct = run?.progressPct {
                addUnique("Progress", "\(max(0, min(100, pct)))%")
            }
        }

        // 1b. STEPS when plan_steps is present
        if out.count < 3 && !planSteps.isEmpty {
            addUnique("Steps", "\(completedStepsCount)/\(planSteps.count)")
        }

        // 2. FILES (Repo files only via classifyTouchedPath or digest.stats.filesEdited)
        let files = max(digest?.stats.filesEdited ?? 0, repoFilesTouchedCount)
        if out.count < 3 && files > 0 {
            addUnique("Files", files == 1 ? "1 edited" : "\(files) edited")
        }

        // 2b. LINES (agent-reported totals)
        if out.count < 3, let lines = lineTotals {
            if !out.contains(where: { $0.label.caseInsensitiveCompare("Lines") == .orderedSame }) {
                out.append(InstrumentFact(label: "Lines", value: lines.displayText, accessibilityLabel: lines.accessibilityLabel))
            }
        }

        // 3. TOOLS / Active
        let ops = (digest?.stats.reads ?? 0) + (digest?.stats.edits ?? 0) + (digest?.stats.commands ?? 0)
        if out.count < 3 && ops > 0 {
            addUnique("Tools", ops == 1 ? "1 call" : "\(ops) calls")
        } else if out.count < 3, let active = activeTools.last {
            addUnique("Active", active.name)
        }

        // 4. TIME on completed state when duration >= 1s
        if out.count < 3 && isCompletedState {
            let durMs = lastTurnDurationMs ?? (activeMs > 0 ? activeMs : nil)
            if let durMs, durMs >= 1000 {
                addUnique("Time", formatFlightDuration(durMs))
            }
        }

        // 5. SUBAGENTS when present
        if out.count < 3 && !activeSubagents.isEmpty {
            let total = activeSubagents.count
            let finished = finishedSubagentsCount
            let running = runningSubagentsCount
            let subVal = finished > 0 ? "\(finished)/\(total) done" : "\(running) active"
            addUnique("Subagents", subVal)
        }

        // 6. TURN
        if out.count < 3 && turnSeq > 0 {
            addUnique("Turn", "#\(turnSeq)")
        }

        // 7. NODE
        if out.count < 3, let node = run?.currentNode?.trimmingCharacters(in: .whitespacesAndNewlines), !node.isEmpty {
            addUnique("Node", node)
        }

        // 8. BRANCH (only if long > 24 chars and truncated in subtitle, or subtitle didn't show gitBranch)
        if out.count < 3, let branch = gitBranch?.trimmingCharacters(in: .whitespacesAndNewlines), !branch.isEmpty {
            let shownInSubtitle = stageSubtitleBranch == branch
            if !shownInSubtitle || branch.count > 24 {
                addUnique("Branch", branch)
            }
        }

        // 9. Fallbacks
        if out.count < 3 {
            addUnique("Harness", stageSubtitleAgent)
        }
        if out.count < 3 {
            addUnique("Phase", stagePhaseLabel)
        }
        if out.count < 3 {
            addUnique("Surface", surface.displayName)
        }
        return Array(out.prefix(3))
    }

    public var instrumentTrail: [InstrumentTrailItem] {
        var out: [InstrumentTrailItem] = []
        func addUnique(_ tag: String, _ title: String?, detail: String? = nil, isAlert: Bool = false) {
            guard let cleanTitle = title?.trimmingCharacters(in: .whitespacesAndNewlines), !cleanTitle.isEmpty else {
                return
            }
            let cleanDetail: String? = {
                guard let d = detail?.trimmingCharacters(in: .whitespacesAndNewlines),
                      !d.isEmpty,
                      d.caseInsensitiveCompare(cleanTitle) != .orderedSame
                else { return nil }
                return d
            }()
            if !out.contains(where: { $0.title.caseInsensitiveCompare(cleanTitle) == .orderedSame }) {
                out.append(InstrumentTrailItem(tag: tag, title: cleanTitle, detail: cleanDetail, isAlert: isAlert))
            }
        }

        let explicitGoal = digest?.goal?.trimmingCharacters(in: .whitespacesAndNewlines).nilIfEmpty
        let initialGoalTrimmed = initialGoal?.trimmingCharacters(in: .whitespacesAndNewlines).nilIfEmpty

        if isCompletedState {
            let hasOutcomeDetail = !(lastOutcomeDetail?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ?? true)
            if !hasOutcomeDetail, let outPrev = lastOutcomePreview?.trimmingCharacters(in: .whitespacesAndNewlines), !outPrev.isEmpty {
                addUnique("OUT", outPrev)
            }
            if let goal = explicitGoal {
                addUnique("GOAL", goal, detail: digest?.detail)
            } else if let initGoal = initialGoalTrimmed {
                addUnique("GOAL", initGoal)
            } else if let prompt = lastPromptPreview?.trimmingCharacters(in: .whitespacesAndNewlines), !prompt.isEmpty {
                addUnique("TASK", prompt)
            }
            let showcase = prioritizedShowcaseFiles
            if !showcase.isEmpty {
                let topFiles = showcase.prefix(2).map { classifyTouchedPath($0).fileName }.joined(separator: ", ")
                let extra = showcase.count > 2 ? "+\(showcase.count - 2) more" : nil
                addUnique("FILE", topFiles, detail: extra)
            }
            if out.isEmpty {
                if let pulse = run?.pulse?.trimmingCharacters(in: .whitespacesAndNewlines), !pulse.isEmpty {
                    addUnique("PULSE", pulse, detail: run?.currentNode)
                } else {
                    addUnique("DONE", missionReceiptLine ?? "Turn finished")
                }
            }
            return Array(out.prefix(3))
        }

        switch status {
        case .waitingInput:
            let msg = waiting?.messagePreview?.trimmingCharacters(in: .whitespacesAndNewlines).nilIfEmpty
                ?? waiting?.toolName.map { "Approve \($0)" }
                ?? "Waiting for input on Mac"
            addUnique("WAIT", msg, detail: waiting?.targetSummary, isAlert: true)
        case .error:
            let err = lastError?.trimmingCharacters(in: .whitespacesAndNewlines).nilIfEmpty
                ?? digest?.headline.trimmingCharacters(in: .whitespacesAndNewlines).nilIfEmpty
                ?? "Blocked by error"
            addUnique("ERR", err, detail: lastToolSummary, isAlert: true)
        default:
            if let t = activeTools.last {
                addUnique("NOW", t.name, detail: t.targetSummary)
            } else if let pulse = run?.pulse?.trimmingCharacters(in: .whitespacesAndNewlines), !pulse.isEmpty {
                addUnique("PULSE", pulse, detail: run?.currentNode)
            }
        }

        if let tool = lastToolSummary?.trimmingCharacters(in: .whitespacesAndNewlines), !tool.isEmpty {
            let dur: String? = lastToolDurationMs.flatMap { ms in
                guard ms > 0 else { return nil }
                return ms >= 1000 ? "\(ms / 1000)s" : "\(ms)ms"
            }
            addUnique("LAST", tool, detail: dur)
        }

        let hasOutcomeDetail = !(lastOutcomeDetail?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ?? true)
        if let goal = explicitGoal {
            addUnique("GOAL", goal, detail: digest?.detail)
        } else if let initGoal = initialGoalTrimmed {
            addUnique("GOAL", initGoal)
        } else if !hasOutcomeDetail, let outPrev = lastOutcomePreview?.trimmingCharacters(in: .whitespacesAndNewlines), !outPrev.isEmpty {
            addUnique("OUT", outPrev)
        } else if let prompt = lastPromptPreview?.trimmingCharacters(in: .whitespacesAndNewlines), !prompt.isEmpty {
            addUnique("TASK", prompt)
        }

        let showcase = prioritizedShowcaseFiles
        if !showcase.isEmpty {
            let topFiles = showcase.prefix(2).map { classifyTouchedPath($0).fileName }.joined(separator: ", ")
            let extra = showcase.count > 2 ? "+\(showcase.count - 2) more" : nil
            addUnique("FILE", topFiles, detail: extra)
        }

        if out.isEmpty {
            addUnique("LIVE", "Connected to \(stageSubtitleAgent)", detail: "Listening for activity")
        }
        return Array(out.prefix(3))
    }
}

private extension String {
    var nilIfEmpty: String? {
        isEmpty ? nil : self
    }
}

public struct CanonicalEvent: Codable, Hashable, Identifiable, Sendable {
    public let id: Int64?
    public let seq: Int64
    public let timestampMs: Int64
    public let kindType: String
    public let summaryLine: String
    public let durationMs: Int64?
    public let isError: Bool

    public var stableId: String {
        if let id { return "id:\(id)" }
        return "seq:\(seq):\(timestampMs)"
    }

    enum CodingKeys: String, CodingKey {
        case id, seq, kind
        case timestampMs = "timestamp_ms"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.id = try c.decodeIfPresent(Int64.self, forKey: .id)
        self.seq = try c.decodeIfPresent(Int64.self, forKey: .seq) ?? 0
        self.timestampMs = try c.decodeIfPresent(Int64.self, forKey: .timestampMs) ?? 0
        let kindObj = (try? c.decode([String: AnyCodableValue].self, forKey: .kind)) ?? [:]

        func str(_ k: String) -> String? {
            if case .string(let v) = kindObj[k], !v.isEmpty { return v }
            return nil
        }

        let kt = str("type") ?? "event"
        self.kindType = kt

        if case .int(let d) = kindObj["duration_ms"] {
            self.durationMs = d
        } else {
            self.durationMs = nil
        }

        let okFalse: Bool = {
            if case .bool(let b) = kindObj["ok"] { return !b }
            return false
        }()
        let errStr = str("error_summary")
        self.isError = ((kt == "tool_finished" || kt == "subagent_finished") && okFalse) || errStr != nil

        switch kt {
        case "session_started":
            self.summaryLine = "Session started"
        case "turn_started":
            self.summaryLine = str("prompt_preview") ?? "New turn started"
        case "tool_started":
            let tool = str("tool_name") ?? "Tool"
            self.summaryLine = str("target_summary").map { "\(tool) → \($0)" } ?? tool
        case "tool_finished":
            let tool = str("tool_name") ?? "Tool"
            let base = str("target_summary").map { "\(tool) → \($0)" } ?? tool
            self.summaryLine = errStr.map { "\(base) · \($0)" } ?? base
        case "waiting_for_input":
            if let t = str("tool_name"), let tgt = str("target_summary") {
                self.summaryLine = "Waiting: \(t) → \(tgt)"
            } else if let m = str("message_preview") {
                self.summaryLine = "Waiting: \(m)"
            } else {
                self.summaryLine = "Waiting for input"
            }
        case "subagent_started":
            self.summaryLine = "Subagent: \(str("label") ?? "spawned")"
        case "subagent_finished":
            self.summaryLine = okFalse ? "Subagent failed" : "Subagent finished"
        case "turn_finished":
            self.summaryLine = errStr ?? str("outcome_preview") ?? "Turn finished"
        case "session_ended":
            self.summaryLine = "Session ended"
        default:
            self.summaryLine = kt.replacingOccurrences(of: "_", with: " ")
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encodeIfPresent(id, forKey: .id)
        try c.encode(seq, forKey: .seq)
        try c.encode(timestampMs, forKey: .timestampMs)
    }
}

public enum AnyCodableValue: Decodable, Hashable, Sendable {
    case string(String)
    case int(Int64)
    case double(Double)
    case bool(Bool)
    case null
    case other

    public init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() { self = .null; return }
        if let b = try? c.decode(Bool.self) { self = .bool(b); return }
        if let i = try? c.decode(Int64.self) { self = .int(i); return }
        if let d = try? c.decode(Double.self) { self = .double(d); return }
        if let s = try? c.decode(String.self) { self = .string(s); return }
        self = .other
    }
}

public struct HostInfo: Codable, Hashable, Sendable {
    public let name: String
    public let daemonEpoch: String
    public let seq: Int64
    public let version: String
    public let power: HostPowerState?

    enum CodingKeys: String, CodingKey {
        case name, seq, version, power
        case daemonEpoch = "daemon_epoch"
    }

    public init(
        name: String = "This Mac",
        daemonEpoch: String = "",
        seq: Int64 = 0,
        version: String = "",
        power: HostPowerState? = nil
    ) {
        self.name = name
        self.daemonEpoch = daemonEpoch
        self.seq = seq
        self.version = version
        self.power = power
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.name = try c.decodeIfPresent(String.self, forKey: .name) ?? "This Mac"
        self.daemonEpoch = try c.decodeIfPresent(String.self, forKey: .daemonEpoch) ?? ""
        self.seq = try c.decodeIfPresent(Int64.self, forKey: .seq) ?? 0
        self.version = try c.decodeIfPresent(String.self, forKey: .version) ?? ""
        self.power = try c.decodeIfPresent(HostPowerState.self, forKey: .power)
    }
}

public struct MissionSummary: Codable, Hashable, Sendable {
    public let running: Int
    public let waiting: Int
    public let error: Int
    public let idle: Int
    public let stale: Int
    public let ended: Int
    public let total: Int

    public init(running: Int = 0, waiting: Int = 0, error: Int = 0, idle: Int = 0, stale: Int = 0, ended: Int = 0, total: Int = 0) {
        self.running = running
        self.waiting = waiting
        self.error = error
        self.idle = idle
        self.stale = stale
        self.ended = ended
        self.total = total
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.running = try c.decodeIfPresent(Int.self, forKey: .running) ?? 0
        self.waiting = try c.decodeIfPresent(Int.self, forKey: .waiting) ?? 0
        self.error = try c.decodeIfPresent(Int.self, forKey: .error) ?? 0
        self.idle = try c.decodeIfPresent(Int.self, forKey: .idle) ?? 0
        self.stale = try c.decodeIfPresent(Int.self, forKey: .stale) ?? 0
        self.ended = try c.decodeIfPresent(Int.self, forKey: .ended) ?? 0
        self.total = try c.decodeIfPresent(Int.self, forKey: .total) ?? 0
    }
}

public struct AttentionItem: Codable, Hashable, Sendable {
    public let sessionKey: String
    public let agent: String
    public let projectName: String
    public let status: SessionStatus
    public let headline: String
    public let detail: String?
    public let sinceMs: Int64
    public let muted: Bool

    enum CodingKeys: String, CodingKey {
        case sessionKey = "session_key"
        case agent, status, headline, detail, muted
        case projectName = "project_name"
        case sinceMs = "since_ms"
    }
}

public struct MissionControlState: Equatable, Sendable {
    public var host: HostInfo = HostInfo()
    public var summary: MissionSummary = MissionSummary()
    public var attention: [AttentionItem] = []
    public var sessions: [String: SessionSnapshot] = [:]
    public var order: [String] = []
    public var quotas: [AgentQuota] = []
    public var flightLog: DailyFlightLog = DailyFlightLog()
    public var isInitialLoaded: Bool = false

    public init() {}

    public func visibleQuotas(nowMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)) -> [AgentQuota] {
        quotas.compactMap { q in
            let active = q.visibleWindows(nowMs: nowMs)
            return active.isEmpty ? nil : AgentQuota(agent: q.agent, windows: active, updatedAtMs: q.updatedAtMs)
        }
    }

    public var orderedSessions: [SessionSnapshot] {
        let byOrder = order.compactMap { sessions[$0] }
        let seen = Set(order)
        let remainder = sessions.values
            .filter { !seen.contains($0.sessionKey) }
            .sorted { a, b in
                if a.pinned != b.pinned { return a.pinned }
                if a.status.priority != b.status.priority { return a.status.priority < b.status.priority }
                return a.lastEventAtMs > b.lastEventAtMs
            }
        return byOrder + remainder
    }

    public var stageSessions: [SessionSnapshot] {
        let live = orderedSessions.filter {
            $0.status == .waitingInput ||
                $0.status == .running ||
                $0.status == .idle ||
                ($0.status == .ended && $0.run != nil) ||
                $0.pinned
        }
        let pool = live.isEmpty ? orderedSessions : live
        return pool.sorted { a, b in
            let aWait = a.status == .waitingInput && !a.muted
            let bWait = b.status == .waitingInput && !b.muted
            if aWait != bWait { return aWait }
            if a.pinned != b.pinned { return a.pinned }
            let aRun = a.status == .running
            let bRun = b.status == .running
            if aRun != bRun { return aRun }
            if a.status.priority != b.status.priority { return a.status.priority < b.status.priority }
            return a.lastEventAtMs > b.lastEventAtMs
        }
    }

    public var alertSessions: [SessionSnapshot] {
        orderedSessions
            .filter { $0.status == .waitingInput || $0.status == .error }
            .sorted { a, b in
                let aRank = a.status == .waitingInput ? 0 : 1
                let bRank = b.status == .waitingInput ? 0 : 1
                if aRank != bRank { return aRank < bRank }
                return a.lastEventAtMs > b.lastEventAtMs
            }
    }

    public var dismissibleErrorSessions: [SessionSnapshot] {
        alertSessions.filter(\.canDismiss)
    }

    public var hasUnmutedWaitingAlert: Bool {
        alertSessions.contains { $0.status == .waitingInput && !$0.muted }
    }

    public func inboxItems(
        seenOutcomes: [String: Int64] = [:],
        nowMs: Int64 = 0
    ) -> [InboxItem] {
        var items: [InboxItem] = []
        var claimed = Set<String>()

        for session in orderedSessions where session.status == .waitingInput {
            items.append(
                InboxItem(
                    session: session,
                    tier: .waitingDecision,
                    inlineLowRiskEligible: isLowRiskInlineEligible(session)
                )
            )
            claimed.insert(session.sessionKey)
        }

        for session in orderedSessions where !claimed.contains(session.sessionKey) {
            let isErrorOrHandoff = session.status == .error ||
                (nowMs > 0 && session.proactiveHandoffSignal(quotas: quotas, nowMs: nowMs) != nil) ||
                (nowMs == 0 && session.isQuotaLimitError)
            if isErrorOrHandoff {
                items.append(
                    InboxItem(
                        session: session,
                        tier: .errorOrHandoff,
                        inlineLowRiskEligible: false
                    )
                )
                claimed.insert(session.sessionKey)
            }
        }

        for session in orderedSessions where !claimed.contains(session.sessionKey) {
            if hasUnseenOutcome(session, seenOutcomes: seenOutcomes) {
                items.append(
                    InboxItem(
                        session: session,
                        tier: .unseenOutcome,
                        inlineLowRiskEligible: false
                    )
                )
                claimed.insert(session.sessionKey)
            }
        }

        return items.sorted { a, b in
            if a.tier.sortRank != b.tier.sortRank { return a.tier.sortRank < b.tier.sortRank }
            if a.session.pinned != b.session.pinned { return a.session.pinned }
            let aTs = (a.session.waiting?.sinceMs ?? 0) > 0 ? (a.session.waiting?.sinceMs ?? 0) : a.session.lastEventAtMs
            let bTs = (b.session.waiting?.sinceMs ?? 0) > 0 ? (b.session.waiting?.sinceMs ?? 0) : b.session.lastEventAtMs
            if aTs != bTs { return aTs < bTs }
            return a.session.sessionKey < b.session.sessionKey
        }
    }

    public var runningSessions: [SessionSnapshot] {
        orderedSessions
            .filter { $0.status == .running }
            .sorted { a, b in
                if a.pinned != b.pinned { return a.pinned }
                if a.lastEventAtMs != b.lastEventAtMs { return a.lastEventAtMs > b.lastEventAtMs }
                return a.sessionKey < b.sessionKey
            }
    }

    public func recentCompletedSessions(seenOutcomes: [String: Int64] = [:]) -> [SessionSnapshot] {
        orderedSessions
            .filter {
                ($0.isCompletedState || $0.status == .idle || $0.status == .ended) &&
                    !hasUnseenOutcome($0, seenOutcomes: seenOutcomes)
            }
            .sorted { a, b in
                if a.lastEventAtMs != b.lastEventAtMs { return a.lastEventAtMs > b.lastEventAtMs }
                return a.sessionKey < b.sessionKey
            }
    }

    public var pendingDecisionSessions: [SessionSnapshot] {
        orderedSessions
            .filter { $0.status == .waitingInput }
            .sorted { a, b in
                if a.pinned != b.pinned { return a.pinned }
                let aTs = (a.waiting?.sinceMs ?? 0) > 0 ? (a.waiting?.sinceMs ?? 0) : a.lastEventAtMs
                let bTs = (b.waiting?.sinceMs ?? 0) > 0 ? (b.waiting?.sinceMs ?? 0) : b.lastEventAtMs
                if aTs != bTs { return aTs < bTs }
                return a.sessionKey < b.sessionKey
            }
    }
}

public enum InboxTier: String, Hashable, Sendable {
    case waitingDecision
    case errorOrHandoff
    case unseenOutcome

    public var sortRank: Int {
        switch self {
        case .waitingDecision: return 0
        case .errorOrHandoff: return 1
        case .unseenOutcome: return 2
        }
    }
}

public struct InboxItem: Equatable, Hashable, Identifiable, Sendable {
    public var id: String { session.sessionKey }
    public let session: SessionSnapshot
    public let tier: InboxTier
    public let inlineLowRiskEligible: Bool

    public init(session: SessionSnapshot, tier: InboxTier, inlineLowRiskEligible: Bool = false) {
        self.session = session
        self.tier = tier
        self.inlineLowRiskEligible = inlineLowRiskEligible
    }
}

public let maxSeenOutcomes: Int = 200

public func isLowRiskInlineEligible(_ session: SessionSnapshot) -> Bool {
    guard session.status == .waitingInput, !session.muted else { return false }
    guard let gate = session.waiting?.gate else { return false }
    guard gate.remoteAllowed, gate.riskLevel == .low else { return false }
    guard gate.questions.isEmpty, gate.kind != .planApproval else { return false }
    if let diff = gate.diffPreview?.trimmingCharacters(in: .whitespacesAndNewlines), !diff.isEmpty {
        return false
    }
    let preview = gate.commandPreview.trimmingCharacters(in: .whitespacesAndNewlines)
    return !preview.isEmpty && !preview.contains("\n") && !preview.contains("\r") && preview.count <= 160
}

public func hasUnseenOutcome(_ session: SessionSnapshot, seenOutcomes: [String: Int64]) -> Bool {
    guard session.status != .waitingInput && session.status != .error else { return false }
    guard session.isCompletedState || session.status == .idle else { return false }
    let hasPreview = !(session.lastOutcomePreview?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ?? true)
    let hasDetail = !(session.lastOutcomeDetail?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ?? true)
    let hasOutcome = session.outcomeClosingQuestion != nil || hasPreview || hasDetail
    guard hasOutcome else { return false }
    return seenOutcomes[session.sessionKey] != session.lastEventAtMs
}

public func pruneSeenOutcomes(_ seenOutcomes: [String: Int64], maxEntries: Int = maxSeenOutcomes) -> [String: Int64] {
    guard maxEntries > 0 else { return [:] }
    guard seenOutcomes.count > maxEntries else { return seenOutcomes }
    let sorted = seenOutcomes.sorted { $0.value > $1.value }.prefix(maxEntries)
    return Dictionary(uniqueKeysWithValues: sorted.map { ($0.key, $0.value) })
}

public struct SessionDetailState: Equatable, Sendable {
    public let surfaceId: String
    public let session: SessionSnapshot
    public let events: [CanonicalEvent]
    public let milestones: [Milestone]
}

// MARK: - Admin / Setup API Models

public struct AgentSetupStatus: Codable, Hashable, Identifiable, Sendable {
    public var id: AgentKind { agent }
    public let agent: AgentKind
    public let displayName: String
    public let detected: Bool
    public let hooksInstalled: Bool
    public let configPaths: [String]
    public let detectionHint: String?
    public let bundleIds: [String]
    public let hasGuiApp: Bool

    enum CodingKeys: String, CodingKey {
        case agent, detected
        case displayName = "display_name"
        case hooksInstalled = "hooks_installed"
        case configPaths = "config_paths"
        case detectionHint = "detection_hint"
        case bundleIds = "bundle_ids"
        case hasGuiApp = "has_gui_app"
    }

    public init(
        agent: AgentKind,
        displayName: String,
        detected: Bool,
        hooksInstalled: Bool,
        configPaths: [String],
        detectionHint: String?,
        bundleIds: [String],
        hasGuiApp: Bool = false
    ) {
        self.agent = agent
        self.displayName = displayName
        self.detected = detected
        self.hooksInstalled = hooksInstalled
        self.configPaths = configPaths
        self.detectionHint = detectionHint
        self.bundleIds = bundleIds
        self.hasGuiApp = hasGuiApp
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.agent = try c.decode(AgentKind.self, forKey: .agent)
        self.displayName = try c.decode(String.self, forKey: .displayName)
        self.detected = try c.decodeIfPresent(Bool.self, forKey: .detected) ?? false
        self.hooksInstalled = try c.decodeIfPresent(Bool.self, forKey: .hooksInstalled) ?? false
        self.configPaths = try c.decodeIfPresent([String].self, forKey: .configPaths) ?? []
        self.detectionHint = try c.decodeIfPresent(String.self, forKey: .detectionHint)
        self.bundleIds = try c.decodeIfPresent([String].self, forKey: .bundleIds) ?? []
        self.hasGuiApp = try c.decodeIfPresent(Bool.self, forKey: .hasGuiApp) ?? false
    }
}

public struct HandoffCandidate: Codable, Hashable, Identifiable, Sendable {
    public var id: AgentKind { agent }
    public let agent: AgentKind
    public let displayName: String
    public let bindingWindowLabel: String?
    public let bindingRemainingPct: Int?
    public let quotaUpdatedAtMs: Int64?
    public let exhausted: Bool
    public let supportsGuiFocus: Bool
    public let bundleIds: [String]

    enum CodingKeys: String, CodingKey {
        case agent, exhausted
        case displayName = "display_name"
        case bindingWindowLabel = "binding_window_label"
        case bindingRemainingPct = "binding_remaining_pct"
        case quotaUpdatedAtMs = "quota_updated_at_ms"
        case supportsGuiFocus = "supports_gui_focus"
        case bundleIds = "bundle_ids"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.agent = try c.decode(AgentKind.self, forKey: .agent)
        self.displayName = try c.decode(String.self, forKey: .displayName)
        self.bindingWindowLabel = try c.decodeIfPresent(String.self, forKey: .bindingWindowLabel)
        self.bindingRemainingPct = try c.decodeIfPresent(Int.self, forKey: .bindingRemainingPct)
        self.quotaUpdatedAtMs = try c.decodeIfPresent(Int64.self, forKey: .quotaUpdatedAtMs)
        self.exhausted = try c.decodeIfPresent(Bool.self, forKey: .exhausted) ?? false
        self.supportsGuiFocus = try c.decodeIfPresent(Bool.self, forKey: .supportsGuiFocus) ?? false
        self.bundleIds = try c.decodeIfPresent([String].self, forKey: .bundleIds) ?? []
    }
}

public struct HandoffResponse: Codable, Hashable, Sendable {
    public let ok: Bool
    public let sessionKey: String
    public let sourceAgent: AgentKind
    public let sourceStillRunning: Bool
    public let recommendedTarget: AgentKind?
    public let briefMarkdown: String
    public let candidates: [HandoffCandidate]

    enum CodingKeys: String, CodingKey {
        case ok, candidates
        case sessionKey = "session_key"
        case sourceAgent = "source_agent"
        case sourceStillRunning = "source_still_running"
        case recommendedTarget = "recommended_target"
        case briefMarkdown = "brief_markdown"
    }
}

public struct BridgeStatusSnapshot: Codable, Hashable, Sendable {
    public let enabled: Bool
    public let listening: Bool
    public let bindAddr: String
    public let tlsPort: Int
    public let advertiseMdns: Bool
    public let fingerprintB64Url: String?
    public let hostname: String
    public let lanIps: [String]
    public let tailscaleIps: [String]
    public let hasTailscale: Bool

    enum CodingKeys: String, CodingKey {
        case enabled, listening, hostname
        case bindAddr = "bind_addr"
        case tlsPort = "tls_port"
        case advertiseMdns = "advertise_mdns"
        case fingerprintB64Url = "fingerprint_b64url"
        case lanIps = "lan_ips"
        case tailscaleIps = "tailscale_ips"
        case hasTailscale = "has_tailscale"
    }
}

public struct AgentDiagnostics: Codable, Hashable, Sendable {
    public let acceptedCount: Int
    public let droppedCount: Int
    public let lastDropReason: String?

    enum CodingKeys: String, CodingKey {
        case acceptedCount = "accepted_count"
        case droppedCount = "dropped_count"
        case lastDropReason = "last_drop_reason"
    }
}

public struct SetupStatusResponse: Codable, Hashable, Sendable {
    public let version: String
    public let daemonEpoch: String
    public let uptimeSec: Int64
    public let binaryInstalled: Bool
    public let binaryPath: String
    public let udsOk: Bool
    public let serviceInstalled: Bool
    public let serviceRunning: Bool
    public let agents: [AgentSetupStatus]
    public let bridge: BridgeStatusSnapshot
    public let activeDevicesCount: Int
    public let activeSessionsCount: Int
    public let ingestDiagnostics: [String: AgentDiagnostics]

    enum CodingKeys: String, CodingKey {
        case version, agents, bridge
        case daemonEpoch = "daemon_epoch"
        case uptimeSec = "uptime_sec"
        case binaryInstalled = "binary_installed"
        case binaryPath = "binary_path"
        case udsOk = "uds_ok"
        case serviceInstalled = "service_installed"
        case serviceRunning = "service_running"
        case activeDevicesCount = "active_devices_count"
        case activeSessionsCount = "active_sessions_count"
        case ingestDiagnostics = "ingest_diagnostics"
    }
}

public struct HookActionReport: Codable, Hashable, Sendable {
    public let agent: AgentKind
    public let configPath: String
    public let changed: Bool
    public let note: String

    enum CodingKeys: String, CodingKey {
        case agent, changed, note
        case configPath = "config_path"
    }
}

public struct AdminHooksSyncResponse: Codable, Hashable, Sendable {
    public let ok: Bool
    public let binaryPath: String
    public let reports: [HookActionReport]
    public let agents: [AgentSetupStatus]

    enum CodingKeys: String, CodingKey {
        case ok, reports, agents
        case binaryPath = "binary_path"
    }
}

public struct AdminBridgeConfigResponse: Codable, Hashable, Sendable {
    public let ok: Bool
    public let restartRequired: Bool
    public let bridge: BridgeStatusSnapshot

    enum CodingKeys: String, CodingKey {
        case ok, bridge
        case restartRequired = "restart_required"
    }
}

public struct PairStartResponse: Codable, Hashable, Sendable {
    public let code: String
    public let expiresAtMs: Int64
    public let tlsPort: Int
    public let fingerprintB64Url: String
    public let hosts: [String]
    public let hostname: String
    public let pairingUri: String

    enum CodingKeys: String, CodingKey {
        case code, hosts, hostname
        case expiresAtMs = "expires_at_ms"
        case tlsPort = "tls_port"
        case fingerprintB64Url = "fingerprint_b64url"
        case pairingUri = "pairing_uri"
    }
}

public struct PairedDeviceInfo: Codable, Hashable, Identifiable, Sendable {
    public var id: String { deviceId }
    public let deviceId: String
    public let deviceName: String
    public let platform: String
    public let createdAtMs: Int64
    public let lastSeenMs: Int64
    public let revokedAtMs: Int64?

    enum CodingKeys: String, CodingKey {
        case platform
        case deviceId = "device_id"
        case deviceName = "device_name"
        case createdAtMs = "created_at_ms"
        case lastSeenMs = "last_seen_ms"
        case revokedAtMs = "revoked_at_ms"
    }
}

public struct PairingStatusSnapshot: Codable, Hashable, Sendable {
    public let pending: Bool
    public let expiresAtMs: Int64?
    public let lastPaired: PairedDeviceInfo?

    enum CodingKeys: String, CodingKey {
        case pending
        case expiresAtMs = "expires_at_ms"
        case lastPaired = "last_paired"
    }
}

public struct DevicesListResponse: Codable, Hashable, Sendable {
    public let devices: [PairedDeviceInfo]
}

public struct RuntimeMeta: Codable, Hashable, Sendable {
    public let pid: UInt32
    public let port: Int
    public let version: String
    public let daemonEpoch: String
    public let tlsPort: Int?
    public let tlsFingerprint: String?

    enum CodingKeys: String, CodingKey {
        case pid, port, version
        case daemonEpoch = "daemon_epoch"
        case tlsPort = "tls_port"
        case tlsFingerprint = "tls_fingerprint"
    }
}

public struct RelayStatusResponse: Codable, Hashable, Sendable {
    public let enabled: Bool
    public let url: String
    public let connected: Bool
    public let remoteClients: Int
    public let pushPrivacyMode: Bool
    public let usingCustomUrl: Bool
    public let roomId: String

    enum CodingKeys: String, CodingKey {
        case enabled, url, connected
        case remoteClients = "remote_clients"
        case pushPrivacyMode = "push_privacy_mode"
        case usingCustomUrl = "using_custom_url"
        case roomId = "room_id"
    }
}

public enum TouchedFileClass: String, Hashable, Sendable {
    case repo
    case artifact
    case plan
    case memory
}

public struct ClassifiedTouchedFile: Hashable, Sendable {
    public let rawPath: String
    public let fileName: String
    public let directory: String?
    public let fileClass: TouchedFileClass
    public let badgeLabel: String?

    public init(
        rawPath: String,
        fileName: String,
        directory: String?,
        fileClass: TouchedFileClass,
        badgeLabel: String?
    ) {
        self.rawPath = rawPath
        self.fileName = fileName
        self.directory = directory
        self.fileClass = fileClass
        self.badgeLabel = badgeLabel
    }
}

public func isScratchArtifactPath(_ raw: String) -> Bool {
    let clean = raw.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "\\", with: "/")
    let cleanLow = clean.lowercased()
    if cleanLow.hasPrefix("scratch/") || cleanLow.hasPrefix("./scratch/") {
        return true
    }
    let check = clean.hasPrefix("/") ? clean : "/\(clean)"
    let low = check.lowercased()
    if low.contains("/.gemini/antigravity") && low.contains("/brain/") && low.contains("/scratch/") {
        return true
    }
    if let range = low.range(of: "/.gemini/") {
        return low[range.lowerBound...].contains("/scratch/")
    }
    return false
}

public func classifyTouchedPath(_ raw: String) -> ClassifiedTouchedFile {
    let clean = raw.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "\\", with: "/")
    let parts = clean.split(separator: "/").map(String.init).filter { !$0.isEmpty }
    let fileName = parts.last ?? clean
    let check = clean.hasPrefix("/") ? clean : "/\(clean)"
    let low = check.lowercased()

    if low.contains("/.gemini/antigravity/brain/")
        || low.contains("/.gemini/antigravity-cli/brain/")
        || low.contains("/.gemini/antigravity-ide/brain/")
    {
        return ClassifiedTouchedFile(
            rawPath: raw,
            fileName: fileName,
            directory: nil,
            fileClass: .artifact,
            badgeLabel: "ARTIFACT"
        )
    }

    if low.contains("/.claude/plans/") {
        return ClassifiedTouchedFile(
            rawPath: raw,
            fileName: fileName,
            directory: nil,
            fileClass: .plan,
            badgeLabel: "PLAN"
        )
    }

    let projMarker = "/.claude/projects/"
    if let range = low.range(of: projMarker),
       low[range.upperBound...].contains("/memory/")
    {
        return ClassifiedTouchedFile(
            rawPath: raw,
            fileName: fileName,
            directory: nil,
            fileClass: .memory,
            badgeLabel: "MEMORY"
        )
    }

    let rawParentParts = parts.count > 1 ? Array(parts.dropLast()) : []
    let parentParts = rawParentParts.filter { seg in
        let r = NSRange(seg.startIndex..<seg.endIndex, in: seg)
        return uuidSegmentRegex.firstMatch(in: seg, options: [], range: r) == nil
    }
    let isAbsoluteOrHome = clean.hasPrefix("/")
        || clean.hasPrefix("~/")
        || (clean.count >= 2 && clean[clean.index(clean.startIndex, offsetBy: 1)] == ":")

    let directory: String?
    if parentParts.isEmpty {
        directory = nil
    } else if !isAbsoluteOrHome {
        directory = parentParts.joined(separator: "/")
    } else {
        var stripped = parentParts
        if stripped.first == "~" {
            stripped.removeFirst()
        } else if stripped.count >= 2,
                  stripped[0].caseInsensitiveCompare("Users") == .orderedSame
                    || stripped[0].caseInsensitiveCompare("home") == .orderedSame
        {
            stripped.removeFirst(2)
        } else if let first = stripped.first, first.hasSuffix(":") {
            stripped.removeFirst()
            if stripped.count >= 2, stripped[0].caseInsensitiveCompare("Users") == .orderedSame {
                stripped.removeFirst(2)
            }
        }
        let tail = Array(stripped.suffix(2))
        directory = tail.isEmpty ? nil : tail.joined(separator: "/")
    }

    return ClassifiedTouchedFile(
        rawPath: raw,
        fileName: fileName,
        directory: directory,
        fileClass: .repo,
        badgeLabel: nil
    )
}

private let uuidSegmentRegex = try! NSRegularExpression(
    pattern: "^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$"
)
private let modelProviderPrefixes = ["anthropic/", "openai/", "google/", "models/"]
private let datedSuffixRegex = try! NSRegularExpression(pattern: "([-@]20\\d{6}|-20\\d{2}-\\d{2}-\\d{2})$")
private let claudeFamilyFirstRegex = try! NSRegularExpression(pattern: "^claude-(opus|sonnet|haiku)-(\\d+)(?:[-.](\\d{1,2})(?!\\d))?.*$")
private let claudeVersionFirstRegex = try! NSRegularExpression(pattern: "^claude-(\\d+)(?:[-.](\\d{1,2})(?!\\d))?-(opus|sonnet|haiku).*$")
private let geminiVariantRegex = try! NSRegularExpression(pattern: "^gemini-(\\d+(?:\\.\\d+)?)-(pro|flash).*$")
private let oSeriesRegex = try! NSRegularExpression(pattern: "^o[134]($|[-.].*)$")

public func formatShortModelName(_ raw: String?) -> String? {
    guard let trimmed = raw?.trimmingCharacters(in: .whitespacesAndNewlines), !trimmed.isEmpty else {
        return nil
    }
    var s = trimmed
    let lowStart = s.lowercased()
    for prefix in modelProviderPrefixes where lowStart.hasPrefix(prefix) {
        s = String(s.dropFirst(prefix.count)).trimmingCharacters(in: .whitespacesAndNewlines)
        break
    }
    guard !s.isEmpty else { return nil }
    let fullRange = NSRange(s.startIndex..<s.endIndex, in: s)
    s = datedSuffixRegex.stringByReplacingMatches(in: s, options: [], range: fullRange, withTemplate: "")
    let low = s.lowercased()
    let lowRange = NSRange(low.startIndex..<low.endIndex, in: low)

    func group(_ m: NSTextCheckingResult, _ idx: Int, in str: String) -> String? {
        let r = m.range(at: idx)
        guard r.location != NSNotFound, let sr = Range(r, in: str) else { return nil }
        return String(str[sr])
    }

    if let m = claudeFamilyFirstRegex.firstMatch(in: low, options: [], range: lowRange),
       let fam = group(m, 1, in: low),
       let major = group(m, 2, in: low)
    {
        let capFam = fam.prefix(1).uppercased() + fam.dropFirst()
        if let minor = group(m, 3, in: low), !minor.isEmpty {
            return "\(capFam) \(major).\(minor)"
        }
        return "\(capFam) \(major)"
    }

    if let m = claudeVersionFirstRegex.firstMatch(in: low, options: [], range: lowRange),
       let major = group(m, 1, in: low),
       let fam = group(m, 3, in: low)
    {
        let capFam = fam.prefix(1).uppercased() + fam.dropFirst()
        if let minor = group(m, 2, in: low), !minor.isEmpty {
            return "\(capFam) \(major).\(minor)"
        }
        return "\(capFam) \(major)"
    }

    if low == "gemini-4" || low.hasPrefix("gemini-4-") {
        return "Gemini 4"
    }
    if low.hasPrefix("gemini-2.5-pro") {
        return "Gemini 2.5 Pro"
    }
    if low.hasPrefix("gemini-2.5-flash") {
        return "Gemini 2.5 Flash"
    }
    if let m = geminiVariantRegex.firstMatch(in: low, options: [], range: lowRange),
       let ver = group(m, 1, in: low),
       let tier = group(m, 2, in: low)
    {
        let capTier = tier.prefix(1).uppercased() + tier.dropFirst()
        return String("Gemini \(ver) \(capTier)".prefix(18)).trimmingCharacters(in: .whitespaces)
    }

    if low.hasPrefix("gpt-") {
        let rest = String(s.dropFirst(4)).trimmingCharacters(in: .whitespacesAndNewlines)
        if rest.isEmpty { return "GPT" }
        return String("GPT-\(rest)".prefix(18)).trimmingCharacters(in: CharacterSet(charactersIn: "- "))
    }

    if oSeriesRegex.firstMatch(in: low, options: [], range: lowRange) != nil {
        return String(low.prefix(18)).trimmingCharacters(in: CharacterSet(charactersIn: "- "))
    }

    let tokens = s
        .replacingOccurrences(of: "_", with: " ")
        .replacingOccurrences(of: "-", with: " ")
        .split(separator: " ")
        .map { sub -> String in
            let token = String(sub)
            if let first = token.first, first.isLetter, !token.contains(where: \.isUppercase) {
                return first.uppercased() + token.dropFirst()
            }
            return token
        }
    let cleaned = tokens.joined(separator: " ").trimmingCharacters(in: .whitespacesAndNewlines)
    guard !cleaned.isEmpty else { return nil }
    return String(cleaned.prefix(18)).trimmingCharacters(in: CharacterSet(charactersIn: "- "))
}

public func formatAgentDisplayName(
    rawAgent: String,
    surface: AgentSurface? = nil,
    harnessName: String? = nil
) -> String {
    if let h = harnessName?.trimmingCharacters(in: .whitespacesAndNewlines), !h.isEmpty {
        return h
    }
    let norm = rawAgent.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    if let kind = AgentKind(rawValue: norm) {
        if kind == .grok && surface != .cli {
            return "Cursor"
        }
        return kind.displayName
    }
    switch norm {
    case "cursor": return "Cursor"
    case "grok_build", "grok build": return "Grok Build"
    case "gemini_cli", "gemini cli": return "Gemini CLI"
    case "opencode", "open_code": return "OpenCode"
    case "antigravity": return "Antigravity"
    case "claude": return "Claude"
    case "codex": return "Codex"
    case "windsurf": return "Windsurf"
    case "cline": return "Cline"
    default:
        let trimmed = rawAgent.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? "Agent" : trimmed
    }
}

public func shortenFilePath(_ raw: String) -> String {
    let clean = raw.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "\\", with: "/")
    let parts = clean.split(separator: "/").map(String.init)
    if parts.isEmpty { return clean }
    if parts.count == 1 { return parts[0] }
    return "\(parts[parts.count - 2])/\(parts[parts.count - 1])"
}

private let outcomeTruncatedRegex = try! NSRegularExpression(pattern: #"\r?\n?<truncated\s+\d+\s+bytes>\r?\n?"#)
private let outcomeMdLinkRegex = try! NSRegularExpression(pattern: #"\[([^\[\]\n]+)\]\(([^)\s]+)\)"#)

private func replaceRegex(_ regex: NSRegularExpression, in text: String, template: String) -> String {
    let range = NSRange(text.startIndex..<text.endIndex, in: text)
    return regex.stringByReplacingMatches(in: text, options: [], range: range, withTemplate: template)
}

private func isUnicodeLetterOrDigit(_ ch: Character) -> Bool {
    ch.unicodeScalars.allSatisfy { CharacterSet.alphanumerics.contains($0) }
}

private func stripInlineMarkdownPlain(_ line: String) -> String {
    let unlinked = replaceRegex(outcomeMdLinkRegex, in: line, template: "$1")
    let chars = Array(unlinked)
    let len = chars.count
    var out = ""
    out.reserveCapacity(unlinked.count)
    var i = 0
    while i < len {
        let c = chars[i]
        if c == "`" {
            if let end = ((i + 1)..<len).first(where: { chars[$0] == "`" }), end > i + 1 {
                out.append(contentsOf: chars[(i + 1)..<end])
                i = end + 1
                continue
            }
        } else if i + 2 < len && c == "*" && chars[i + 1] == "*" && chars[i + 2] == "*" {
            if let end = ((i + 3)..<max(i + 3, len - 2)).first(where: {
                chars[$0] == "*" && chars[$0 + 1] == "*" && chars[$0 + 2] == "*"
            }), end > i + 3 {
                out.append(contentsOf: chars[(i + 3)..<end])
                i = end + 3
                continue
            }
        } else if i + 1 < len && ((c == "*" && chars[i + 1] == "*") || (c == "_" && chars[i + 1] == "_")) {
            let m = c
            if let end = ((i + 2)..<max(i + 2, len - 1)).first(where: {
                chars[$0] == m && chars[$0 + 1] == m
            }), end > i + 2 {
                out.append(contentsOf: chars[(i + 2)..<end])
                i = end + 2
                continue
            }
        } else if c == "*" {
            if let end = ((i + 1)..<len).first(where: { chars[$0] == "*" }), end > i + 1 {
                out.append(contentsOf: chars[(i + 1)..<end])
                i = end + 1
                continue
            }
        } else if c == "_" && (i == 0 || !isUnicodeLetterOrDigit(chars[i - 1])) {
            if let end = ((i + 1)..<len).first(where: {
                chars[$0] == "_" && ($0 + 1 == len || !isUnicodeLetterOrDigit(chars[$0 + 1]))
            }), end > i + 1 {
                out.append(contentsOf: chars[(i + 1)..<end])
                i = end + 1
                continue
            }
        }
        out.append(c)
        i += 1
    }
    return out
}

public func stripOutcomeMarkdownToPlainText(_ raw: String) -> String {
    let s1 = replaceRegex(outcomeTruncatedRegex, in: raw, template: " … ")
    var parts: [String] = []
    for rawLine in s1.split(separator: "\n", omittingEmptySubsequences: false) {
        let trimmed = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty || trimmed.hasPrefix("```") || trimmed.hasPrefix("~~~")
            || trimmed == "---" || trimmed == "***" || trimmed == "___"
        {
            continue
        }
        var line = trimmed
        while line.hasPrefix("#") {
            line.removeFirst()
        }
        line = line.trimmingCharacters(in: .whitespaces)
        while line.hasPrefix(">") {
            line.removeFirst()
            line = line.trimmingCharacters(in: .whitespaces)
        }
        let bulleted: String
        if line.hasPrefix("- ") {
            bulleted = "• " + line.dropFirst(2).trimmingCharacters(in: .whitespaces)
        } else if line.hasPrefix("* ") {
            bulleted = "• " + line.dropFirst(2).trimmingCharacters(in: .whitespaces)
        } else {
            bulleted = line
        }
        let cleaned = stripInlineMarkdownPlain(bulleted)
            .split(whereSeparator: \.isWhitespace)
            .joined(separator: " ")
        if !cleaned.isEmpty {
            parts.append(cleaned)
        }
    }
    if !parts.isEmpty {
        return parts.joined(separator: " ")
    }
    return s1.split(whereSeparator: \.isWhitespace).joined(separator: " ")
}

private func extractLastProseParagraph(_ detail: String) -> String? {
    var proseLines: [String] = []
    var inFence = false
    for rawLine in detail.split(separator: "\n", omittingEmptySubsequences: false) {
        let trimmed = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.hasPrefix("```") || trimmed.hasPrefix("~~~") {
            inFence.toggle()
            if proseLines.last?.isEmpty == false {
                proseLines.append("")
            }
            continue
        }
        if inFence { continue }
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            if proseLines.last?.isEmpty == false {
                proseLines.append("")
            }
            continue
        }
        proseLines.append(trimmed)
    }
    var end = proseLines.count - 1
    while end >= 0 && proseLines[end].isEmpty { end -= 1 }
    if end < 0 { return nil }
    var start = end
    while start > 0 && !proseLines[start - 1].isEmpty { start -= 1 }
    let joined = proseLines[start...end].joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
    return joined.isEmpty ? nil : joined
}

private func stripInlineCodeAndLinkUrlsForQuestionProbe(_ text: String) -> String {
    let noLinks = replaceRegex(outcomeMdLinkRegex, in: text, template: "$1")
    let chars = Array(noLinks)
    let len = chars.count
    var out = ""
    out.reserveCapacity(noLinks.count)
    var i = 0
    while i < len {
        if chars[i] == "`", let end = ((i + 1)..<len).first(where: { chars[$0] == "`" }) {
            out.append(" ")
            i = end + 1
            continue
        }
        out.append(chars[i])
        i += 1
    }
    return out
}

private func containsSentenceTerminatingQuestionMark(_ probe: String) -> Bool {
    let chars = Array(probe)
    for i in chars.indices where chars[i] == "?" {
        if i + 1 == chars.count { return true }
        let next = chars[i + 1]
        if next.isWhitespace || next == "\"" || next == "'" || next == "”" || next == "’" || next == ")" || next == "]" {
            return true
        }
    }
    return false
}
