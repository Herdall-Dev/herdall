import Foundation

/// How the Mac app stands with the daemon.
public enum LocalConnectionState: Equatable, Sendable {
    case starting
    case connected
    /// It was connected before, so the list may be out of date.
    case reconnecting
    /// Stays until a connection is there again; the app keeps trying behind it.
    case offline(String)

    public static let didNotStart = LocalConnectionState.offline("Herdall's background service did not start.")
    public static let notAnswering = LocalConnectionState.offline("Herdall's background service is not answering.")
    /// About a quarter of a minute of tries.
    static let triesBeforeOffline = 5

    /// The state after `failures` failed tries in a row.
    public func afterFailure(_ failures: Int) -> LocalConnectionState {
        switch self {
        case .offline: return self
        case .starting: return failures >= Self.triesBeforeOffline ? .notAnswering : .starting
        case .connected, .reconnecting: return failures >= Self.triesBeforeOffline ? .notAnswering : .reconnecting
        }
    }
}
