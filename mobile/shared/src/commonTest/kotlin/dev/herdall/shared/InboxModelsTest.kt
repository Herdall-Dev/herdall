package dev.herdall.shared

import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.demo.DemoMissionData
import dev.herdall.shared.i18n.HerdallLocale
import dev.herdall.shared.i18n.HerdallLocalization
import dev.herdall.shared.model.ActiveSubagent
import dev.herdall.shared.model.ActiveTool
import dev.herdall.shared.model.ActivityPhase
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.AgentQuota
import dev.herdall.shared.model.AgentSurface
import dev.herdall.shared.model.AnswerCapability
import dev.herdall.shared.model.ApprovalPosture
import dev.herdall.shared.model.GateFallbackInfo
import dev.herdall.shared.model.GatePromptKind
import dev.herdall.shared.model.GateQuestionItem
import dev.herdall.shared.model.GateQuestionOption
import dev.herdall.shared.model.HandoffCandidate
import dev.herdall.shared.model.HandoffResponse
import dev.herdall.shared.model.HistoryResponse
import dev.herdall.shared.model.HistoryState
import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.InboxFormat
import dev.herdall.shared.model.InboxSection
import dev.herdall.shared.model.LimitAdvice
import dev.herdall.shared.model.LimitAdviceKind
import dev.herdall.shared.model.MessageBoxKind
import dev.herdall.shared.model.PendingGateInfo
import dev.herdall.shared.model.QuotaAutoResumeInfo
import dev.herdall.shared.model.QuotaWindow
import dev.herdall.shared.model.RunMetadata
import dev.herdall.shared.model.RunNode
import dev.herdall.shared.model.SessionDigest
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.SteeringMode
import dev.herdall.shared.model.SubagentStatus
import dev.herdall.shared.model.WaitReason
import dev.herdall.shared.model.WaitingState
import kotlinx.serialization.json.Json
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Mirrored by `InboxModelsTests.swift`: keep the cases and the expected texts the same. */
class InboxModelsTest {
    private val now = 1_800_000_000_000L
    private val minute = 60_000L
    private val allOn = HostCapabilities(
        gateEnabled = true,
        canApprove = true,
        steeringEnabled = true,
        canSteer = true,
        remoteIdleReplyEnabled = true,
        openReplyEnabled = true,
        remoteOpenReplyEnabled = true,
    )
    private val allOff = HostCapabilities()

    @BeforeTest
    fun english() = HerdallLocalization.setLocaleOverride(HerdallLocale.EN)

    @AfterTest
    fun resetLocale() = HerdallLocalization.setLocaleOverride(null)

    private fun session(
        key: String,
        status: SessionStatus,
        agent: AgentKind = AgentKind.CLAUDE,
        ageMin: Long = 5,
        startedMin: Long = 60,
        waiting: WaitingState? = null,
        outcome: String? = null,
        error: String? = null,
        surface: AgentSurface = AgentSurface.CLI,
    ) = SessionSnapshot(
        sessionKey = key,
        agent = agent,
        surface = surface,
        projectName = "api-gateway",
        status = status,
        agentTitle = "Title $key",
        waiting = waiting,
        lastOutcomePreview = outcome,
        lastError = error,
        startedAtMs = now - startedMin * minute,
        statusChangedAtMs = now - ageMin * minute,
        lastEventAtMs = now - ageMin * minute,
    )

    private fun waitingSince(ageMin: Long) = WaitingState(reason = WaitReason.PERMISSION, sinceMs = now - ageMin * minute)

    private fun gate(
        kind: GatePromptKind = GatePromptKind.COMMAND,
        preview: String = "npm test",
        path: String? = null,
        tool: String = "Bash",
        expiresAtMs: Long = now + minute,
        remoteAllowed: Boolean = true,
        questions: List<GateQuestionItem> = emptyList(),
    ) = PendingGateInfo(
        gateId = "g1",
        payloadDigest = "d1",
        toolName = tool,
        commandPreview = preview,
        expiresAtMs = expiresAtMs,
        remoteAllowed = remoteAllowed,
        kind = kind,
        targetPath = path,
        questions = questions,
    )

    private fun asking(gate: PendingGateInfo?, agent: AgentKind = AgentKind.CLAUDE, reason: WaitReason = WaitReason.PERMISSION) =
        session(
            "a",
            SessionStatus.WAITING_INPUT,
            agent = agent,
            waiting = WaitingState(reason = reason, sinceMs = now - minute, gate = gate),
        )

    private fun state(vararg sessions: SessionSnapshot, quotas: List<AgentQuota> = emptyList()) =
        MissionControlUiState(
            sessions = sessions.associateBy { it.sessionKey },
            order = sessions.map { it.sessionKey },
            quotas = quotas,
        )

    // region Sections

    @Test
    fun everySessionAppearsOnceInTheFixedSectionOrder() {
        val mission = state(
            session("idle", SessionStatus.IDLE),
            session("run", SessionStatus.RUNNING),
            session("seen", SessionStatus.IDLE, outcome = "All good"),
            session("fresh", SessionStatus.IDLE, outcome = "All good"),
            session("stale", SessionStatus.STALE),
            session("ended", SessionStatus.ENDED),
            session("err", SessionStatus.ERROR, error = "Boom"),
            session("wait", SessionStatus.WAITING_INPUT, waiting = waitingSince(1)),
        )
        val seen = mapOf("seen" to now - 5 * minute)
        val groups = mission.inboxSections(seen, now)
        assertEquals(InboxSection.entries.toList(), groups.map { it.section })
        assertEquals(listOf("wait"), groups[0].rows.map { it.sessionKey })
        assertEquals(listOf("err"), groups[1].rows.map { it.sessionKey })
        assertEquals(listOf("fresh"), groups[2].rows.map { it.sessionKey })
        assertTrue(groups[2].rows.single().isUnread)
        assertEquals(listOf("run"), groups[3].rows.map { it.sessionKey })
        assertEquals(setOf("idle", "seen", "stale", "ended"), groups[4].rows.map { it.sessionKey }.toSet())
        assertEquals(mission.sessions.size, groups.sumOf { it.rows.size })

        // Empty sections are left out.
        assertEquals(
            listOf(InboxSection.WORKING),
            state(session("run", SessionStatus.RUNNING)).inboxSections(emptyMap(), now).map { it.section },
        )
        assertTrue(state().inboxSections(emptyMap(), now).isEmpty())
    }

    @Test
    fun oldNewsOfAnOpenWindowIsEarlierHoweverItEnded() {
        val mission = state(
            session("done", SessionStatus.IDLE, outcome = "All good").copy(keptOpen = true),
            session("err", SessionStatus.ERROR, error = "Boom").copy(keptOpen = true),
            session("wait", SessionStatus.WAITING_INPUT, waiting = waitingSince(1)).copy(keptOpen = true),
        )
        val groups = mission.inboxSections(emptyMap(), now)
        assertEquals(listOf(InboxSection.NEEDS_YOU, InboxSection.EARLIER), groups.map { it.section })
        assertEquals(setOf("done", "err"), groups[1].rows.map { it.sessionKey }.toSet())
        assertTrue(groups[1].rows.none { it.isUnread })
        assertTrue(mission.dismissibleErrorSessions.isEmpty())
        // The page of the session still says how it ended.
        val failed = session("err", SessionStatus.ERROR, error = "Boom")
        assertEquals(
            failed.detailStatusLine("studio-mac", now),
            failed.copy(keptOpen = true).detailStatusLine("studio-mac", now),
        )
    }

