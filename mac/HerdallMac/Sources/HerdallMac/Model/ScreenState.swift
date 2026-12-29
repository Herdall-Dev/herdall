import Foundation
import HerdallMacCore

/// Windows the app can open. The raw value is the scene id.
enum AppWindow: String {
    case main
    case setup
    case settings
}

enum PanelPage: Equatable {
    case inbox
    case limits
    case history
    case handoff
}

/// A sheet about a session keeps that session, whatever is selected behind it by now.
enum WindowSheet: Identifiable, Hashable {
    case limits
    case history
    case handoff(String)
    case activityLog(String)
    case note(String)

    var id: Self { self }

    var sessionKey: String? {
        switch self {
        case .limits, .history: return nil
        case .handoff(let key), .activityLog(let key), .note(let key): return key
        }
    }
}

enum SettingsTab: String, CaseIterable, Identifiable {
    case phones, agents, alerts, general, advanced

    var id: String { rawValue }
}

struct HandoffState: Equatable {
    let sessionKey: String
    var target: AgentKind?
    var response: HandoffResponse?
    var isBusy = false
    var problem: String?
    /// "Copied. Paste it into Codex."
    var note: String?

    /// Changes with every request the page makes, so a late answer to an older one is dropped.
    private(set) var request = UUID()

    /// Call before a request, and compare `request` with the result after every `await`.
    mutating func begin() -> UUID {
        request = UUID()
        isBusy = true
        problem = nil
        note = nil
        return request
    }

    /// The session's own agent is picked: it starts over in a new session.
    var isSameAgent: Bool { target != nil && target == response?.sourceAgent }
}

/// Asked before a change that would also give other phones more access.
struct AccessQuestion: Identifiable, Equatable {
    enum Subject: Equatable {
        /// One phone gets a new level.
        case level(deviceId: String, PhoneLevel)
        /// Host-wide switches from the Advanced tab.
        case switches([AccessChange])
    }

    let id = UUID()
    let subject: Subject
    let phoneIds: [String]
    let title: String
    let message: String

    static func == (lhs: AccessQuestion, rhs: AccessQuestion) -> Bool { lhs.id == rhs.id }
}
