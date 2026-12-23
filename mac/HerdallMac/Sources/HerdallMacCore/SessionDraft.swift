import Foundation
import Observation

// What the user typed for a session and what became of it. Both belong to one moment: text meant for
// one request must never answer the next, and an error must not stand above buttons it is not about.

/// Half typed input for one session. Kept outside the views, so closing a row or the panel loses nothing.
@MainActor
@Observable
public final class SessionDraft {
    /// A note or a reply. Both go to the agent as they are, so the text outlives the end of a turn.
    private var message = ""
    /// Typed under a question. Belongs to that question only.
    private var answer = ""
    public var isDenying = false
    public var denyReason = ""
    public var isConfirmingRisk = false
    public var allowForAWhile = false
    public var question = QuestionDraft()
    @ObservationIgnored private var gateId: String?
    @ObservationIgnored private var boundAt = ContinuousClock.now

    /// How long a request must be in place before a click counts as an answer to it.
    public static let settleTime = Duration.milliseconds(500)

    public init() {}

    /// The text of the message box, by what the box does right now.
    public subscript(kind: MessageBoxKind) -> String {
        get { kind == .answer ? answer : message }
        set { if kind == .answer { answer = newValue } else { message = newValue } }
    }

    /// Everything that belongs to one request is dropped when another one takes its place.
    public func bind(to gateId: String?, at now: ContinuousClock.Instant = .now) {
        guard gateId != self.gateId else { return }
        self.gateId = gateId
        boundAt = now
        if !answer.isEmpty { answer = "" }
        if isDenying { isDenying = false }
        if !denyReason.isEmpty { denyReason = "" }
        if isConfirmingRisk { isConfirmingRisk = false }
        if allowForAWhile { allowForAWhile = false }
        if question != QuestionDraft() { question = QuestionDraft() }
    }

    /// False for a request that is gone or that took the place of another one a moment ago: that
    /// click was meant for the buttons that stood there before.
    public func isSettled(on gateId: String, at now: ContinuousClock.Instant = .now) -> Bool {
        gateId == self.gateId && now - boundAt >= Self.settleTime
    }

    /// Empties the field a sent text came from, unless something else was typed there since.
    public func clear(_ kind: MessageBoxKind, sent text: String) {
        if self[kind].trimmingCharacters(in: .whitespacesAndNewlines) == text { self[kind] = "" }
    }
}

/// The state a message is about: the status and the open request.
public struct SessionMoment: Hashable, Sendable {
    public let status: SessionStatus
    public let gateId: String?
}

extension SessionSnapshot {
    public var moment: SessionMoment { SessionMoment(status: status, gateId: waiting?.gate?.gateId) }
}

/// What happened to the last thing the user sent to a session.
public enum SessionProgress: Equatable, Sendable {
    case sending
    /// "Claude continued." Goes away by itself.
    case note(String)
    /// Stays until the next try, or until the session has moved on.
    case problem(String, at: SessionMoment)

    /// Nil when there is nothing to show it next to: the session is gone, or another request than
    /// the one it is about is open by now.
    public static func problem(_ text: String, about gateId: String?, in session: SessionSnapshot?) -> SessionProgress? {
        guard let now = session?.moment else { return nil }
        if let gateId, let open = now.gateId, open != gateId { return nil }
        return .problem(text, at: now)
    }

    public func isCurrent(for session: SessionSnapshot) -> Bool {
        if case .problem(_, let moment) = self { return moment == session.moment }
        return true
    }
}