    @Test
    fun aNewHistoryPageStartsOverWithoutLosingAnOpenSession() {
        fun ended(key: String, ageMin: Long) = session(key, SessionStatus.ENDED, ageMin = ageMin)
        fun HistoryState.keys() = sessions.map { it.sessionKey }
        val first = HistoryState().withPage(HistoryResponse(listOf(ended("a", 1), ended("b", 2)), true), older = false)
        assertEquals(listOf("a", "b"), first.keys())
        assertTrue(first.hasMore && first.isLoaded)
        val all = first.withPage(HistoryResponse(listOf(ended("b", 2), ended("c", 3))), older = true)
        assertEquals(listOf("a", "b", "c"), all.keys())
        assertFalse(all.hasMore)
        // One may have come in behind the first page: it is asked for again.
        val again = all.withPage(HistoryResponse(listOf(ended("new", 0), ended("a", 1)), true), older = false)
        assertEquals(listOf("new", "a"), again.keys())
        assertTrue(again.hasMore)
        assertEquals("c", again.session("c")?.sessionKey)
        assertTrue(again.withPage(HistoryResponse(), older = false).sessions.isEmpty())
    }

    @Test
    fun theHistoryFollowsASessionThatWasBackInTheList() {
        val history = HistoryState(
            sessions = listOf(
                session("other", SessionStatus.ENDED, outcome = "Other", ageMin = 60),
                session("again", SessionStatus.ENDED, outcome = "Before", ageMin = 90).copy(replyRoute = "closed"),
            ),
        )
        val live = session("again", SessionStatus.IDLE, outcome = "After", ageMin = 1).copy(replyRoute = "terminal")
        val next = history.following(mapOf("again" to live, "new" to session("new", SessionStatus.IDLE)))
        assertEquals(listOf("again", "other"), next.sessions.map { it.sessionKey })
        assertEquals("After", next.session("again")?.lastOutcomePreview)
        assertTrue(next.session("again")!!.keptOpen)
        assertEquals(history, history.following(emptyMap()))

        // The page of a session has no route of its own once it left the list.
        assertEquals("closed", history.withRoute(live.copy(replyRoute = null)).replyRoute)
        assertNull(history.withRoute(session("new", SessionStatus.IDLE)).replyRoute)
    }

    @Test
    fun historyRowsLeaveOutWhatIsBackInTheList() {
        val history = HistoryState(
            sessions = listOf(
                session("back", SessionStatus.IDLE, outcome = "All good"),
                session("gone", SessionStatus.ENDED, outcome = "Shipped", ageMin = 3 * 24 * 60),
            ),
        )
        val row = history.rows(setOf("back"), now).single()
        assertEquals(listOf("gone", "3d", "Shipped"), listOf(row.sessionKey, row.timeLabel, row.line))
        assertFalse(row.isUnread)
        assertEquals("back", history.session("back")?.sessionKey)
        assertNull(history.session("other"))
        assertTrue(DemoMissionData.history(now).all { it.keptOpen && it.replyRoute == "closed" })
    }

    @Test
    fun needsYouPutsPinnedThenOldestFirstAndMutedLastWithoutCounting() {
        val mission = state(
            session("new", SessionStatus.WAITING_INPUT, waiting = waitingSince(1)),
            session("mutedPinned", SessionStatus.WAITING_INPUT, waiting = waitingSince(90)).copy(muted = true, pinned = true),
            session("old", SessionStatus.WAITING_INPUT, waiting = waitingSince(30)),
            session("pinned", SessionStatus.WAITING_INPUT, waiting = waitingSince(2)).copy(pinned = true),
        )
        val group = mission.inboxSections(emptyMap(), now).single()
        assertEquals(listOf("pinned", "old", "new", "mutedPinned"), group.rows.map { it.sessionKey })
        assertEquals(3, group.count)
        assertEquals(3, mission.needsYouCount)
        assertTrue(group.rows.last().isMuted)
    }

    @Test
    fun finishedSectionsAreNewestFirstAndWorkingRowsNeverJump() {
        val failed = state(
            session("e30", SessionStatus.ERROR, ageMin = 30, error = "x"),
            session("e2muted", SessionStatus.ERROR, ageMin = 2, error = "x").copy(muted = true),
            session("e9", SessionStatus.ERROR, ageMin = 9, error = "x").copy(),
            session("e40pinned", SessionStatus.ERROR, ageMin = 40, error = "x").copy(pinned = true),
        ).inboxSections(emptyMap(), now).single()
        assertEquals(listOf("e9", "e30", "e40pinned", "e2muted"), failed.rows.map { it.sessionKey })

        fun working(eventOrder: List<Long>) = state(
            session("b", SessionStatus.RUNNING, ageMin = eventOrder[0], startedMin = 20),
            session("a", SessionStatus.RUNNING, ageMin = eventOrder[1], startedMin = 50),
            session("p", SessionStatus.RUNNING, ageMin = eventOrder[2], startedMin = 5).copy(pinned = true),
        ).inboxSections(emptyMap(), now).single().rows.map { it.sessionKey }
        assertEquals(listOf("p", "a", "b"), working(listOf(1, 2, 3)))
        assertEquals(listOf("p", "a", "b"), working(listOf(3, 2, 1)))
    }

    // endregion

    // region Rows

    @Test
    fun waitingLineSaysWhatTheAgentWants() {
        fun line(gate: PendingGateInfo) = asking(gate).inboxLine
        assertEquals(
            "Wants to edit src/routes/login.ts",
            line(gate(GatePromptKind.FILE_EDIT, "Edit \u2192 src/routes/login.ts", "src/routes/login.ts", "Edit")),
        )
        assertEquals(
            "Wants to edit routes/login.ts",
            line(gate(GatePromptKind.FILE_EDIT, "Edit", "/Users/demo/code/api/src/routes/login.ts", "Edit")),
        )
        assertEquals("Wants to edit a file", line(gate(GatePromptKind.FILE_EDIT, "apply_patch", null, "apply_patch")))
        assertEquals("Wants to run npm test", line(gate()))
        assertEquals("Wants to run cd api \u2026", line(gate(preview = "\n  cd api\n  npm test\n")))
        assertEquals("Wants to run a command", line(gate(preview = "  ")))
        assertEquals("Has a plan for you to review", line(gate(GatePromptKind.PLAN_APPROVAL, "Plan", tool = "ExitPlanMode")))
        assertEquals("Wants to use WebFetch", line(gate(GatePromptKind.GENERIC, "{\"url\":\"x\"}", tool = "WebFetch")))
        assertEquals(
            "Wants to use create issue",
            line(gate(GatePromptKind.GENERIC, "{}", tool = "mcp__tracker__create_issue")),
        )
        assertEquals(
            "Which date format should the export use?",
            line(
                gate(
                    GatePromptKind.QUESTION,
                    "x",
                    questions = listOf(GateQuestionItem(question = "Which **date format** should the export use?")),
                ),
            ),
        )
    }

