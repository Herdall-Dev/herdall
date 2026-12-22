@testable import HerdallMacCore
import XCTest

/// Phase 4 Claude data: agent title, pull request chip, spend window, line totals and
/// repository grouping. Mirrors the KMP model tests.
final class ClaudeDataModelsTests: XCTestCase {
    private func session(
        _ extras: String = "",
        key: String = "claude:s1",
        project: String = "herdall"
    ) throws -> SessionSnapshot {
        let json = #"{"session_key":"\#(key)","agent":"claude","project_name":"\#(project)","status":"running"\#(extras)}"#
        return try JSONDecoder().decode(SessionSnapshot.self, from: Data(json.utf8))
    }

    func testNewSnapshotFieldsDecodeWhenPresent() throws {
        let s = try session(#"""
        ,"agent_title":"Fix login redirect","repo_root":"/Users/dev/src/herdall",
        "pull_request":{"number":1234,"url":"https://github.com/acme/herdall/pull/1234","review_state":"approved"},
        "line_totals":{"added":156,"removed":23}
        """#)
        XCTAssertEqual(s.agentTitle, "Fix login redirect")
        XCTAssertEqual(s.repoRoot, "/Users/dev/src/herdall")
        XCTAssertEqual(s.pullRequest, PullRequestInfo(
            number: 1234,
            url: "https://github.com/acme/herdall/pull/1234",
            reviewState: "approved"
        ))
        XCTAssertEqual(s.lineTotals, LineTotals(added: 156, removed: 23))
    }

    func testNewSnapshotFieldsAreNilWhenAbsentOrMalformed() throws {
        let absent = try session()
        XCTAssertNil(absent.agentTitle)
        XCTAssertNil(absent.pullRequest)
        XCTAssertNil(absent.lineTotals)
        XCTAssertNil(absent.repoRoot)

        // Malformed values read as absent and never drop the session.
        let malformed = try session(#"""
        ,"agent_title":42,"repo_root":"  ","pull_request":{"number":"x"},"line_totals":"lots"
        """#)
        XCTAssertNil(malformed.agentTitle)
        XCTAssertNil(malformed.pullRequest)
        XCTAssertNil(malformed.lineTotals)
        XCTAssertNil(malformed.repoRoot)

        XCTAssertNil(try session(#","pull_request":null"#).pullRequest)
        XCTAssertNil(try session(#","pull_request":{"number":0}"#).pullRequest)
        XCTAssertNil(try session(#","agent_title":"   ""#).agentTitle)
    }

    func testDisplayTitleAndGoalPriority() throws {
        XCTAssertEqual(try session().displayTitle, "herdall")
        XCTAssertEqual(try session(#","agent_title":"Fix login redirect""#).displayTitle, "Fix login redirect")
        XCTAssertEqual(
            try session(#","agent_title":"Fix login redirect","run":{"title":"Nightly eval"}"#).displayTitle,
            "Nightly eval"
        )

        // The daemon goal still wins; the agent title comes before the initial goal.
        XCTAssertEqual(
            try session(#","agent_title":"Fix login redirect","initial_goal":"fix the login","digest":{"phase":"editing","headline":"h","goal":"Daemon goal"}"#)
                .sessionGoalText,
            "Daemon goal"
        )
        XCTAssertEqual(
            try session(#","agent_title":"Fix login redirect","initial_goal":"fix the login""#).sessionGoalText,
            "Fix login redirect"
        )
        XCTAssertEqual(try session(#","initial_goal":"fix the login""#).sessionGoalText, "fix the login")
    }

    func testPullRequestChipCopyAndLink() throws {
        let approved = PullRequestInfo(number: 1234, url: "https://github.com/acme/app/pull/1234", reviewState: "approved")
        XCTAssertEqual(approved.chipText, "PR #1234")
        XCTAssertEqual(approved.reviewStateLabel, "Approved")
        XCTAssertEqual(approved.openableURL?.absoluteString, "https://github.com/acme/app/pull/1234")
        XCTAssertEqual(approved.accessibilityLabel, "Open pull request 1234, approved")

        let mr = PullRequestInfo(number: 1234, url: "https://gitlab.com/acme/app/-/merge_requests/1234", kind: "mr")
        XCTAssertEqual(mr.chipText, "MR !1234")
        XCTAssertNil(mr.reviewStateLabel)
        XCTAssertEqual(mr.accessibilityLabel, "Open merge request 1234")

        XCTAssertEqual(PullRequestInfo(number: 7, reviewState: "changes_requested").reviewStateLabel, "Changes requested")
        XCTAssertEqual(PullRequestInfo(number: 7, reviewState: "pending").reviewStateLabel, "Review pending")
        XCTAssertEqual(PullRequestInfo(number: 7, reviewState: "draft").reviewStateLabel, "Draft")
        XCTAssertNil(PullRequestInfo(number: 7, reviewState: "merged_soon").reviewStateLabel)

        // Relay sessions have no url: static text, no "Open".
        let relay = PullRequestInfo(number: 7, reviewState: "draft")
        XCTAssertNil(relay.openableURL)
        XCTAssertEqual(relay.accessibilityLabel, "Pull request 7, draft")
        XCTAssertEqual(PullRequestInfo(number: 8, kind: "mr").accessibilityLabel, "Merge request 8")

        // Only https links open.
        XCTAssertNil(PullRequestInfo(number: 7, url: "http://github.com/acme/app/pull/7").openableURL)
        XCTAssertNil(PullRequestInfo(number: 7, url: "javascript:alert(1)").openableURL)
        XCTAssertNil(PullRequestInfo(number: 7, url: "https://").openableURL)
        // Same unsafe cases as KMP `openableUrl`: no trimming, no inner whitespace or control
        // characters, lowercase scheme only, a host, and at most 512 UTF-8 bytes.
        for bad in [
            "https://github.com/a b",
            "https://github.com/a\nb",
            "https://github.com/a\u{0007}b",
            "https://github.com/a\u{00A0}b",
            " https://github.com/o/r/pull/1 ",
            "https://github.com/o/r/pull/1\n",
            "HTTPS://github.com/o/r/pull/1",
            "Https://github.com/o/r/pull/1",
            "https:///path",
            "https://@github.com/o/r",
            "https://:443/o/r",
            "file:///etc/passwd",
            "",
            "https://" + String(repeating: "a", count: 510),
        ] {
            XCTAssertNil(PullRequestInfo(number: 1, url: bad).openableURL, "must not open: \(bad.debugDescription)")
        }
        let atCap = "https://github.com/" + String(repeating: "a", count: 512 - "https://github.com/".utf8.count)
        XCTAssertEqual(atCap.utf8.count, 512)
        XCTAssertEqual(PullRequestInfo(number: 1, url: atCap).openableURL?.absoluteString, atCap)

        // An unknown review state decodes and shows no state.
        let unknown = try session(#","pull_request":{"number":5,"review_state":"future_state","kind":"future_kind"}"#)
        XCTAssertEqual(unknown.pullRequest?.chipText, "PR #5")
        XCTAssertNil(unknown.pullRequest?.reviewStateLabel)
    }

    func testLineTotalsTextAndInstrumentFact() throws {
        let totals = LineTotals(added: 156, removed: 23)
        XCTAssertEqual(totals.displayText, "+156 \u{2212}23")
        XCTAssertEqual(totals.accessibilityLabel, "156 lines added, 23 removed")
        XCTAssertEqual(LineTotals(added: 1, removed: 0).accessibilityLabel, "1 line added, 0 removed")

        let s = try session(#","line_totals":{"added":156,"removed":23},"files_touched":["src/a.rs"]"#)
        let lines = s.instrumentFacts.first { $0.label == "Lines" }
        XCTAssertEqual(lines?.value, "+156 \u{2212}23")
        XCTAssertEqual(lines?.accessibilityLabel, "156 lines added, 23 removed")
        XCTAssertEqual(s.instrumentFacts.map(\.label).prefix(2), ["Files", "Lines"])

        XCTAssertFalse(try session().instrumentFacts.contains { $0.label == "Lines" })
    }

    func testSpendWindowDecodingNamingAndOrder() throws {
        let json = #"""
        {"agent":"claude","updated_at_ms":1000,"windows":[
          {"label":"spend","remaining_pct":30,"resets_at_ms":9000000,"period":"monthly"},
          {"label":"7d","remaining_pct":80},
          {"label":"5h","remaining_pct":60}
        ]}
        """#
        let quota = try JSONDecoder().decode(AgentQuota.self, from: Data(json.utf8))
        XCTAssertEqual(quota.windows.first?.period, "monthly")
        XCTAssertNil(quota.windows[1].period)
        XCTAssertEqual(quota.visibleWindows(nowMs: 2000).map(\.label), ["5h", "7d", "spend"])
        XCTAssertEqual(quota.visibleWindows(nowMs: 2000).map(\.displayLabel), ["5h", "7d", "Monthly spend"])

        XCTAssertEqual(spendWindowTitle(period: "monthly"), "Monthly spend")
        XCTAssertEqual(spendWindowTitle(period: "weekly"), "Weekly spend")
        XCTAssertEqual(spendWindowTitle(period: "daily"), "Daily spend")
        XCTAssertEqual(spendWindowTitle(period: "yearly"), "Spend limit")
        XCTAssertEqual(spendWindowTitle(period: nil), "Spend limit")

        // A malformed period never drops the window.
        let odd = try JSONDecoder().decode(
            QuotaWindow.self,
            from: Data(#"{"label":"spend","remaining_pct":0,"period":7}"#.utf8)
        )
        XCTAssertNil(odd.period)
        XCTAssertEqual(odd.displayLabel, "Spend limit")

        let a11y = quota.accessibilityDescription(nowMs: 2000)
        XCTAssertTrue(a11y.hasPrefix("Claude quota: 60 percent remaining in 5 hour window; 80 percent remaining in 7 day window; 30 percent remaining in monthly spend"), a11y)
    }

    func testRepositoryGroupingKeepsWorktreesTogetherAndSplitsSameNamedRepos() throws {
        let main = try session(#","repo_root":"/Users/dev/src/app","project_root":"/Users/dev/src/app","git_branch":"main""#, key: "a", project: "app")
        let wt = try session(#","repo_root":"/Users/dev/src/app","project_root":"/Users/dev/src/app-wt/feature","git_branch":"feature/login""#, key: "b", project: "feature")
        let other = try session(#","repo_root":"/Users/dev/forks/app/","project_root":"/Users/dev/forks/app","git_branch":"main""#, key: "c", project: "app")
        let legacy = try session(#","project_root":"/tmp/scratch""#, key: "d", project: "scratch")
        let bare = try session(key: "e", project: "notes")

        let groups = groupSessionsByRepository([main, other, wt, legacy, bare])
        XCTAssertEqual(groups.map(\.key), ["/Users/dev/src/app", "/Users/dev/forks/app", "/tmp/scratch", "notes"])
        XCTAssertEqual(groups.map(\.title), ["app", "app", "scratch", "notes"])
        // Ordered by branch within a group: feature/login before main.
        XCTAssertEqual(groups[0].sessions.map(\.sessionKey), ["b", "a"])
        XCTAssertEqual(groups[0].sessions.map(\.branchLabel), ["feature/login", "main"])

        // Two repositories with one run each: headers would group nothing, so the board stays flat.
        XCTAssertNil(repositorySectionsIfNeeded([main, other]))
        XCTAssertNil(repositorySectionsIfNeeded([main, wt]))
        XCTAssertEqual(repositorySectionsIfNeeded([main, other, wt])?.map(\.key), ["/Users/dev/src/app", "/Users/dev/forks/app"])
        XCTAssertNil(repositorySectionsIfNeeded([]))
    }

    func testRepositoryGroupKeyStripsTrailingSeparatorsLikeKmp() throws {
        // A pre-upgrade snapshot (project_root only) joins the repo_root session with a trailing slash.
        let withRoot = try session(#","repo_root":"/Users/dev/forks/app/","project_root":"/Users/dev/forks/app""#, key: "a", project: "app")
        let legacy = try session(#","project_root":"/Users/dev/forks/app""#, key: "b", project: "app")
        let groups = groupSessionsByRepository([withRoot, legacy])
        XCTAssertEqual(groups.map(\.key), ["/Users/dev/forks/app"])
        XCTAssertEqual(groups.first?.sessions.map(\.sessionKey), ["a", "b"])
        XCTAssertNil(repositorySectionsIfNeeded([withRoot, legacy]))

        XCTAssertEqual(try session(#","project_root":" C:\\dev\\app\\ ""#).repositoryGroupKey, "C:\\dev\\app")
        // A root that is only separators falls through to the next source.
        XCTAssertEqual(try session(#","repo_root":"/","project_root":"/srv/app//""#).repositoryGroupKey, "/srv/app")
        XCTAssertEqual(try session(#","project_root":"//""#, project: "notes").repositoryGroupKey, "notes")
    }

    func testFlightBoardMetaLine() throws {
        let s = try session(#","git_branch":"feat/login","pull_request":{"number":1234,"review_state":"approved"}"#)
        XCTAssertEqual(s.flightBoardMetaLine, "feat/login · PR #1234 · Approved")
        XCTAssertEqual(s.flightBoardMetaAccessibilityLabel, "Branch feat/login, pull request 1234, approved")

        let prOnly = try session(#","pull_request":{"number":9,"kind":"mr"}"#)
        XCTAssertEqual(prOnly.flightBoardMetaLine, "MR !9")
        XCTAssertEqual(prOnly.flightBoardMetaAccessibilityLabel, "Merge request 9")

        XCTAssertNil(try session().flightBoardMetaLine)
    }
}
