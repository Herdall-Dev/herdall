@testable import HerdallMacCore
import XCTest

/// Sessions on cloud machines, as `CloudBoardTest.kt` expects them, and what the settings read.
final class CloudSessionTests: XCTestCase {
    private let now: Int64 = 1_800_000_000_000
    private let allOn = HostCapabilities(
        canApprove: true, canSteer: true, idleReplyEnabled: true, openReplyEnabled: true, remoteOpenReplyEnabled: true, isLocal: true
    )

    private func session(_ status: String, cloud: Any = ["url": "https://claude.ai/code/session_1"], _ extra: [String: Any] = [:]) throws -> SessionSnapshot {
        let json: [String: Any] = [
            "session_key": "claude:a", "agent": "claude", "project_name": "app", "status": status, "last_event_at_ms": now,
            "last_outcome_preview": "Done.", "reply_route": "cloud", "cloud": cloud,
        ]
        return try JSONDecoder().decode(
            SessionSnapshot.self, from: JSONSerialization.data(withJSONObject: json.merging(extra) { $1 })
        )
    }

    func testTheOriginIsOptionalAndNeverDropsTheSession() throws {
        XCTAssertEqual(try session("idle").cloud?.openableURL?.absoluteString, "https://claude.ai/code/session_1")
        XCTAssertNil(try session("idle", cloud: [String: Any]()).cloud?.openableURL)
        XCTAssertNotNil(try session("idle", cloud: [String: Any]()).cloud)
        XCTAssertNil(try session("idle", cloud: NSNull()).cloud)
        XCTAssertNil(try session("idle", cloud: "soon").cloud)
        for bad in ["http://claude.ai/code", "file:///etc/hosts", "javascript:alert(1)", "https://"] {
            XCTAssertNil(try session("idle", cloud: ["url": bad]).cloud?.openableURL, bad)
        }
    }

    func testItSaysWhereItRunsInsteadOfTheComputerThatListsIt() throws {
        let running = try session("running")
        XCTAssertEqual(running.cloudAgentName, "Claude in the cloud")
        XCTAssertNil(try session("running", cloud: NSNull()).cloudAgentName)
        XCTAssertTrue(running.detailStatusLine(hostName: "studio-mac", nowMs: now).hasPrefix("Claude in the cloud"))
        XCTAssertTrue(running.detailStatusLine(hostName: "studio-mac", nowMs: now, locale: .tr).hasPrefix("Claude, bulutta"))
        XCTAssertEqual(running.inboxRow(seenOutcomes: [:], nowMs: now).place, "app · Claude in the cloud")
    }

    func testItCanOnlyBeWatched() throws {
        let asking = try session("waiting_input", ["waiting": ["reason": "permission", "since_ms": now]])
        let answer = asking.answerState(capabilities: allOn, hostName: nil, nowMs: now)
        XCTAssertEqual(answer?.capability, .inTerminal)
        XCTAssertEqual(answer?.sentence, "Claude runs in the cloud. Open the session there to answer.")
        XCTAssertEqual(
            asking.answerState(capabilities: HostCapabilities(), hostName: nil, nowMs: now, locale: .tr)?.sentence,
            "Claude bulutta çalışıyor. Cevaplamak için oturumu orada aç."
        )
        for status in ["waiting_input", "running", "idle", "ended", "stale", "error"] {
            let box = try session(status).messageBox(capabilities: allOn, hostName: nil, nowMs: now)
            XCTAssertEqual(box.kind, .unavailable, status)
            XCTAssertNil(box.noteMode, status)
            XCTAssertEqual(box.reason, status == "waiting_input"
                ? "Claude runs in the cloud. Open the session there to answer."
                : "Claude runs in the cloud. Open the session there to write to it.")
        }
        XCTAssertEqual(
            try session("idle").messageBox(capabilities: allOn, hostName: nil, nowMs: now, locale: .tr).reason,
            "Claude bulutta çalışıyor. Yazmak için oturumu orada aç."
        )
    }

    func testNothingHereCanTakeItOver() throws {
        let full: [String: Any] = ["usage": ["context_used_pct": 95]]
        XCTAssertNil(try session("running", full).proactiveHandoffSignal(quotas: [], nowMs: now))
        XCTAssertEqual(
            try session("running", cloud: NSNull(), full).proactiveHandoffSignal(quotas: [], nowMs: now), .contextRot
        )
    }

    // MARK: Settings

    /// The shape `status_json` in `src/cli/cloud.rs` prints.
    func testReadsTheCommandsStatusWithoutShowingSecrets() throws {
        func status(_ json: String) throws -> CloudStatus { try JSONDecoder().decode(CloudStatus.self, from: Data(json.utf8)) }
        let off = try status(#"{"on":false}"#)
        XCTAssertFalse(off.isOn)
        XCTAssertNil(off.place)
        let on = try status(#"""
        {"allowed_domain":"relay.herdall.dev","on":true,"phone_link":"herdall://cloud?v=1&k=SECRET","setup_script":"a\nb","devin_plugin":"{\n}",
        "show":"both","variable":"HERDALL_CLOUD_LINK=hcl1.SECRET"}
        """#)
        XCTAssertEqual(on.place, .both)
        XCTAssertEqual(on.phoneLink, "herdall://cloud?v=1&k=SECRET")
        XCTAssertEqual(on.hiddenVariable, "HERDALL_CLOUD_LINK=\u{2026}")
        XCTAssertEqual(on.secret?.name, "HERDALL_CLOUD_LINK")
        XCTAssertEqual(on.secret?.value, "hcl1.SECRET")
        XCTAssertNil(off.secret)
        XCTAssertEqual(on.devinPlugin, "{\n}")
        for text in ["\(on)", String(describing: on), String(reflecting: on)] { XCTAssertFalse(text.contains("SECRET"), text) }
    }

    func testAnOlderHerdallIsNamedAsTheReason() {
        for output in [
            "error: unrecognized subcommand 'cloud'\n\nUsage: herdall <COMMAND>",
            "error: unexpected argument '--json' found",
            "error: the running daemon is older than this command; restart it first",
        ] {
            XCTAssertTrue(plainSentence(for: HelperError.failed(output)).hasPrefix("Cloud sessions need a newer Herdall"), output)
        }
        XCTAssertEqual(
            plainSentence(for: HelperError.failed("error: the link still works, because the relay could not be told; try again: 502")),
            "The relay could not be reached, so cloud sessions are still on. Try again."
        )
        XCTAssertEqual(plainSentence(for: HelperError.failed("panic")), "Something went wrong in Herdall. Try again.")
        XCTAssertEqual(
            plainSentence(for: HelperError.notFound), "Herdall's command was not found on this Mac. Install Herdall again."
        )
    }
}