    @Test
    fun passiveWaitingLineNeverShowsPlaceholders() {
        fun line(
            reason: WaitReason,
            message: String? = null,
            tool: String? = null,
            target: String? = null,
        ) = session(
            "a",
            SessionStatus.WAITING_INPUT,
            waiting = WaitingState(reason, message, tool, target, sinceMs = now),
        ).inboxLine

        assertEquals("Wants to run npm run build", line(WaitReason.PERMISSION, null, "run_command", "npm run build"))
        assertEquals("Wants to edit src/a.ts", line(WaitReason.PERMISSION, "Approve Edit?", "Edit", "src/a.ts"))
        assertEquals("Wants to read src/a.ts", line(WaitReason.PERMISSION, null, "Read", "src/a.ts"))
        assertEquals("Wants to run rm old.log", line(WaitReason.PERMISSION, "rm old.log", "bash", null))
        assertEquals(
            "Waiting for your approval",
            line(WaitReason.PERMISSION, "Tool approval needed in Antigravity CLI"),
        )
        assertEquals("Has something for you to review", line(WaitReason.QUESTION, "Waiting for your review"))
        assertEquals("Use tabs or spaces?", line(WaitReason.QUESTION, "Use `tabs` or spaces?"))
        assertEquals("Waiting for your answer", line(WaitReason.QUESTION))
        assertEquals("Waiting for you", line(WaitReason.UNKNOWN))
        assertEquals("Waiting for you", session("a", SessionStatus.WAITING_INPUT).inboxLine)
    }

    @Test
    fun failedLineNamesTheLimitOrTheFirstLineOfTheError() {
        fun line(error: String?, headline: String? = null) = session("a", SessionStatus.ERROR, error = error)
            .copy(digest = headline?.let { SessionDigest(ActivityPhase.ERROR, it) })
            .inboxLine
        assertEquals("Hit its usage limit", line("Usage limit reached for this account"))
        assertEquals("Hit its usage limit", line("HTTP 429"))
        assertEquals("Hit its usage limit", line("RESOURCE_EXHAUSTED"))
        assertEquals("Hit its usage limit", line(null, "Quota / rate limit reached"))
        assertEquals("Build failed in core", line("\n**Build failed** in `core`\nsecond line"))
        assertEquals("Authentication failed", line(null, "Authentication failed"))
        assertEquals("Stopped with an error", line(null))
    }

    @Test
    fun finishedLineUsesARealDurationElseThePlainOutcome() {
        val done = session("a", SessionStatus.IDLE, outcome = "**Done**, see `README.md`")
        assertEquals("Done, see README.md", done.inboxLine)
        assertEquals("Finished in 18 min", done.copy(lastTurnDurationMs = 18 * minute + 20_000L).inboxLine)
        assertEquals("Finished in 45 sec", done.copy(lastTurnDurationMs = 45_000L).inboxLine)
        assertEquals("Finished in 1 h 12 min", done.copy(lastTurnDurationMs = 72 * minute).inboxLine)
        assertEquals("Done, see README.md", done.copy(lastTurnDurationMs = 300L).inboxLine)
        assertEquals("Finished", session("a", SessionStatus.ENDED).inboxLine)
        assertEquals("Ready for the next task", session("a", SessionStatus.IDLE).inboxLine)
        assertEquals("No news for a while", session("a", SessionStatus.STALE).inboxLine)
    }

    @Test
    fun workingLineAndStepText() {
        val base = session("a", SessionStatus.RUNNING)
        assertEquals("Working", base.inboxLine)
        assertNull(base.stepText)
        val steps = listOf(
            RunNode("1", "Read the code", "done"),
            RunNode("2", "Run the tests", "active"),
            RunNode("3", "Clean up", "pending"),
        )
        val stepped = base.copy(planSteps = steps, digest = SessionDigest(ActivityPhase.EDITING, "Editing a.ts"))
        assertEquals("Run the tests", stepped.inboxLine)
        assertEquals("Step 2 of 3", stepped.stepText)
        assertEquals("Step 3 of 3", base.copy(planSteps = steps.map { it.copy(state = "done") }).stepText)
        assertEquals(
            "Round 14 of 20",
            base.copy(run = RunMetadata(iterationCurrent = 14, iterationTotal = 20)).stepText,
        )
        // Subagents say more than the step they belong to.
        val subagents = List(3) { ActiveSubagent(id = "s$it") } + ActiveSubagent(id = "d", status = SubagentStatus.DONE)
        assertEquals("3 subagents running", stepped.copy(activeSubagents = subagents).inboxLine)
        assertEquals("1 subagent running", base.copy(activeSubagents = subagents.take(1)).inboxLine)
        assertEquals("Editing a.ts", stepped.copy(planSteps = emptyList()).inboxLine)
        assertEquals(
            "Planning the next step",
            base.copy(digest = SessionDigest(ActivityPhase.PLANNING, "Thinking on task")).inboxLine,
        )
        assertEquals(
            "Running npm test",
            base.copy(activeTools = listOf(ActiveTool(name = "Bash", targetSummary = "npm test"))).inboxLine,
        )
        // The step belongs to work in progress only.
        assertEquals("Step 2 of 3", stepped.inboxRow(emptyMap(), now).stepText)
        assertNull(stepped.copy(status = SessionStatus.ERROR, lastError = "x").inboxRow(emptyMap(), now).stepText)
    }

    @Test
    fun rowCarriesPlaceTimeAndASpokenLabelThatStartsWithTheState() {
        val row = asking(gate()).copy(pinned = true, muted = true).inboxRow(emptyMap(), now)
        assertEquals("Title a", row.title)
        assertEquals("api-gateway \u00b7 Claude", row.place)
        assertEquals("1m", row.timeLabel)
        assertEquals(
            "Needs you. Title a. Wants to run npm test. api-gateway, Claude. 1 minute. Pinned. Muted",
            row.accessibilityLabel,
        )
        assertEquals("api-gateway \u00b7 Claude on build-box", asking(gate()).inboxRow(emptyMap(), now, "build-box").place)
        assertEquals(
            "api-gateway \u00b7 Claude on your computer",
            asking(gate()).inboxRow(emptyMap(), now, "This Mac").place,
        )
        assertEquals("api-gateway \u00b7 Claude", asking(gate()).inboxRow(emptyMap(), now, "  ").place)
        val noProject = asking(gate()).copy(projectName = "", projectRoot = null).inboxRow(emptyMap(), now, "")
        assertEquals("Claude" to "Claude", noProject.place to noProject.repoName)
        assertEquals("Gemini", session("g", SessionStatus.IDLE, AgentKind.GEMINI).plainAgentName)
        assertEquals("Cursor", session("c", SessionStatus.IDLE, AgentKind.GROK, surface = AgentSurface.IDE).plainAgentName)
        assertEquals("Claude on studio-mac \u00b7 waiting 1m", asking(gate()).detailStatusLine("studio-mac", now))
        assertEquals("Claude \u00b7 waiting now", asking(gate()).detailStatusLine(null, now - minute))
        assertEquals(
            "Claude \u00b7 finished 5m ago",
            session("d", SessionStatus.IDLE, outcome = "x").detailStatusLine(null, now),
        )
        assertEquals("api-gateway \u00b7 main", asking(gate()).copy(gitBranch = " main ").repoBranchLine)
    }

    @Test
    fun timeLabelsAreCompact() {
        fun label(ageMs: Long) = InboxFormat.timeLabel(now - ageMs, now)
        assertEquals("now", label(59_000L))
        assertEquals("now", label(-5_000L))
        assertEquals("1m", label(minute))
        assertEquals("59m", label(59 * minute))
        assertEquals("2h", label(150 * minute))
        assertEquals("3d", label(3 * 24 * 60 * minute))
        assertEquals("", InboxFormat.timeLabel(0L, now))
        assertEquals("2 hours", InboxFormat.spokenTime(now - 150 * minute, now))
    }

