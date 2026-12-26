@testable import HerdallMacCore
import XCTest

/// What the app says about the daemon: its errors in plain words, and whether it is there at all.
final class ServiceStateTests: XCTestCase {
    private func sentence(_ status: Int, _ body: String) -> String {
        plainSentence(for: LocalClientError.httpError(status, body))
    }

    func testDaemonErrorsBecomePlainSentences() {
        XCTAssertEqual(
            sentence(403, "local Mac steering is disabled"),
            "Notes are off. You can switch them on in Settings."
        )
        XCTAssertEqual(
            sentence(403, "local Mac approvals are disabled"),
            "Answering from Herdall is off. You can switch it on in Settings."
        )
        XCTAssertEqual(
            sentence(409, "gate already resolved or expired"),
            "This request is no longer open. It was already answered or ran out of time."
        )
        XCTAssertEqual(
            sentence(409, "session is currently active"),
            "It is already busy again, so your reply was not sent."
        )
    }

    func testReplyErrorsGoByTheirCode() {
        func coded(_ code: String) -> String {
            plainSentence(for: LocalClientError.httpError(409, "words for a log", code: code))
        }
        XCTAssertEqual(coded("text_too_long"), "This is too long. A reply can have 8,000 characters at most.")
        XCTAssertEqual(coded("not_listening"), "This session does not take messages from Herdall right now. Reply in its window.")
        XCTAssertEqual(
            coded("reply_refused"),
            "The agent did not take your reply. It is busy, asks something or was stopped. Look at its window."
        )
        let unconfirmed = "Your reply went out, but nobody confirmed it. Look at the session before you send it again."
        XCTAssertEqual(coded("reply_unconfirmed"), unconfirmed)
        XCTAssertEqual(plainSentence(for: LocalClientError.replyUnconfirmed), unconfirmed)
        // Any other code: the words decide, as before.
        XCTAssertEqual(
            plainSentence(for: LocalClientError.httpError(409, "session is currently active", code: "session_active")),
            "It is already busy again, so your reply was not sent."
        )
    }

    func testUnknownErrorsNeverShowServerInternals() {
        let unexpected = "Something went wrong in Herdall's background service. Try again."
        XCTAssertEqual(sentence(500, "database is locked (code 5)"), unexpected)
        XCTAssertEqual(sentence(404, ""), unexpected)
        XCTAssertEqual(plainSentence(for: LocalClientError.invalidResponse), unexpected)
        XCTAssertEqual(sentence(400, " settings.json is not valid \n"), "That did not work: settings.json is not valid")
        XCTAssertFalse(sentence(401, "unauthorized").contains("unauthorized"))
    }

    func testConnectionErrors() {
        let notRunning = "Herdall's background service is not running."
        XCTAssertEqual(plainSentence(for: LocalClientError.missingToken), notRunning)
        XCTAssertEqual(plainSentence(for: URLError(.cannotConnectToHost)), notRunning)
        XCTAssertEqual(
            plainSentence(for: URLError(.timedOut)),
            "Herdall's background service did not answer in time. Try again."
        )
    }

    func testAShortBreakIsReconnectingAndALongOneIsOffline() {
        let limit = LocalConnectionState.triesBeforeOffline
        XCTAssertEqual(LocalConnectionState.connected.afterFailure(1), .reconnecting)
        XCTAssertEqual(LocalConnectionState.reconnecting.afterFailure(limit - 1), .reconnecting)
        XCTAssertEqual(LocalConnectionState.reconnecting.afterFailure(limit), .notAnswering)
        XCTAssertEqual(LocalConnectionState.starting.afterFailure(1), .starting)
        XCTAssertEqual(LocalConnectionState.starting.afterFailure(limit), .notAnswering)
    }

    func testOfflineKeepsItsReasonUntilConnected() {
        XCTAssertEqual(LocalConnectionState.didNotStart.afterFailure(1), .didNotStart)
        XCTAssertEqual(LocalConnectionState.didNotStart.afterFailure(50), .didNotStart)
    }
}
