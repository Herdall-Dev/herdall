package dev.herdall.shared

import dev.herdall.shared.a2ui.A2uiStore
import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.demo.DemoMissionData
import dev.herdall.shared.model.ActivityPhase
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.AgentQuota
import dev.herdall.shared.model.LineTotals
import dev.herdall.shared.model.PullRequestInfo
import dev.herdall.shared.model.PullRequestReviewState
import dev.herdall.shared.model.QuotaWindow
import dev.herdall.shared.model.RunMetadata
import dev.herdall.shared.model.repositorySectionsIfNeeded
import dev.herdall.shared.model.SessionDigest
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.net.HerdallClient
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Phase 4 "Claude data": agent title, PR chip, spend window, line totals, repository grouping. */
class ClaudeDataModelsTest {

    private fun missionJson(sessionExtras: String, quotaWindows: String = ""): String =
        """
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
            "dataModel": {
              "host": { "name": "MacBook Pro" },
              "sessions": {
                "claude:p4": {
                  "session_key": "claude:p4",
                  "agent": "claude",
                  "project_name": "herdall",
                  "status": "running",
                  "last_event_at_ms": 1800000000000$sessionExtras
                }
              },
              "order": ["claude:p4"],
              "quotas": [
                { "agent": "claude", "updated_at_ms": 1800000000000, "windows": [$quotaWindows] }
              ]
            }
          }
        }
        """.trimIndent()

    private fun decode(sessionExtras: String, quotaWindows: String = ""): MissionControlUiState {
        val store = A2uiStore()
        store.applyRawJson(missionJson(sessionExtras, quotaWindows))
        return store.missionState.value
    }

    @Test
    fun decodesTitlePullRequestLineTotalsRepoRootAndSpendPeriod() {
        val state = decode(
            sessionExtras = """,
              "agent_title": "Fix login redirect",
              "pull_request": { "number": 1234, "url": "https://github.com/acme/app/pull/1234", "review_state": "approved" },
              "line_totals": { "added": 156, "removed": 23 },
              "repo_root": "/Users/dev/code/herdall"""",
            quotaWindows = """
              { "label": "spend", "remaining_pct": 40, "resets_at_ms": 1801000000000, "period": "monthly" },
              { "label": "7d", "remaining_pct": 58, "resets_at_ms": 1800500000000 },
              { "label": "5h", "remaining_pct": 76, "resets_at_ms": 1800007200000 }""",
        )
        val sess = state.sessions["claude:p4"]
        assertNotNull(sess)
        assertEquals("Fix login redirect", sess.agentTitle)
        val pr = sess.pullRequest!!
        assertEquals(1234L, pr.number)
        assertEquals(PullRequestReviewState.APPROVED, pr.reviewStateKind)
        assertEquals("PR #1234", pr.chipText)
        assertEquals("Approved", pr.reviewStateLabel)
        assertEquals("PR #1234 · Approved", pr.fullText)
        assertEquals("https://github.com/acme/app/pull/1234", pr.openableUrl)
        assertEquals("Open pull request 1234, approved", pr.accessibilityLabel)
        assertEquals(LineTotals(156, 23), sess.lineTotals)
        assertEquals("/Users/dev/code/herdall", sess.repoRoot)

        val quota = state.quotas.single()
        val spend = quota.windows.first { it.isSpend }
        assertEquals("monthly", spend.period)
        assertEquals("Monthly spend", spend.displayLabel)
        // Spend sorts after the 5h and 7d windows whatever the wire order.
        val nowMs = 1800000000000L
        assertEquals(listOf("5h", "7d", "spend"), quota.visibleWindows(nowMs).map { it.label })
    }

    @Test
    fun absentPhase4FieldsDecodeAsNull() {
        val sess = decode(sessionExtras = "").sessions["claude:p4"]
        assertNotNull(sess)
        assertNull(sess.agentTitle)
        assertNull(sess.pullRequest)
        assertNull(sess.visiblePullRequest)
        assertNull(sess.lineTotals)
        assertNull(sess.repoRoot)
        assertEquals("herdall", sess.displayTitle)
    }