    @Test
    fun theDetailLineSaysFinishedOnlyWhenSomethingFinished() {
        fun detail(session: SessionSnapshot, at: Long = now) = session.detailStatusLine(null, at)
        val quiet = session("s", SessionStatus.STALE, ageMin = 120, outcome = "An older answer")
        val opened = session("o", SessionStatus.IDLE)
        assertEquals("Claude \u00b7 no news for 2h", detail(quiet))
        assertEquals("Claude \u00b7 idle 5m", detail(opened))
        assertEquals("Claude \u00b7 idle", detail(opened, now - 5 * minute))
        assertEquals("Claude \u00b7 finished 5m ago", detail(opened.copy(lastTurnDurationMs = 90_000L)))
        assertEquals("Claude \u00b7 finished 5m ago", detail(session("e", SessionStatus.ENDED)))
        HerdallLocalization.setLocaleOverride(HerdallLocale.TR)
        assertEquals("Claude \u00b7 2 saattir haber yok", detail(quiet))
        assertEquals("Claude \u00b7 5 dakikadır boşta", detail(opened))
        assertEquals("Claude \u00b7 3 gündür çalışıyor", detail(session("r", SessionStatus.RUNNING, ageMin = 72 * 60)))
        assertEquals("Claude \u00b7 az önce sordu", detail(asking(gate()), now - minute))
    }

    @Test
    fun activityKeepsFileNamesAndEmojiWhole() {
        fun line(headline: String) = session("a", SessionStatus.RUNNING)
            .copy(digest = SessionDigest(ActivityPhase.EDITING, headline)).inboxLine
        assertEquals("Editing __init__.py", line("Editing __init__.py"))
        assertEquals("rm *.log *.tmp", line("rm *.log *.tmp"))
        assertEquals("Building and testing", line("Building & testing"))
        // 198 letters and an emoji: the cut would fall inside the emoji.
        val cut = line("x".repeat(198) + "\uD83D\uDE80" + "yyy")
        assertEquals("x".repeat(198) + "\u2026", cut)
        // Joined emoji, skin tones and accents stay whole as well.
        for (emoji in listOf("\uD83D\uDC68\u200D\uD83D\uDCBB", "\uD83D\uDC4D\uD83C\uDFFD", "e\u0301\u0302")) {
            assertEquals("x".repeat(197) + "\u2026", line("x".repeat(197) + emoji + "yyy"))
        }
        val spaced = session("a", SessionStatus.IDLE, outcome = null).copy(lastOutcomeDetail = "a\u00A0\u00A0b")
        assertEquals("a b", spaced.inboxLine)
        // Whatever starts a new line anywhere hides text behind "\u2026".
        for (lineBreak in listOf("\n", "\r\n", "\u000B", "\u000C", "\u0085", "\u2028", "\u2029")) {
            assertEquals("rm -rf \u2026", line("rm -rf${lineBreak}x"))
        }
        HerdallLocalization.setLocaleOverride(HerdallLocale.TR)
        assertEquals("Rust testlerini çalıştırıyor", line("Running Rust tests"))
        assertEquals("Çalıştırılıyor: Docker Compose", line("Running Docker Compose"))
    }

    // endregion

    // region Answering

    @Test
    fun aLiveGateIsAnsweredHereOnlyWhenThisDeviceMay() {
        fun capability(session: SessionSnapshot, caps: HostCapabilities) =
            session.answerState(caps, "studio-mac", now)?.capability
        assertEquals(AnswerCapability.ANSWER_HERE, capability(asking(gate()), allOn))
        assertEquals(AnswerCapability.ANSWER_HERE, capability(asking(gate(expiresAtMs = 0L)), allOn))
        assertEquals(AnswerCapability.OFF_FOR_THIS_DEVICE, capability(asking(gate()), allOff))
        assertEquals(AnswerCapability.OFF_FOR_THIS_DEVICE, capability(asking(gate(remoteAllowed = false)), allOn))
        assertEquals(AnswerCapability.TIMED_OUT, capability(asking(gate(expiresAtMs = now)), allOn))
        assertEquals(AnswerCapability.TIMED_OUT, capability(asking(gate(expiresAtMs = now - 1)), allOff))
        assertNull(session("r", SessionStatus.RUNNING).answerState(allOn, null, now))
        assertEquals("Answer here for 0:47", gate(expiresAtMs = now + 47_000L).answerWindowLabel(now))
    }

    @Test
    fun withoutAGateTheReasonDecides() {
        fun after(reason: String, atMs: Long = now - minute, caps: HostCapabilities = allOn) =
            asking(null).copy(lastGateFallback = GateFallbackInfo("g0", reason, atMs)).answerState(caps, "studio-mac", now)!!

        val timedOut = after("timeout")
        assertEquals(AnswerCapability.TIMED_OUT, timedOut.capability)
        assertEquals("Not answered in time. Claude is still asking in the terminal on studio-mac.", timedOut.sentence)
        assertFalse(timedOut.canAnswerHere)
        assertEquals("Answered on studio-mac.", after("answered_on_host").sentence)
        assertEquals("Claude is asking in the terminal on studio-mac.", after("shutdown").sentence)
        // An unknown wire value is never a crash and never a claim.
        assertEquals(AnswerCapability.IN_TERMINAL, after("moon_phase").capability)
        // A fallback from an earlier request says nothing about this one.
        assertEquals(AnswerCapability.IN_TERMINAL, after("timeout", atMs = now - 5 * minute).capability)
        assertEquals(AnswerCapability.OFF_FOR_THIS_DEVICE, after("timeout", now - 5 * minute, allOff).capability)

        val off = asking(null).answerState(allOff, "studio-mac", now)!!
        assertTrue(off.canBeSwitchedOn)
        assertEquals(
            "Answering from this device is off. You can switch it on in Herdall on studio-mac.",
            off.sentence,
        )
        // The agent never asks in this mode, so switching it on would change nothing.
        val ungated = asking(null).copy(approvalPosture = ApprovalPosture("ungated", "Approvals off"))
        assertEquals(AnswerCapability.IN_TERMINAL, ungated.answerState(allOff, null, now)?.capability)
        val future = asking(null).copy(approvalPosture = ApprovalPosture("future", "x"))
        assertEquals(AnswerCapability.OFF_FOR_THIS_DEVICE, future.answerState(allOff, null, now)?.capability)
    }

    @Test
    fun onTheComputerItselfNoHostIsNamed() {
        val late = asking(gate(expiresAtMs = now - 1)).answerState(allOn, null, now)!!
        assertEquals("Not answered in time. Claude is still asking in the terminal.", late.sentence)
        assertEquals(
            "Answering from Herdall is off. You can switch it on in Settings.",
            asking(gate()).answerState(allOff, null, now)?.sentence,
        )
        val editor = asking(null, AgentKind.GROK).copy(surface = AgentSurface.IDE).answerState(allOn, null, now)!!
        assertEquals("Cursor is asking in its own window.", editor.sentence)
    }

    @Test
    fun passiveOnlyAgentsAreOnlyAnsweredInTheirOwnWindow() {
        for (agent in listOf(AgentKind.ANTIGRAVITY, AgentKind.CLINE, AgentKind.WINDSURF)) {
            val answer = asking(null, agent).answerState(allOff, "studio-mac", now)!!
            assertEquals(AnswerCapability.ONLY_IN_AGENT, answer.capability)
            assertEquals("${agent.displayName} only takes answers in its own window.", answer.sentence)
            assertEquals("This one waits for you on studio-mac.", answer.detail)
        }
        for (agent in listOf(AgentKind.CLAUDE, AgentKind.CODEX, AgentKind.OPENCODE, AgentKind.GEMINI, AgentKind.GROK)) {
            assertEquals(AnswerCapability.IN_TERMINAL, asking(null, agent).answerState(allOn, null, now)?.capability)
        }
    }

