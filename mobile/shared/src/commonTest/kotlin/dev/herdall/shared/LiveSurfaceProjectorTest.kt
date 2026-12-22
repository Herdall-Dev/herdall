package dev.herdall.shared

import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.i18n.HerdallLocale
import dev.herdall.shared.i18n.HerdallLocalization
import dev.herdall.shared.model.ActivityPhase
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.AttentionItem
import dev.herdall.shared.model.HostInfo
import dev.herdall.shared.model.LiveSurfacePhase
import dev.herdall.shared.model.LiveSurfaceProjector
import dev.herdall.shared.model.MissionSummary
import dev.herdall.shared.model.RunKind
import dev.herdall.shared.model.RunMetadata
import dev.herdall.shared.model.RunNode
import dev.herdall.shared.model.SessionDigest
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.parseSessionDeepLink
import dev.herdall.shared.model.parseSessionDeepLinkKey
import dev.herdall.shared.model.percentEncodeQueryValue
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class LiveSurfaceProjectorTest {
    @BeforeTest
    fun pinEnglishLocale() {
        HerdallLocalization.setLocaleOverride(HerdallLocale.EN)
    }

    @AfterTest
    fun resetLocale() {
        HerdallLocalization.setLocaleOverride(null)
    }

    private fun makeSession(
        key: String,
        status: SessionStatus,
        agent: AgentKind = AgentKind.CLAUDE,
        project: String = "herdall",
        pinned: Boolean = false,
        muted: Boolean = false,
        phase: ActivityPhase = ActivityPhase.BUILDING_TESTING,
        run: RunMetadata? = null,
        startedAtMs: Long = 1_700_000_000_000L,
        filesTouched: List<String> = emptyList(),
    ): SessionSnapshot = SessionSnapshot(
        sessionKey = key,
        agent = agent,
        projectName = project,
        status = status,
        pinned = pinned,
        muted = muted,
        startedAtMs = startedAtMs,
        lastEventAtMs = startedAtMs + 5_000L,
        filesTouched = filesTouched,
        digest = SessionDigest(phase = phase, headline = "Working on $project"),
        run = run,
    )

    @Test
    fun prioritizesUnmutedWaitingOverErrorPinnedCustomAndRegularRunning() {
        val regular = makeSession("claude:regular", SessionStatus.RUNNING, project = "regular")
        val customRun = makeSession(
            "custom:loop",
            SessionStatus.RUNNING,
            agent = AgentKind.CUSTOM,
            project = "eval",
            run = RunMetadata(kind = RunKind.LOOP, title = "Eval Loop", iterationCurrent = 14, iterationTotal = 20),
        )
        val pinned = makeSession("antigravity:pinned", SessionStatus.RUNNING, agent = AgentKind.ANTIGRAVITY, project = "pinned", pinned = true)
        val err = makeSession("claude:err", SessionStatus.ERROR, project = "broken")
        val waiting = makeSession("claude:wait", SessionStatus.WAITING_INPUT, project = "approval")

        val all = MissionControlUiState(
            host = HostInfo(name = "MacBook"),
            summary = MissionSummary(running = 3, waiting = 1, error = 1, total = 5),
            attention = listOf(
                AttentionItem(
                    sessionKey = waiting.sessionKey,
                    agent = "claude",
                    projectName = "approval",
                    status = SessionStatus.WAITING_INPUT,
                    headline = "Approve command",
                    detail = "Run cargo test",
                )
            ),
            sessions = listOf(regular, customRun, pinned, err, waiting).associateBy { it.sessionKey },
            order = listOf(regular.sessionKey, customRun.sessionKey, pinned.sessionKey, err.sessionKey, waiting.sessionKey),
            isInitialLoaded = true,
        )

        val snap1 = all.projectLiveSurface("Alexs-MacBook-Pro")
        assertNotNull(snap1)
        assertEquals(waiting.sessionKey, snap1.sessionKey)
        assertEquals(LiveSurfacePhase.WAITING, snap1.phase)
        assertEquals("Run cargo test", snap1.detail)
        assertEquals("ERR", snap1.compactChipText) // errors > 0 takes top urgency on chip

        // Without waiting & error -> pinned running wins over custom & regular
        val noAlerts = all.copy(
            summary = MissionSummary(running = 3, waiting = 0, error = 0, total = 3),
            attention = emptyList(),
            sessions = listOf(regular, customRun, pinned).associateBy { it.sessionKey },
            order = listOf(regular.sessionKey, customRun.sessionKey, pinned.sessionKey),
        )
        val snap2 = noAlerts.projectLiveSurface("Alexs-MacBook-Pro")
        assertNotNull(snap2)
        assertEquals(pinned.sessionKey, snap2.sessionKey)
        assertEquals("3 LIVE", snap2.compactChipText)

        // Without pinned -> custom run wins over regular running
        val customVsRegular = all.copy(
            summary = MissionSummary(running = 2, waiting = 0, error = 0, total = 2),
            attention = emptyList(),
            sessions = listOf(regular, customRun).associateBy { it.sessionKey },
            order = listOf(regular.sessionKey, customRun.sessionKey),
        )
        val snap3 = customVsRegular.projectLiveSurface("Alexs-MacBook-Pro")
        assertNotNull(snap3)
        assertEquals(customRun.sessionKey, snap3.sessionKey)
        assertEquals("14/20", snap3.compactChipText)
        assertEquals("14 / 20", snap3.heroMetric)
        assertTrue(snap3.compactChipText.length <= 7)
    }

    @Test
    fun compactChipTextAlwaysFitsWithinSevenChars() {
        val cases = listOf(
            makeSession(
                "c:1",
                SessionStatus.RUNNING,
                run = RunMetadata(iterationCurrent = 14, iterationTotal = 20),
            ) to Triple(1, 0, 0),
            makeSession(
                "c:2",
                SessionStatus.RUNNING,
                run = RunMetadata(progressPct = 72),
            ) to Triple(1, 0, 0),
            makeSession("c:3", SessionStatus.WAITING_INPUT) to Triple(0, 2, 0),
            makeSession("c:4", SessionStatus.ERROR) to Triple(0, 0, 3),
            makeSession("c:5", SessionStatus.RUNNING, phase = ActivityPhase.BUILDING_TESTING) to Triple(1, 0, 0),
        )

        val expected = listOf("14/20", "72%", "WAIT 2", "ERR 3", "BUILD")
        cases.forEachIndexed { idx, (session, counts) ->
            val state = MissionControlUiState(
                summary = MissionSummary(running = counts.first, waiting = counts.second, error = counts.third, total = 1),
                sessions = mapOf(session.sessionKey to session),
                order = listOf(session.sessionKey),
            )
            val snap = state.projectLiveSurface("Mac")
            assertNotNull(snap)
            assertEquals(expected[idx], snap.compactChipText)
            assertTrue(snap.compactChipText.length <= 7)
        }
    }

    @Test
    fun mapsCustomGraphNodesAndStandardIdeStagesToSteps() {
        val graphRun = makeSession(
            key = "custom:graph-1",
            status = SessionStatus.RUNNING,
            agent = AgentKind.CUSTOM,
            run = RunMetadata(
                kind = RunKind.GRAPH,
                title = "PR Reviewer",
                harness = "LangGraph",
                nodes = listOf(
                    RunNode("n1", "Fetch", "done"),
                    RunNode("n2", "Analyze", "done"),
                    RunNode("n3", "Patch", "active"),
                    RunNode("n4", "Verify", "pending"),
                ),
            ),
        )
        val graphState = MissionControlUiState(
            summary = MissionSummary(running = 1, total = 1),
            sessions = mapOf(graphRun.sessionKey to graphRun),
            order = listOf(graphRun.sessionKey),
        )
        val graphSnap = graphState.projectLiveSurface("Mac")
        assertNotNull(graphSnap)
        assertEquals(4, graphSnap.steps.size)
        assertEquals(listOf("done", "done", "active", "pending"), graphSnap.steps.map { it.state })
        assertEquals("LangGraph", graphSnap.harnessName)
        assertNotNull(graphSnap.progressFraction)
        assertTrue(graphSnap.progressFraction!! > 0.5f)

        val ideSession = makeSession(
            key = "ag:1",
            status = SessionStatus.RUNNING,
            agent = AgentKind.ANTIGRAVITY,
            phase = ActivityPhase.EDITING,
        )
        val ideState = MissionControlUiState(
            summary = MissionSummary(running = 1, total = 1),
            sessions = mapOf(ideSession.sessionKey to ideSession),
            order = listOf(ideSession.sessionKey),
        )
        val ideSnap = ideState.projectLiveSurface("Mac")
        assertNotNull(ideSnap)
        assertEquals(listOf("Read", "Edit", "Build", "Done"), ideSnap.steps.map { it.label })
        assertEquals(listOf("done", "active", "pending", "pending"), ideSnap.steps.map { it.state })
    }

    @Test
    fun emitsCompletedSnapshotOnlyWhenLastActiveSessionFinished() {
        val finished = makeSession(
            key = "custom:nightly",
            status = SessionStatus.ENDED,
            agent = AgentKind.CUSTOM,
            run = RunMetadata(title = "Nightly Loop", iterationCurrent = 20, iterationTotal = 20),
            filesTouched = listOf("a.kt", "b.kt"),
        )
        val quietState = MissionControlUiState(
            summary = MissionSummary(running = 0, waiting = 0, error = 0, total = 1),
            sessions = mapOf(finished.sessionKey to finished),
            order = listOf(finished.sessionKey),
        )

        assertNull(quietState.projectLiveSurface("Mac", lastActiveSessionKey = null))

        val doneSnap = quietState.projectLiveSurface("Mac", lastActiveSessionKey = finished.sessionKey)
        assertNotNull(doneSnap)
        assertEquals(LiveSurfacePhase.COMPLETED, doneSnap.phase)
        assertEquals("DONE", doneSnap.compactChipText)
        assertEquals(1.0f, doneSnap.progressFraction)
        assertTrue(doneSnap.steps.all { it.state == "done" })
    }

    @Test
    fun percentEncodeAndParseSessionDeepLinkRoundTrips() {
        val key = "antigravity:dfba8962-1234/sub agent"
        val encoded = percentEncodeQueryValue(key)
        assertTrue(!encoded.contains(':'))
        assertTrue(!encoded.contains(' '))
        assertTrue(!encoded.contains('/'))

        val uri = LiveSurfaceProjector.sessionDeepLinkUri(key)
        assertEquals("herdall://session?key=$encoded", uri)
        assertEquals(key, parseSessionDeepLinkKey(uri))
        assertNull(parseSessionDeepLink(uri)?.hostId)

        val scopedUri = LiveSurfaceProjector.sessionDeepLinkUri(key, roomId = "room_vps_42")
        assertEquals("herdall://session?key=$encoded&rid=room_vps_42", scopedUri)
        val parsedTarget = parseSessionDeepLink(scopedUri)
        assertNotNull(parsedTarget)
        assertEquals(key, parsedTarget.sessionKey)
        assertEquals("room_vps_42", parsedTarget.hostId)

        assertNull(parseSessionDeepLinkKey("herdall://pair?token=abc"))
        assertNull(parseSessionDeepLinkKey("herdall://session?key="))
    }

    @Test
    fun instrumentTelemetryProvidesThreeFactsStagesAndTrail() {
        val loop = makeSession(
            key = "custom:nightly",
            status = SessionStatus.RUNNING,
            agent = AgentKind.CUSTOM,
            project = "nightly",
            run = RunMetadata(
                kind = RunKind.LOOP,
                title = "Nightly Eval",
                harness = "Eval Harness",
                iterationCurrent = 14,
                iterationTotal = 20,
                pulse = "Scoring batch 14",
                metrics = linkedMapOf("Eval" to "91.4%", "Cost" to "$1.42", "Errors" to "0"),
            ),
        )
        assertEquals("14/20", loop.instrumentCompactStat)
        assertEquals(3, loop.instrumentFacts.size)
        assertEquals(listOf("Eval", "Cost", "Errors"), loop.instrumentFacts.map { it.label })
        assertEquals(listOf("91.4%", "$1.42", "0"), loop.instrumentFacts.map { it.value })
        assertEquals(listOf("done", "active", "pending", "pending"), loop.instrumentStages.map { it.state })
        assertEquals("PULSE", loop.instrumentTrail.first().tag)
        assertEquals("Scoring batch 14", loop.instrumentTrail.first().title)

        val waitingIde = SessionSnapshot(
            sessionKey = "claude:main",
            agent = AgentKind.CLAUDE,
            projectName = "herdall",
            gitBranch = "main",
            status = SessionStatus.WAITING_INPUT,
            filesTouched = listOf("src/apns.rs", "mobile/iosApp/Theme.swift"),
            lastToolSummary = "cargo test",
            digest = SessionDigest(
                phase = ActivityPhase.WAITING_APPROVAL,
                headline = "Approve shell command",
                goal = "Ship Instrument redesign",
            ),
        )
        assertEquals("WAIT", waitingIde.instrumentCompactStat)
        assertEquals(3, waitingIde.instrumentFacts.size)
        assertEquals("Files", waitingIde.instrumentFacts[0].label)
        assertEquals("2 edited", waitingIde.instrumentFacts[0].value)
        // Short branch "main" is already shown in Hero subtitle, so Grid does not duplicate Branch
        assertTrue(waitingIde.instrumentFacts.none { it.label == "Branch" })
        assertEquals("Harness", waitingIde.instrumentFacts[1].label)
        assertEquals("Claude", waitingIde.instrumentFacts[1].value)
        assertTrue(waitingIde.instrumentTrail.first().isAlert)
        assertEquals("WAIT", waitingIde.instrumentTrail.first().tag)
    }

    @Test
    fun projectsPlanStepsChecklistParityWithApns() {
        val checklistSteps = listOf(
            RunNode("s1", "Audit schema", "done"),
            RunNode("s2", "Wire Rust engine", "done"),
            RunNode("s3", "Build iOS steps block", "active"),
            RunNode("s4", "Build Android steps block", "pending"),
            RunNode("s5", "Verify widget parity", "pending"),
            RunNode("s6", "Run tests", "pending"),
            RunNode("s7", "Run lint", "pending"),
            RunNode("s8", "Publish", "pending"),
        )
        val singleChecklist = makeSession(
            key = "ag:checklist",
            status = SessionStatus.RUNNING,
            agent = AgentKind.ANTIGRAVITY,
            project = "herdall",
            phase = ActivityPhase.EDITING,
        ).copy(planSteps = checklistSteps)

        val singleState = MissionControlUiState(
            summary = MissionSummary(running = 1, total = 1),
            sessions = mapOf(singleChecklist.sessionKey to singleChecklist),
            order = listOf(singleChecklist.sessionKey),
        )
        val snap = singleState.projectLiveSurface("Mac")
        assertNotNull(snap)
        assertEquals("2/8", snap.heroMetric)
        assertEquals("2/8", snap.compactChipText)
        assertEquals("Build iOS steps block", snap.detail)
        assertTrue(snap.steps.isEmpty(), "Checklist Live Surface uses determinate progress bar, not 4 stage segments")
        assertNotNull(snap.progressFraction)
        assertEquals(0.3125f, snap.progressFraction!!, 0.0001f)
        assertTrue(snap.isDeterminate)

        // Multi-running without pinned -> chip falls back to "2 LIVE", heroMetric & detail still checklist
        val otherRunning = makeSession("claude:other", SessionStatus.RUNNING, project = "other")
        val multiUnpinned = MissionControlUiState(
            summary = MissionSummary(running = 2, total = 2),
            sessions = mapOf(singleChecklist.sessionKey to singleChecklist, otherRunning.sessionKey to otherRunning),
            order = listOf(singleChecklist.sessionKey, otherRunning.sessionKey),
        )
        val multiUnpinnedSnap = multiUnpinned.projectLiveSurface("Mac")
        assertNotNull(multiUnpinnedSnap)
        assertEquals("2 LIVE", multiUnpinnedSnap.compactChipText)
        assertEquals("2/8", multiUnpinnedSnap.heroMetric)
        assertEquals("Build iOS steps block", multiUnpinnedSnap.detail)
        assertTrue(multiUnpinnedSnap.steps.isEmpty())

        // Multi-running WITH pinned -> chip stays "2/8"
        val pinnedChecklist = singleChecklist.copy(pinned = true)
        val multiPinned = MissionControlUiState(
            summary = MissionSummary(running = 2, total = 2),
            sessions = mapOf(otherRunning.sessionKey to otherRunning, pinnedChecklist.sessionKey to pinnedChecklist),
            order = listOf(otherRunning.sessionKey, pinnedChecklist.sessionKey),
        )
        val multiPinnedSnap = multiPinned.projectLiveSurface("Mac")
        assertNotNull(multiPinnedSnap)
        assertEquals("2/8", multiPinnedSnap.compactChipText)
        assertEquals("2/8", multiPinnedSnap.heroMetric)

        // When no active step exists, detail falls back to stageCaptionLine
        val noActiveSteps = singleChecklist.copy(
            planSteps = listOf(
                RunNode("s1", "Audit schema", "done"),
                RunNode("s2", "Run tests", "pending"),
            ),
        )
        val noActiveSnap = MissionControlUiState(
            summary = MissionSummary(running = 1, total = 1),
            sessions = mapOf(noActiveSteps.sessionKey to noActiveSteps),
            order = listOf(noActiveSteps.sessionKey),
        ).projectLiveSurface("Mac")
        assertNotNull(noActiveSnap)
        assertEquals("1/2", noActiveSnap.compactChipText)
        assertEquals("Working on herdall", noActiveSnap.detail)
        assertEquals(0.5f, noActiveSnap.progressFraction!!, 0.0001f)

        // Waiting / Error precedence overrides checklist chip
        val waitOther = makeSession("claude:wait", SessionStatus.WAITING_INPUT, project = "gate")
        val waitState = MissionControlUiState(
            summary = MissionSummary(running = 1, waiting = 1, total = 2),
            sessions = mapOf(singleChecklist.sessionKey to singleChecklist, waitOther.sessionKey to waitOther),
            order = listOf(singleChecklist.sessionKey, waitOther.sessionKey),
        )
        val waitSnap = waitState.projectLiveSurface("Mac")
        assertNotNull(waitSnap)
        assertEquals("WAIT", waitSnap.compactChipText)

        // Custom run metadata takes precedence over planSteps
        val runWithSteps = singleChecklist.copy(
            run = RunMetadata(
                kind = RunKind.LOOP,
                title = "Nightly Loop",
                iterationCurrent = 3,
                iterationTotal = 10,
                pulse = "Loop pulse",
            ),
        )
        val runSnap = MissionControlUiState(
            summary = MissionSummary(running = 1, total = 1),
            sessions = mapOf(runWithSteps.sessionKey to runWithSteps),
            order = listOf(runWithSteps.sessionKey),
        ).projectLiveSurface("Mac")
        assertNotNull(runSnap)
        assertEquals("3 / 10", runSnap.heroMetric)
        assertEquals("3/10", runSnap.compactChipText)
        assertEquals("Loop pulse", runSnap.detail)
        assertEquals(0.3f, runSnap.progressFraction!!, 0.0001f)

        // COMPLETED phase on a checklist session emits DONE, null heroMetric, 1.0f progress, and 4 done stages (apns.rs parity)
        val completedChecklist = singleChecklist.copy(
            status = SessionStatus.ENDED,
            filesTouched = listOf("src/apns.rs"),
        )
        val completedSnap = MissionControlUiState(
            summary = MissionSummary(running = 0, ended = 1, total = 1),
            sessions = mapOf(completedChecklist.sessionKey to completedChecklist),
            order = listOf(completedChecklist.sessionKey),
        ).projectLiveSurface("Mac", lastActiveSessionKey = completedChecklist.sessionKey)
        assertNotNull(completedSnap)
        assertEquals(LiveSurfacePhase.COMPLETED, completedSnap.phase)
        assertEquals("DONE", completedSnap.compactChipText)
        assertNull(completedSnap.heroMetric)
        assertEquals(1.0f, completedSnap.progressFraction)
        assertEquals(listOf("Read", "Edit", "Build", "Done"), completedSnap.steps.map { it.label })
        assertTrue(completedSnap.steps.all { it.state == "done" })
    }

    @Test
    fun phase4MultiSessionQueueItemsAndGateDeepLinkRoundTrip() {
        dev.herdall.shared.i18n.HerdallLocalization.setLocaleOverride(dev.herdall.shared.i18n.HerdallLocale.EN)
        try {
            val uri = LiveSurfaceProjector.sessionDeepLinkUri("claude:s1", "room-42", "gate-99")
            assertEquals("herdall://session?key=claude%3As1&rid=room-42&gate=gate-99", uri)
            val parsed = LiveSurfaceProjector.parseSessionDeepLink(uri)
            assertNotNull(parsed)
            assertEquals("claude:s1", parsed.sessionKey)
            assertEquals("room-42", parsed.hostId)
            assertEquals("gate-99", parsed.gateId)

            val highWait = SessionSnapshot(
                sessionKey = "gemini:high",
                agent = AgentKind.GEMINI,
                projectName = "web",
                status = SessionStatus.WAITING_INPUT,
                waiting = dev.herdall.shared.model.WaitingState(
                    reason = dev.herdall.shared.model.WaitReason.PERMISSION,
                    sinceMs = 2000L,
                    gate = dev.herdall.shared.model.PendingGateInfo(
                        gateId = "g-high",
                        toolName = "Bash",
                        commandPreview = "rm -rf build",
                        riskLevel = dev.herdall.shared.model.GateRiskLevel.HIGH,
                        expiresAtMs = 62_000L,
                        payloadDigest = "dig1",
                    ),
                ),
            )
            val lowWait = SessionSnapshot(
                sessionKey = "claude:low",
                agent = AgentKind.CLAUDE,
                projectName = "herdall",
                status = SessionStatus.WAITING_INPUT,
                waiting = dev.herdall.shared.model.WaitingState(
                    reason = dev.herdall.shared.model.WaitReason.PERMISSION,
                    sinceMs = 1000L,
                    gate = dev.herdall.shared.model.PendingGateInfo(
                        gateId = "g-low",
                        toolName = "Bash",
                        commandPreview = "cargo test",
                        riskLevel = dev.herdall.shared.model.GateRiskLevel.LOW,
                        expiresAtMs = 42_000L,
                        payloadDigest = "dig2",
                    ),
                ),
            )
            val errSess = makeSession("codex:err", SessionStatus.ERROR, project = "docs")
            val runSess = makeSession("claude:run", SessionStatus.RUNNING, project = "api")

            val snap = MissionControlUiState(
                summary = MissionSummary(running = 1, waiting = 2, error = 1, total = 4),
                sessions = listOf(highWait, lowWait, errSess, runSess).associateBy { it.sessionKey },
                order = listOf(runSess.sessionKey, errSess.sessionKey, lowWait.sessionKey, highWait.sessionKey),
            ).projectLiveSurface("Mac", hostId = "room-42")
            assertNotNull(snap)
            assertEquals(3, snap.queueItems.size)
            assertEquals("high", snap.queueItems[0].badgeKind)
            assertEquals("High", snap.queueItems[0].badgeLabel)
            assertTrue(snap.queueItems[0].deepLinkUri.contains("gate=g-high"))
            assertEquals("low", snap.queueItems[1].badgeKind)
            assertEquals("Low", snap.queueItems[1].badgeLabel)
            assertEquals("error", snap.queueItems[2].badgeKind)
            assertEquals("Error", snap.queueItems[2].badgeLabel)
        } finally {
            dev.herdall.shared.i18n.HerdallLocalization.setLocaleOverride(null)
        }
    }
}