    @Test
    fun unknownReviewStateAndKindKeepTheSessionWithoutState() {
        val sess = decode(
            sessionExtras = """,
              "pull_request": { "number": 77, "review_state": "future_state", "kind": "future_kind" }""",
        ).sessions["claude:p4"]
        assertNotNull(sess)
        val pr = sess.pullRequest!!
        assertEquals("future_state", pr.reviewState)
        assertEquals(PullRequestReviewState.UNKNOWN, pr.reviewStateKind)
        assertNull(pr.reviewStateLabel)
        assertEquals("PR #77", pr.chipText)
        assertEquals("PR #77", pr.fullText)
        assertNull(pr.openableUrl)
        assertEquals("Pull request 77", pr.accessibilityLabel)

        val missing = decode(sessionExtras = """, "pull_request": { "number": 5 }""").sessions["claude:p4"]!!
        assertNull(missing.pullRequest!!.reviewStateLabel)
        assertEquals("Pull request 5", missing.pullRequest!!.accessibilityLabel)
    }

    @Test
    fun malformedObjectsNeverDropTheSession() {
        val sess = decode(
            sessionExtras = """,
              "pull_request": "not-an-object",
              "line_totals": { "added": "lots", "removed": [] }""",
        ).sessions["claude:p4"]
        assertNotNull(sess)
        assertNull(sess.pullRequest)
        assertNull(sess.lineTotals)

        val explicitNull = decode(sessionExtras = """, "pull_request": null, "line_totals": null""")
            .sessions["claude:p4"]
        assertNotNull(explicitNull)
        assertNull(explicitNull.pullRequest)

        // The LAN Json instance decodes snapshots leniently too.
        val direct = HerdallClient().json.decodeFromString<SessionSnapshot>(
            """{"session_key":"k","agent":"claude","project_name":"p","status":"idle","pull_request":42}""",
        )
        assertNull(direct.pullRequest)
    }

    @Test
    fun pullRequestHelpersCoverMergeRequestsStatesAndUnsafeUrls() {
        val mr = PullRequestInfo(number = 1234, url = "https://gitlab.com/acme/app/-/merge_requests/1234", kind = "mr")
        assertTrue(mr.isMergeRequest)
        assertEquals("MR !1234", mr.chipText)
        assertEquals("Open merge request 1234", mr.accessibilityLabel)

        assertEquals("Changes requested", PullRequestInfo(1, reviewState = "changes_requested").reviewStateLabel)
        assertEquals("Review pending", PullRequestInfo(1, reviewState = "pending").reviewStateLabel)
        assertEquals("Draft", PullRequestInfo(1, reviewState = "draft").reviewStateLabel)
        assertEquals(
            "Pull request 9, changes requested",
            PullRequestInfo(9, reviewState = "changes_requested").accessibilityLabel,
        )

        for (bad in listOf(
            "http://github.com/a/b/pull/1",
            "javascript:alert(1)",
            "https://github.com/a b",
            "https://github.com/a\nb",
            "https://",
            "https:///path",
            "file:///etc/passwd",
            "https://" + "a".repeat(510),
        )) {
            assertNull(PullRequestInfo(1, url = bad).openableUrl, "must not open: $bad")
        }

        assertNull(PullRequestInfo(0).chipText)
        assertNull(PullRequestInfo(-3).accessibilityLabel)
        val zero = SessionSnapshot(
            sessionKey = "k",
            agent = AgentKind.CLAUDE,
            projectName = "p",
            status = SessionStatus.IDLE,
            pullRequest = PullRequestInfo(0),
        )
        assertNull(zero.visiblePullRequest)
    }