    // endregion

    // region Message box

    @Test
    fun messageBoxFollowsTheSession() {
        fun box(session: SessionSnapshot, caps: HostCapabilities = allOn) = session.messageBox(caps, "studio-mac", now)

        val codex = box(session("a", SessionStatus.RUNNING, AgentKind.CODEX))
        assertEquals(MessageBoxKind.RUNNING_NOTE, codex.kind)
        assertEquals("Note for Codex's next step", codex.placeholder)
        // Codex only reads notes when a turn ends, so the confirmation must not promise the next step.
        assertEquals(SteeringMode.TURN_END, codex.noteMode)
        assertEquals("Codex gets it when this turn ends.", codex.noteConfirmation)
        val claude = box(session("a", SessionStatus.RUNNING))
        assertEquals(SteeringMode.WHISPER, claude.noteMode)
        assertEquals("Claude gets it at the next step.", claude.noteConfirmation)

        val cursor = box(session("a", SessionStatus.RUNNING, AgentKind.GROK, surface = AgentSurface.IDE))
        assertEquals(MessageBoxKind.UNAVAILABLE, cursor.kind)
        assertEquals("Cursor does not take notes while it works.", cursor.reason)
        assertEquals(
            "Notes from this device are off. You can switch them on in Herdall on studio-mac.",
            box(session("a", SessionStatus.RUNNING), allOff).reason,
        )

        val gemini = box(session("a", SessionStatus.IDLE, AgentKind.GEMINI))
        assertEquals(MessageBoxKind.REPLY, gemini.kind)
        assertEquals("Reply to Gemini", gemini.placeholder)
        assertEquals(MessageBoxKind.REPLY, box(session("a", SessionStatus.ENDED)).kind)
        assertEquals(MessageBoxKind.REPLY, box(session("a", SessionStatus.ERROR, error = "Build failed")).kind)
        assertEquals(
            "Replies from this device are off. You can switch them on in Herdall on studio-mac.",
            box(session("a", SessionStatus.IDLE), allOff).reason,
        )
        // An idle Codex has no turn that could end: its note waits for the next one.
        assertEquals(
            "Codex gets it when its next turn ends.",
            box(session("a", SessionStatus.IDLE, AgentKind.CODEX), allOn.copy(remoteIdleReplyEnabled = false)).noteConfirmation,
        )
        // Without replies a note still reaches an open session at its next step.
        assertEquals(MessageBoxKind.RUNNING_NOTE, box(session("a", SessionStatus.IDLE, AgentKind.OPENCODE)).kind)
        assertEquals(
            "OpenCode cannot continue from here. Use it on studio-mac.",
            box(session("a", SessionStatus.ENDED, AgentKind.OPENCODE)).reason,
        )
        assertEquals(
            "OpenCode hit its usage limit. Continue with another agent.",
            box(session("a", SessionStatus.ERROR, AgentKind.OPENCODE, error = "Usage limit reached")).reason,
        )
    }

    @Test
    fun aLinuxComputerIsNeverSaidToHaveASwitchItLacks() {
        val off = HostCapabilities(hostOs = "linux")
        fun box(status: SessionStatus, route: String? = null, caps: HostCapabilities = off, host: String = "build-box") =
            session("a", status).copy(replyRoute = route).messageBox(caps, host, now).reason
        fun answer(agent: AgentKind) = asking(gate(), agent).answerState(off, "build-box", now)!!.sentence

        assertEquals(
            "Replies to open sessions are off for this phone. You can switch them on with “herdall replies” on build-box.",
            box(SessionStatus.IDLE, "open", off.copy(openReplyEnabled = true)),
        )
        assertEquals(
            "Claude is still open. To send your reply there, run “herdall replies” on build-box first.",
            box(SessionStatus.IDLE, "setup"),
        )
        // No command switches these on.
        assertEquals("Replies from this device are off.", box(SessionStatus.IDLE, "closed"))
        assertEquals("Notes from this device are off.", box(SessionStatus.RUNNING))
        // `herdall gate` is for Claude Code only.
        assertEquals(
            "Answering from this device is off. You can switch it on with “herdall gate” on build-box.",
            answer(AgentKind.CLAUDE),
        )
        assertEquals("Answering from this device is off.", answer(AgentKind.CODEX))

        HerdallLocalization.setLocaleOverride(HerdallLocale.TR)
        assertEquals(
            "Açık oturumlara yanıt bu telefon için kapalı. build-box üzerinde “herdall replies” komutuyla açabilirsin.",
            box(SessionStatus.IDLE, "open"),
        )
        assertEquals(
            "Açık oturumlara yanıt bu telefon için kapalı. Bilgisayarında “herdall replies” komutuyla açabilirsin.",
            box(SessionStatus.IDLE, "open", host = "Herdall Host"),
        )
        assertEquals(
            "Claude hâlâ açık. Yanıtını oraya göndermek için önce build-box üzerinde “herdall replies” çalıştır.",
            box(SessionStatus.IDLE, "setup"),
        )
    }

    private val finishedStates = listOf(SessionStatus.ERROR, SessionStatus.IDLE, SessionStatus.STALE, SessionStatus.ENDED)

    @Test
    fun aFinishedSessionTakesTheReplyWhereItsRouteLeads() {
        fun reason(route: String, caps: HostCapabilities = allOn, host: String? = "studio-mac") =
            session("a", SessionStatus.IDLE).copy(replyRoute = route).messageBox(caps, host, now).reason

        // Any agent, also one that cannot be continued in a new run or may not be from here.
        for (status in finishedStates) {
            val open = session("a", status, AgentKind.OPENCODE).copy(replyRoute = "open")
            val box = open.messageBox(allOn.copy(remoteIdleReplyEnabled = false), "studio-mac", now)
            assertEquals(MessageBoxKind.REPLY, box.kind, status.name)
            assertEquals("Reply to OpenCode", box.placeholder)
        }
        assertEquals(
            "Replies to open sessions are off for this phone. You can switch them on in Herdall on studio-mac.",
            reason("open", allOn.copy(remoteOpenReplyEnabled = false)),
        )
        assertEquals(
            "Claude is still open. Herdall on studio-mac can send your reply there once that is switched on.",
            reason("setup", allOff),
        )
        assertEquals(
            "Claude is still open. Herdall can send your reply there once that is switched on.",
            reason("setup", allOff, host = null),
        )
        assertEquals("This session does not take messages yet. Reply in its window, or open it again once.", reason("setup"))
        assertEquals("You stopped Claude. Type in its window to go on.", reason("stopped"))
        assertEquals("Claude is still open. Reply in its window.", reason("terminal"))
        assertEquals("Claude is still open. Reply in its window.", reason("something_new"))
    }

    @Test
    fun aClosedSessionContinuesInANewRunAlsoWhenItWentQuiet() {
        fun box(status: SessionStatus, agent: AgentKind = AgentKind.CLAUDE, caps: HostCapabilities = allOn) =
            session("a", status, agent).copy(replyRoute = "closed").messageBox(caps, "studio-mac", now)
        for (status in finishedStates) assertEquals(MessageBoxKind.REPLY, box(status).kind, status.name)
        assertEquals(
            "Replies from this device are off. You can switch them on in Herdall on studio-mac.",
            box(SessionStatus.IDLE, caps = allOn.copy(remoteIdleReplyEnabled = false)).reason,
        )
        assertEquals("OpenCode cannot continue from here. Use it on studio-mac.", box(SessionStatus.IDLE, AgentKind.OPENCODE).reason)
    }

