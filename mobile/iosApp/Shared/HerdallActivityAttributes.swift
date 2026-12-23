import ActivityKit
import Foundation

/// What a session on the Lock Screen or the home screen is doing.
enum GlanceState: String, Codable, Hashable {
    case needsYou = "needs_you"
    case failed
    case working
    case done
}

/// One session, in the words of its row in the app. Written by the app and read by the extension,
/// which never links the shared Kotlin framework.
struct GlanceItem: Codable, Hashable {
    var sessionKey: String
    var state: GlanceState
    var title: String
    var line: String
    var deepLinkUri: String
    /// Set while the request can go back to the computer.
    var gateId: String?
    var payloadDigest: String?
    var expiresAtMs: Int64?
}

/// How many sessions are in each state. Muted ones never count.
struct GlanceCounts: Codable, Hashable {
    var needsYou = 0
    var failed = 0
    var working = 0
}

struct HerdallActivityAttributes: ActivityAttributes {
    /// The daemon sends this shape as well (`ApnsLiveActivityContentState` in `src/apns.rs`), with
    /// more fields than are read here. What it does not send has to stay optional.
    struct ContentState: Codable, Hashable {
        /// "running", "waiting", "error" or "completed".
        var phase: String
        var sessionKey: String
        var deepLinkUri: String
        var runningCount: Int
        var waitingCount: Int
        var errorCount: Int
        /// Title and line of the first session, for a state that came without `items`.
        var headlineProject: String
        var headlineDetail: String
        var startedAtMs: Int64
        var isAttention: Bool
        var updatedAtMs: Int64
        var gateId: String?
        var payloadDigest: String?
        var hostId: String?
        var hostName: String?
        var items: [GlanceItem]?
    }

    var hostName: String
}

extension HerdallActivityAttributes.ContentState {
    var counts: GlanceCounts {
        GlanceCounts(needsYou: waitingCount, failed: errorCount, working: runningCount)
    }

    var state: GlanceState {
        switch phase {
        case "waiting": .needsYou
        case "error": .failed
        case "completed": .done
        default: .working
        }
    }

    var rows: [GlanceItem] {
        if let items, !items.isEmpty { return items }
        return [GlanceItem(
            sessionKey: sessionKey, state: state, title: headlineProject, line: headlineDetail,
            deepLinkUri: deepLinkUri, gateId: gateId, payloadDigest: payloadDigest
        )]
    }
}