    @Test
    fun lineTotalsUseTheMinusSignAndReadAsWords() {
        val totals = LineTotals(added = 156, removed = 23)
        assertEquals("+156 \u221223", totals.displayText)
        assertEquals("156 lines added, 23 removed", totals.accessibilityLabel)
        assertEquals("1 line added, 0 removed", LineTotals(1, 0).accessibilityLabel)

        val session = SessionSnapshot(
            sessionKey = "k",
            agent = AgentKind.CLAUDE,
            projectName = "p",
            status = SessionStatus.RUNNING,
            lineTotals = totals,
        )
        val fact = session.instrumentFacts.first { it.label == "Lines" }
        assertEquals("+156 \u221223", fact.value)
        assertEquals("156 lines added, 23 removed", fact.accessibilityLabel)
        assertTrue(session.copy(lineTotals = null).instrumentFacts.none { it.label == "Lines" })
    }

    @Test
    fun displayTitlePrefersRunTitleThenAgentTitleThenProject() {
        val base = SessionSnapshot(
            sessionKey = "k",
            agent = AgentKind.CLAUDE,
            projectName = "herdall",
            status = SessionStatus.RUNNING,
            initialGoal = "the first prompt",
        )
        assertEquals("herdall", base.displayTitle)
        assertEquals("the first prompt", base.sessionGoalText)

        val titled = base.copy(agentTitle = "  Fix login redirect  ")
        assertEquals("Fix login redirect", titled.displayTitle)
        assertEquals("Fix login redirect", titled.sessionGoalText)
        assertEquals("herdall", titled.copy(agentTitle = "   ").displayTitle)

        val run = titled.copy(run = RunMetadata(title = "Nightly loop"))
        assertEquals("Nightly loop", run.displayTitle)

        // The daemon's summary goal (already prioritized) still wins for the goal text.
        val digested = titled.copy(digest = SessionDigest(phase = ActivityPhase.EDITING, headline = "Working", goal = "Daemon goal"))
        assertEquals("Daemon goal", digested.sessionGoalText)
    }

    @Test
    fun spendWindowLabelsAndSpokenDescription() {
        fun spend(period: String?) = QuotaWindow(label = "spend", remainingPct = 40, period = period)
        assertEquals("Monthly spend", spend("monthly").displayLabel)
        assertEquals("Weekly spend", spend("weekly").displayLabel)
        assertEquals("Daily spend", spend("daily").displayLabel)
        assertEquals("Spend limit", spend(null).displayLabel)
        assertEquals("Spend limit", spend("yearly").displayLabel)
        assertEquals("5h", QuotaWindow(label = "5h", remainingPct = 1).displayLabel)
        assertEquals("7d", QuotaWindow(label = "7d", remainingPct = 1).displayLabel)
        assertFalse(QuotaWindow(label = "5h", remainingPct = 1).isSpend)

        val nowMs = 1_800_000_000_000L
        val quota = AgentQuota(
            agent = AgentKind.CLAUDE,
            windows = listOf(
                spend("monthly"),
                QuotaWindow(label = "5h", remainingPct = 76),
                QuotaWindow(label = "7d", remainingPct = 58),
            ),
            updatedAtMs = nowMs,
        )
        assertEquals(listOf("5h", "7d", "spend"), quota.visibleWindows(nowMs).map { it.label })
        assertEquals(
            "Claude quota: 76 percent remaining in 5 hour window; " +
                "58 percent remaining in 7 day window; 40 percent remaining in monthly spend",
            quota.accessibilityDescription(nowMs),
        )
    }