    @Test
    fun aFinishedSessionWithARouteNeverOffersANote() {
        val routes = listOf("open", "setup", "stopped", "terminal", "closed", "something_new")
        val onlyNotes = HostCapabilities(steeringEnabled = true, canSteer = true)
        for (status in finishedStates) for (route in routes) for (agent in listOf(AgentKind.CLAUDE, AgentKind.OPENCODE)) {
            for (caps in listOf(allOn, onlyNotes)) {
                val box = session("a", status, agent).copy(replyRoute = route).messageBox(caps, null, now)
                assertNull(box.noteMode, "$status $route")
                assertTrue(box.kind != MessageBoxKind.RUNNING_NOTE, "$status $route")
            }
        }
        // The usage limit comes first, and an older computer still takes a note for the next step.
        val limited = session("a", SessionStatus.ERROR, error = "Usage limit reached").copy(replyRoute = "open")
        assertEquals("Claude hit its usage limit. Continue with another agent.", limited.messageBox(allOn, null, now).reason)
        val noReplies = allOn.copy(remoteIdleReplyEnabled = false)
        assertEquals(MessageBoxKind.RUNNING_NOTE, session("a", SessionStatus.STALE).messageBox(noReplies, null, now).kind)
    }

    @Test
    fun messageBoxWhileWaitingIsOnlyForASingleOpenQuestion() {
        val options = listOf(GateQuestionOption("A"), GateQuestionOption("B"))
        fun question(vararg items: GateQuestionItem, expiresAtMs: Long = now + minute) =
            asking(gate(GatePromptKind.QUESTION, "x", questions = items.toList(), expiresAtMs = expiresAtMs))

        val one = question(GateQuestionItem(question = "Which?", options = options)).messageBox(allOn, null, now)
        assertEquals(MessageBoxKind.ANSWER, one.kind)
        assertEquals("Another answer", one.placeholder)
        assertEquals(
            "Your answer",
            question(GateQuestionItem(question = "Name?")).messageBox(allOn, null, now).placeholder,
        )
        assertEquals(
            "Answer each question above.",
            question(GateQuestionItem(question = "A?"), GateQuestionItem(question = "B?")).messageBox(allOn, null, now).reason,
        )
        assertEquals(
            "Not answered in time. Claude is still asking in the terminal.",
            question(GateQuestionItem(question = "Which?"), expiresAtMs = now - 1).messageBox(allOn, null, now).reason,
        )
        val approval = asking(gate()).messageBox(allOn, null, now)
        assertEquals(MessageBoxKind.UNAVAILABLE, approval.kind)
        assertEquals("Answer the request first.", approval.reason)
        // A note stays possible from the menu.
        assertEquals(SteeringMode.WHISPER, approval.noteMode)
        assertNull(asking(gate()).messageBox(allOn.copy(canSteer = false), null, now).noteMode)
    }

    // endregion

    // region Limits and handoff

    private fun quota(agent: AgentKind, vararg windows: Pair<String, Int>, updatedMin: Long = 1) = AgentQuota(
        agent = agent,
        windows = windows.map { (label, left) -> QuotaWindow(label, left, resetsAtMs = now + 60 * minute) },
        updatedAtMs = now - updatedMin * minute,
    )

    @Test
    fun limitsShowPercentLeftTightestFirst() {
        val limits = state(
            quotas = listOf(
                quota(AgentKind.CODEX, "7d" to 71, "5h" to 82),
                quota(AgentKind.GEMINI),
                quota(AgentKind.CLAUDE, "5h" to 24, "7d" to 58),
            ),
        ).limitSummaries(now)
        assertEquals(listOf("Claude 24% left", "Codex 82% left"), limits.map { it.barLine })
        assertEquals(listOf(true, false), limits.map { it.isLow })
        assertEquals("Codex 82%", limits[1].shortBarLine)
        assertEquals(now + 60 * minute, limits[0].resetsAtMs)
        assertEquals(listOf("5-hour", "Weekly"), limits[1].windows.map { it.title })
        assertEquals("Claude. 5-hour, 24% left. Weekly, 58% left", limits[0].accessibilityLabel)
        assertFalse(limits[0].isStale)
    }

    @Test
    fun aLowLongerWindowTakesOverAndEdgesHold() {
        fun one(quota: AgentQuota) = state(quotas = listOf(quota)).limitSummaries(now).single()
        assertEquals("Weekly", one(quota(AgentKind.CLAUDE, "5h" to 90, "7d" to 25)).headline.title)
        assertEquals("5-hour", one(quota(AgentKind.CLAUDE, "5h" to 90, "7d" to 26)).headline.title)
        assertTrue(one(quota(AgentKind.CLAUDE, "5h" to 25)).isLow)
        assertFalse(one(quota(AgentKind.CLAUDE, "5h" to 26)).isLow)
        assertEquals(100, one(quota(AgentKind.CLAUDE, "5h" to 140)).percentLeft)
        val stale = one(quota(AgentKind.CLAUDE, "5h" to 40, updatedMin = 120))
        assertTrue(stale.isStale)
        assertEquals("Updated 2h ago", stale.staleText)
        val spend = AgentQuota(AgentKind.CLAUDE, listOf(QuotaWindow("spend", 64, null, "fortnightly")), now)
        assertEquals("Spend limit", one(spend).headline.title)
        assertTrue(state(quotas = listOf(quota(AgentKind.CLAUDE, "5h" to 40, updatedMin = 60 * 25))).limitSummaries(now).isEmpty())
    }

    @Test
    fun handoffChoicesAgreeWithTheLimits() {
        val mission = state(quotas = listOf(quota(AgentKind.CODEX, "5h" to 82, "7d" to 71)))
        val response = HandoffResponse(
            sessionKey = "a",
            sourceAgent = AgentKind.OPENCODE,
            recommendedTarget = AgentKind.CODEX,
            candidates = listOf(
                HandoffCandidate(AgentKind.CODEX, "Codex CLI", bindingRemainingPct = 71),
                HandoffCandidate(AgentKind.CLAUDE, "Claude Code", bindingRemainingPct = 24),
                HandoffCandidate(AgentKind.GEMINI, "Gemini CLI"),
                HandoffCandidate(AgentKind.GROK, "Grok", exhausted = true),
            ),
        )
        val choices = mission.handoffChoices(response, now)
        assertEquals(listOf("82% left", "24% left", "No limit data", "Limit reached"), choices.map { it.limitLine })
        assertEquals(listOf(true, false, false, false), choices.map { it.isRecommended })
        assertEquals(listOf(false, true, false, true), choices.map { it.isLow })
        assertEquals("Gemini", choices[2].name)
        assertEquals(-1, choices[2].percentLeftOrMinusOne)
        assertTrue(choices[3].isExhausted)
        // An older daemon does not offer the agent the session already has.
        assertTrue(choices.none { it.isSameAgent })
    }

