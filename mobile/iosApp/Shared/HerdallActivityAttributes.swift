import ActivityKit
import Foundation

struct HerdallActivityAttributes: ActivityAttributes {
    public struct StepItem: Codable, Hashable {
        var label: String
        var state: String // "done", "active", "pending", "error"
    }

    public struct QueueItem: Codable, Hashable {
        var sessionKey: String
        var badgeKind: String // "high" | "medium" | "low" | "question" | "error" | "running"
        var badgeLabel: String
        var agentName: String
        var summary: String
        var expiresAtMs: Int64?
        var deepLinkUri: String
    }

    public struct ContentState: Codable, Hashable {
        var phase: String            // "running", "waiting", "error", "completed"
        var sessionKey: String
        var deepLinkUri: String
        var runningCount: Int
        var waitingCount: Int
        var errorCount: Int
        var headlineAgent: String
        var harnessName: String
        var headlineProject: String
        var headlineDetail: String
        var heroMetric: String?
        var compactChipText: String
        var progressFraction: Double?
        var steps: [StepItem]
        var startedAtMs: Int64
        var isAttention: Bool
        var updatedAtMs: Int64
        var hostId: String? = nil
        var hostName: String? = nil
        var gateId: String? = nil
        var payloadDigest: String? = nil
        var queueItems: [QueueItem]? = nil
    }

    var hostName: String
}