    @Test
    fun groupsWorktreesByRepositoryAndSplitsSameNamedRepos() {
        fun session(key: String, root: String, repo: String?, branch: String?, at: Long) = SessionSnapshot(
            sessionKey = key,
            agent = AgentKind.CLAUDE,
            projectName = "app",
            projectRoot = root,
            repoRoot = repo,
            gitBranch = branch,
            status = SessionStatus.RUNNING,
            lastEventAtMs = at,
        )
        val main = session("main", "/Users/dev/work/app", "/Users/dev/work/app", "main", 3)
        val worktree = session("wt", "/Users/dev/work/app-wt/feature", "/Users/dev/work/app/", "feat/login", 2)
        val other = session("other", "/Users/dev/oss/app", "/Users/dev/oss/app", "main", 1)
        val legacy = session("legacy", "/Users/dev/oss/app", null, "dev", 0)

        val state = MissionControlUiState(
            sessions = listOf(main, worktree, other, legacy).associateBy { it.sessionKey },
            order = listOf("main", "wt", "other", "legacy"),
        )
        val groups = state.groupedByProject
        assertEquals(2, groups.size)

        val work = groups.first { it.groupKey == "/Users/dev/work/app" }
        assertEquals("app", work.projectName)
        // Ordered by branch: feat/login before main.
        assertEquals(listOf("wt", "main"), work.sessions.map { it.sessionKey })
        assertTrue(work.spansMultipleBranches)

        val oss = groups.first { it.groupKey == "/Users/dev/oss/app" }
        assertEquals("app", oss.projectName)
        assertEquals(listOf("legacy", "other"), oss.sessions.map { it.sessionKey })

        // Without any path the project name is the key and the title.
        val bare = SessionSnapshot(
            sessionKey = "b",
            agent = AgentKind.CODEX,
            projectName = "scratch",
            status = SessionStatus.IDLE,
        )
        assertEquals("scratch", bare.repoGroupKey)
        assertEquals("scratch", bare.repoGroupTitle)
        val single = MissionControlUiState(sessions = mapOf("b" to bare), order = listOf("b")).groupedByProject
        assertFalse(single.single().spansMultipleBranches)
    }

    @Test
    fun repositorySectionsAppearOnlyWhenTheyGroupSomething() {
        fun session(key: String, repo: String) = SessionSnapshot(
            sessionKey = key,
            agent = AgentKind.CLAUDE,
            projectName = repo.substringAfterLast('/'),
            repoRoot = repo,
            status = SessionStatus.RUNNING,
        )
        fun groups(vararg s: SessionSnapshot) = MissionControlUiState(
            sessions = s.associateBy { it.sessionKey },
            order = s.map { it.sessionKey },
        ).groupedByProject

        val a = session("a", "/r/app")
        val b = session("b", "/r/other")
        val wt = session("wt", "/r/app")
        // One run per repository: headers would group nothing.
        assertNull(repositorySectionsIfNeeded(groups(a, b)))
        // One repository: nothing to separate.
        assertNull(repositorySectionsIfNeeded(groups(a, wt)))
        assertEquals(listOf("/r/app", "/r/other"), repositorySectionsIfNeeded(groups(a, b, wt))?.map { it.groupKey })
    }

    @Test
    fun groupKeepsSessionOrderForEqualBranches() {
        fun session(key: String, branch: String?) = SessionSnapshot(
            sessionKey = key,
            agent = AgentKind.CLAUDE,
            projectName = "app",
            repoRoot = "/r/app",
            gitBranch = branch,
            status = SessionStatus.RUNNING,
        )
        val state = MissionControlUiState(
            sessions = listOf(session("a", null), session("b", "main"), session("c", "Main"), session("d", "dev"))
                .associateBy { it.sessionKey },
            order = listOf("a", "b", "c", "d"),
        )
        assertEquals(listOf("d", "b", "c", "a"), state.groupedByProject.single().sessions.map { it.sessionKey })
    }

    @Test
    fun demoDataShowsClaudeTitlePullRequestLineTotalsAndSpend() {
        val state = DemoMissionData.buildInitialMissionState(now = 1_800_000_000_000L)
        val gateway = state.sessions["demo:gateway"]!!
        assertEquals("Per-tenant rate limits", gateway.displayTitle)
        assertEquals("PR #1234 · Approved", gateway.visiblePullRequest?.fullText)
        assertNotNull(gateway.visiblePullRequest?.openableUrl)
        assertEquals("+156 \u221223", gateway.lineTotals?.displayText)
        val claude = state.quotas.first { it.agent == AgentKind.CLAUDE }
        assertEquals(
            listOf("5h", "7d", "Monthly spend"),
            claude.visibleWindows(1_800_000_000_000L).map { it.displayLabel },
        )
    }
}