    @Test
    fun theSameAgentIsAFreshSession() {
        val response = HandoffResponse(
            sessionKey = "a",
            sourceAgent = AgentKind.CLAUDE,
            recommendedTarget = AgentKind.CLAUDE,
            candidates = listOf(
                HandoffCandidate(AgentKind.CLAUDE, "Claude Code", bindingRemainingPct = 40),
                HandoffCandidate(AgentKind.CODEX, "Codex CLI", bindingRemainingPct = 71),
            ),
        )
        val choices = state().handoffChoices(response, now)
        assertEquals(listOf("New Claude session", "Codex"), choices.map { it.name })
        assertEquals(listOf(true, false), choices.map { it.isSameAgent })
        assertEquals(listOf(true, false), choices.map { it.isRecommended })
        assertEquals("a new Claude session", response.nameInSentence(AgentKind.CLAUDE))
        assertEquals("Codex", response.nameInSentence(AgentKind.CODEX))
        HerdallLocalization.setLocaleOverride(HerdallLocale.TR)
        assertEquals("Yeni Claude oturumu", state().handoffChoices(response, now).first().name)
        assertEquals("Yeni Claude oturumu", response.nameInSentence(AgentKind.CLAUDE))
    }

    private fun limited(agent: AgentKind = AgentKind.CLAUDE, autoResume: String? = null) =
        session("a", SessionStatus.ERROR, agent, error = "Usage limit reached")
            .copy(quotaAutoResume = autoResume?.let { QuotaAutoResumeInfo(it, null, now - 90 * minute) })

    private fun window(label: String, left: Int, resetInMin: Long?) =
        QuotaWindow(label, left, resetsAtMs = resetInMin?.let { now + it * minute })

    private fun advice(
        vararg windows: QuotaWindow,
        session: SessionSnapshot = limited(),
        quotaAgent: AgentKind = session.agent,
    ) = session.limitAdvice(listOf(AgentQuota(quotaAgent, windows.toList(), now - minute)), now)

    @Test
    fun aClaudeLimitThatResetsSoonAsksToWait() {
        fun wait(resetInMin: Long) = LimitAdvice(LimitAdviceKind.WAIT, now + resetInMin * minute)
        fun handOff(resetInMin: Long?) =
            LimitAdvice(LimitAdviceKind.HAND_OFF, resetInMin?.let { now + it * minute })

        assertEquals(wait(120), advice(window("5h", 0, 120), window("7d", 41, 5_000)))
        // A day is the longest wait.
        assertEquals(wait(24 * 60), advice(window("7d", 0, 24 * 60)))
        assertEquals(handOff(24 * 60 + 1), advice(window("7d", 0, 24 * 60 + 1)))
        // Both windows are used up: the later reset decides.
        assertEquals(wait(300), advice(window("5h", 0, 120), window("7d", 0, 300)))
        assertEquals(handOff(5_000), advice(window("5h", 0, 120), window("7d", 0, 5_000)))
        // Claude resumes a minute or two after the reset; ten minutes later it did not.
        assertEquals(wait(-5), advice(window("5h", 0, -5)))
        assertEquals(wait(-10), advice(window("5h", 0, -10)))
        assertEquals(handOff(null), advice(window("5h", 0, -11)))
        assertEquals(wait(90), advice(window("5h", 0, -11), window("7d", 0, 90)))
        // Nothing known about the reset.
        assertEquals(handOff(null), advice(window("5h", 0, null)))
        assertEquals(handOff(null), advice(window("5h", 12, 120)))
        assertEquals(handOff(null), limited().limitAdvice(emptyList(), now))
        assertEquals(handOff(null), advice(window("5h", 0, 120), quotaAgent = AgentKind.CODEX))
        // A spend limit does not come back with the 5-hour window.
        assertEquals(handOff(120), advice(window("spend", 0, 120)))
        assertEquals(handOff(120), advice(window("5h", 0, 120), window("spend", 0, null)))
        assertEquals(wait(120), advice(window("5h", 0, 120), window("spend", 30, 9_000)))
    }

    @Test
    fun limitAdviceFollowsTheAgentAndItsAutoResume() {
        val soon = window("5h", 0, 120)
        assertEquals(LimitAdviceKind.HAND_OFF, advice(soon, session = limited(autoResume = "disabled"))?.kind)
        assertEquals(LimitAdviceKind.HAND_OFF, advice(soon, session = limited(autoResume = "stale"))?.kind)
        assertEquals(LimitAdviceKind.WAIT, advice(soon, session = limited(autoResume = "fired"))?.kind)
        assertEquals(LimitAdviceKind.WAIT, advice(soon, session = limited(autoResume = "future"))?.kind)
        assertEquals(
            LimitAdvice(LimitAdviceKind.HAND_OFF, now + 120 * minute),
            advice(soon, session = limited(AgentKind.CODEX)),
        )
        assertNull(advice(soon, session = session("a", SessionStatus.ERROR, error = "Build failed")))
        assertNull(advice(soon, session = session("a", SessionStatus.RUNNING)))
    }

    @Test
    fun limitTextsNameTheResetAndPromiseNothing() {
        val wait = LimitAdvice(LimitAdviceKind.WAIT, now + 120 * minute)
        val other = LimitAdvice(LimitAdviceKind.HAND_OFF, now + 5_000 * minute)
        assertEquals(
            "The limit resets at 16:40. Claude usually continues by itself then if you leave it open.",
            wait.sentence(null, "16:40", now),
        )
        assertEquals(
            "The limit resets tomorrow at 09:00. Claude usually continues by itself then if you leave it open.",
            wait.sentence("tomorrow", "09:00", now),
        )
        assertEquals(
            "Press Esc in Claude or close it first. Otherwise it continues at 16:40 and both agents change the same files.",
            wait.handoffWarning(null, "16:40"),
        )
        assertEquals(
            "The limit resets Sunday at 09:00.",
            other.sentence("Sunday", "09:00", now),
        )
        assertNull(other.handoffWarning("Sunday", "09:00"))
        assertNull(LimitAdvice(LimitAdviceKind.HAND_OFF, null).sentence(null, "", now))
        assertNull(LimitAdvice(LimitAdviceKind.HAND_OFF, now - minute).sentence(null, "16:40", now))

        fun reason(advice: LimitAdvice?) = limited().messageBox(allOn, "studio-mac", now, advice)
        assertEquals(MessageBoxKind.UNAVAILABLE, reason(wait).kind)
        assertEquals("Claude hit its usage limit.", reason(wait).reason)
        assertEquals("Claude hit its usage limit. Continue with another agent.", reason(other).reason)
        assertEquals("Claude hit its usage limit. Continue with another agent.", reason(null).reason)

        HerdallLocalization.setLocaleOverride(HerdallLocale.TR)
        assertEquals(
            "Sınır 16:40 saatinde yenilenir. Açık bırakırsan Claude genellikle kendisi devam eder.",
            wait.sentence(null, "16:40", now),
        )
        assertEquals(
            "Önce Claude'da Esc'e bas ya da pencereyi kapat. Yoksa yarın 09:00 saatinde kendisi devam eder ve iki ajan aynı dosyaları değiştirir.",
            wait.handoffWarning("yarın", "09:00"),
        )
        assertEquals(
            "Sınır Pazar 09:00 saatinde yenilenir.",
            other.sentence("Pazar", "09:00", now),
        )
        assertEquals("Claude kullanım sınırına ulaştı.", reason(wait).reason)
    }

    // endregion

    @Test
    fun turkishTextsAreComplete() {
        HerdallLocalization.setLocaleOverride(HerdallLocale.TR)
        assertEquals(
            listOf("Seni bekliyor", "Başarısız", "Bitti", "Çalışıyor", "Daha önce"),
            InboxSection.entries.map { it.title },
        )
        val edit = asking(gate(GatePromptKind.FILE_EDIT, "Edit", "src/routes/login.ts", "Edit"))
        assertEquals("src/routes/login.ts dosyasını düzenlemek istiyor", edit.inboxLine)
        assertEquals("Çalıştırmak istiyor: npm test", asking(gate()).inboxLine)
        assertEquals("1 dk", edit.inboxRow(emptyMap(), now).timeLabel)
        assertEquals("şimdi", InboxFormat.timeLabel(now, now))
        assertEquals("2 sa", InboxFormat.timeLabel(now - 120 * minute, now))
        assertEquals("3 g", InboxFormat.timeLabel(now - 72 * 60 * minute, now))
        assertEquals("Claude, studio-mac \u00b7 1 dakikadır bekliyor", edit.detailStatusLine("studio-mac", now))
        assertEquals("Buradan cevaplamak için 0:47 kaldı", gate(expiresAtMs = now + 47_000L).answerWindowLabel(now))

        val late = asking(gate(expiresAtMs = now - 1))
        assertEquals(
            "Zamanında cevaplanmadı. Claude hâlâ studio-mac üzerindeki terminalde cevap bekliyor.",
            late.answerState(allOn, "studio-mac", now)?.sentence,
        )
        assertEquals(
            "Zamanında cevaplanmadı. Claude hâlâ bilgisayarındaki terminalde cevap bekliyor.",
            late.answerState(allOn, "Herdall Host", now)?.sentence,
        )
        assertEquals(
            "Bu cihazdan cevaplama kapalı. studio-mac üzerindeki Herdall'dan açabilirsin.",
            asking(gate()).answerState(allOff, "studio-mac", now)?.sentence,
        )
        assertEquals(
            "Cursor studio-mac üzerinde kendi penceresinde cevap bekliyor.",
            asking(null, AgentKind.GROK).copy(surface = AgentSurface.IDE).answerState(allOn, "studio-mac", now)?.sentence,
        )
        val answered = asking(null).copy(lastGateFallback = GateFallbackInfo("g", "answered_on_host", now))
        assertEquals("studio-mac üzerinde cevaplandı.", answered.answerState(allOn, "studio-mac", now)?.sentence)
        assertEquals("Bilgisayarında cevaplandı.", answered.answerState(allOn, "This Mac", now)?.sentence)
        assertEquals("Terminalde cevaplandı.", answered.answerState(allOn, null, now)?.sentence)

        val limit = state(quotas = listOf(quota(AgentKind.CLAUDE, "5h" to 24, "7d" to 58))).limitSummaries(now).single()
        assertEquals("Claude %24 kaldı", limit.barLine)
        assertEquals(listOf("5 saatlik", "Haftalık"), limit.windows.map { it.title })
        assertEquals("Sonraki adım için not yaz", session("a", SessionStatus.RUNNING, AgentKind.CODEX).messageBox(allOn, null, now).placeholder)
        fun reply(route: String, caps: HostCapabilities, host: String?) =
            session("a", SessionStatus.IDLE).copy(replyRoute = route).messageBox(caps, host, now).reason
        assertEquals(
            "Açık oturumlara yanıt bu telefon için kapalı. studio-mac üzerindeki Herdall'dan açabilirsin.",
            reply("open", allOff, "studio-mac"),
        )
        assertEquals(
            "Claude hâlâ açık. Bu özellik studio-mac üzerinde açılınca Herdall yanıtını oraya gönderebilir.",
            reply("setup", allOff, "studio-mac"),
        )
        assertEquals("Bu oturum henüz mesaj almıyor. Penceresinden yanıtla ya da oturumu bir kez yeniden aç.", reply("setup", allOn, null))
        assertEquals("Claude durduruldu. Devam etmek için penceresine yaz.", reply("stopped", allOn, null))
        assertEquals("Claude hâlâ açık. Penceresinden yanıtla.", reply("terminal", allOn, null))
        val steps = listOf(RunNode("1", "x", "done"), RunNode("2", "y", "active"))
        assertEquals("Adım 2/2", session("a", SessionStatus.RUNNING).copy(planSteps = steps).stepText)
        assertEquals(
            "login.ts düzenleniyor",
            session("a", SessionStatus.RUNNING).copy(digest = SessionDigest(ActivityPhase.EDITING, "Editing login.ts")).inboxLine,
        )
    }

    @Test
    fun unknownWireValuesDecodeIntoAUsableRow() {
        val json = Json { ignoreUnknownKeys = true; isLenient = true; coerceInputValues = true }
        val session = json.decodeFromString<SessionSnapshot>(
            """
            {"session_key":"x","agent":"claude","surface":"hologram","project_name":"api","status":"waiting_input",
             "waiting":{"reason":"telepathy","since_ms":${now - minute},"gate":{"gate_id":"g","payload_digest":"d",
             "kind":"hologram","tool_name":"Bash","command_preview":"ls","remote_allowed":true,
             "expires_at_ms":${now + minute}}},
             "last_gate_fallback":{"gate_id":"g0","reason":"moon_phase","at_ms":$now},
             "approval_posture":{"posture":"future","label":"x"}}
            """.trimIndent(),
        )
        assertEquals("Wants to run ls", session.inboxLine)
        assertEquals(AnswerCapability.ANSWER_HERE, session.answerState(allOn, null, now)?.capability)
        assertEquals(InboxSection.NEEDS_YOU, session.inboxSection(emptyMap()))

        fun route(value: String) = json.decodeFromString<SessionSnapshot>(
            """{"session_key":"x","agent":"claude","project_name":"api","status":"idle"$value}""",
        ).replyRoute
        assertNull(route(""))
        assertEquals("teleport", route(""","reply_route":"teleport""""))
    }

    @Test
    fun demoTellsTheWholeStory() {
        val mission = DemoMissionData.buildInitialMissionState(now)
        assertEquals("studio-mac", mission.host.name)
        val groups = mission.inboxSections(emptyMap(), now)
        assertEquals(
            listOf(
                "Needs you: Rate-limit the login route | Wants to edit src/routes/login.ts | api-gateway \u00b7 Claude | 6m",
                "Needs you: Export reports as CSV | Which date format should the export use? | billing-web \u00b7 Claude | 4m",
                "Needs you: Shrink the landing page images | Wants to run npm run build | landing-page \u00b7 Antigravity | 1m",
                "Failed: Fix the import job | Hit its usage limit | importer \u00b7 OpenCode | 9m",
                "Done: Rewrite the install guide | Finished in 18 min | docs \u00b7 Gemini | 12m",
                "Working: Move sync to a queue | Running the integration tests | mobile-core \u00b7 Codex | 22m",
                "Working: Nightly evals | 3 subagents running | evals \u00b7 Claude | 41m",
            ),
            groups.flatMap { g -> g.rows.map { "${g.title}: ${it.title} | ${it.line} | ${it.place} | ${it.timeLabel}" } },
        )
        assertEquals(3, mission.needsYouCount)
        assertEquals(listOf("Claude 24% left", "Codex 82% left"), mission.limitSummaries(now).map { it.barLine })
        fun answer(key: String) = mission.sessions[key]!!.answerState(allOn, mission.host.name, now)?.capability
        assertEquals(AnswerCapability.ANSWER_HERE, answer(DemoMissionData.LOGIN_KEY))
        assertEquals(AnswerCapability.ANSWER_HERE, answer(DemoMissionData.EXPORT_KEY))
        assertEquals(AnswerCapability.ONLY_IN_AGENT, answer(DemoMissionData.LANDING_KEY))
        assertTrue(mission.sessions[DemoMissionData.LOGIN_KEY]!!.waiting!!.gate!!.isExtendable)
    }
}
