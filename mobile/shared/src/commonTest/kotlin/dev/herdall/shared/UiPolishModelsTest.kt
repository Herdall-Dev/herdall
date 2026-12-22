package dev.herdall.shared

import dev.herdall.shared.a2ui.A2uiStore
import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.demo.DemoMissionData
import dev.herdall.shared.i18n.HerdallLocale
import dev.herdall.shared.i18n.HerdallLocalization
import dev.herdall.shared.model.ActiveSubagent
import dev.herdall.shared.model.ActivityPhase
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.AgentSurface
import dev.herdall.shared.model.HostInfo
import dev.herdall.shared.model.MissionSummary
import dev.herdall.shared.model.RunMetadata
import dev.herdall.shared.model.RunNode
import dev.herdall.shared.model.SessionDigest
import dev.herdall.shared.model.SessionDigestStats
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.SessionUsage
import dev.herdall.shared.model.SubagentStatus
import dev.herdall.shared.model.TouchedFileClass
import dev.herdall.shared.model.classifyTouchedPath
import dev.herdall.shared.model.formatAgentDisplayName
import dev.herdall.shared.model.formatShortModelName
import dev.herdall.shared.model.isScratchArtifactPath
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class UiPolishModelsTest {
    @BeforeTest
    fun pinEnglishLocale() {
        HerdallLocalization.setLocaleOverride(HerdallLocale.EN)
    }

    @AfterTest
    fun resetLocale() {
        HerdallLocalization.setLocaleOverride(null)
    }

    @Test
    fun formatsShortModelNamesMechanically() {
        assertNull(formatShortModelName(null))
        assertNull(formatShortModelName("   "))
        assertEquals("Opus 4.6", formatShortModelName("anthropic/claude-opus-4-6-20250514"))
        assertEquals("Opus 4", formatShortModelName("claude-opus-4-20250514-v1:0"))
        assertEquals("Sonnet 4.5", formatShortModelName("claude-sonnet-4-5-20250929"))
        assertEquals("Haiku 4.5", formatShortModelName("claude-haiku-4-5-20251001"))
        assertEquals("Sonnet 3.5", formatShortModelName("claude-3-5-sonnet-20241022"))
        assertEquals("Gemini 4", formatShortModelName("google/gemini-4-pro-preview"))
        assertEquals("Gemini 4", formatShortModelName("gemini-4"))
        assertEquals("Gemini 2.5 Pro", formatShortModelName("google/gemini-2.5-pro-exp-03-25"))
        assertEquals("Gemini 2.5 Flash", formatShortModelName("gemini-2.5-flash-lite"))
        assertEquals("GPT-4o", formatShortModelName("openai/gpt-4o-2024-11-20"))
        assertEquals("GPT-5.3-codex", formatShortModelName("openai/gpt-5.3-codex"))
        assertEquals("o3-mini", formatShortModelName("openai/o3-mini-20250131"))
        assertEquals("o4-mini", formatShortModelName("o4-mini"))
        assertEquals("Deepseek R1", formatShortModelName("deepseek-r1"))

        val fallback = formatShortModelName("some-super-extraordinarily-long-custom-model-name")
        assertNotNull(fallback)
        assertTrue(fallback.length <= 18, "Fallback model name must be <= 18 chars, got: $fallback")
    }

    @Test
    fun classifiesTouchedPathsAndStripsUuidsAndHomePrefix() {
        val ag1 = classifyTouchedPath("/Users/alice/.gemini/antigravity/brain/b6938da0-74e1-49a1-8c9d-1234567890ab/spec.md")
        assertEquals(TouchedFileClass.ARTIFACT, ag1.fileClass)
        assertEquals("ARTIFACT", ag1.badgeLabel)
        assertEquals("spec.md", ag1.fileName)
        assertNull(ag1.directory)

        val ag2 = classifyTouchedPath("/Users/alice/.gemini/antigravity-cli/brain/550e8400-e29b/research.md")
        assertEquals(TouchedFileClass.ARTIFACT, ag2.fileClass)
        assertEquals("ARTIFACT", ag2.badgeLabel)
        assertEquals("research.md", ag2.fileName)
        assertNull(ag2.directory)

        val ag3 = classifyTouchedPath("~/.gemini/antigravity-ide/brain/abc-123/walkthrough.md")
        assertEquals(TouchedFileClass.ARTIFACT, ag3.fileClass)
        assertEquals("ARTIFACT", ag3.badgeLabel)
        assertNull(ag3.directory)

        val plan = classifyTouchedPath("/Users/alice/.claude/plans/ux-polish.md")
        assertEquals(TouchedFileClass.PLAN, plan.fileClass)
        assertEquals("PLAN", plan.badgeLabel)
        assertEquals("ux-polish.md", plan.fileName)
        assertNull(plan.directory)

        val mem = classifyTouchedPath("/Users/alice/.claude/projects/herdall/memory/MEMORY.md")
        assertEquals(TouchedFileClass.MEMORY, mem.fileClass)
        assertEquals("MEMORY", mem.badgeLabel)
        assertEquals("MEMORY.md", mem.fileName)
        assertNull(mem.directory)

        // `/memory/` before `/.claude/projects/` must stay REPO
        val notMem = classifyTouchedPath("/tmp/memory/repo/.claude/projects/x/settings.json")
        assertEquals(TouchedFileClass.REPO, notMem.fileClass)
        assertNull(notMem.badgeLabel)

        val relRepo = classifyTouchedPath("mobile/iosApp/Herdall/Views/MissionComponents.swift")
        assertEquals(TouchedFileClass.REPO, relRepo.fileClass)
        assertEquals("MissionComponents.swift", relRepo.fileName)
        assertEquals("mobile/iosApp/Herdall/Views", relRepo.directory)
        assertNull(relRepo.badgeLabel)

        val absRepo = classifyTouchedPath("/Users/alice/Desktop/Projects/herdall/src/engine.rs")
        assertEquals(TouchedFileClass.REPO, absRepo.fileClass)
        assertEquals("engine.rs", absRepo.fileName)
        assertEquals("herdall/src", absRepo.directory)
        assertFalse(absRepo.directory?.contains("alice") == true)

        val homeDirect = classifyTouchedPath("/Users/alice/notes.md")
        assertEquals(TouchedFileClass.REPO, homeDirect.fileClass)
        assertEquals("notes.md", homeDirect.fileName)
        assertNull(homeDirect.directory)

        // Non-brain UUID directory segments must never render verbatim
        val nonBrainUuidAbs = classifyTouchedPath(
            "/Users/alice/.gemini/antigravity/conversations/b6938da0-74e1-49a1-8c9d-1234567890ab/notes.md",
        )
        assertEquals(TouchedFileClass.REPO, nonBrainUuidAbs.fileClass)
        assertEquals("notes.md", nonBrainUuidAbs.fileName)
        assertEquals("antigravity/conversations", nonBrainUuidAbs.directory)
        assertFalse(nonBrainUuidAbs.directory?.contains("b6938da0") == true)

        val nonBrainUuidRel = classifyTouchedPath("b6938da0-74e1-49a1-8c9d-1234567890ab/research.md")
        assertEquals(TouchedFileClass.REPO, nonBrainUuidRel.fileClass)
        assertEquals("research.md", nonBrainUuidRel.fileName)
        assertNull(nonBrainUuidRel.directory)
    }

    @Test
    fun structuredSubtitleHandlesCursorVsGrokAndModel() {
        val cursorIde = SessionSnapshot(
            sessionKey = "grok:1",
            agent = AgentKind.GROK,
            surface = AgentSurface.IDE,
            projectName = "herdall",
            gitBranch = "main",
            model = "anthropic/claude-opus-4-6-20250514",
            status = SessionStatus.RUNNING,
        )
        assertEquals("Cursor", cursorIde.harnessDisplayName)
        assertEquals("Cursor", cursorIde.stageSubtitleAgent)
        assertEquals("main", cursorIde.stageSubtitleBranch)
        assertEquals("Opus 4.6", cursorIde.stageSubtitleModel)
        assertEquals("Cursor · main · Opus 4.6", cursorIde.stageSubtitle)

        val grokCli = cursorIde.copy(surface = AgentSurface.CLI, model = "grok-4")
        assertEquals("Grok Build", grokCli.harnessDisplayName)
        assertEquals("Grok Build", grokCli.stageSubtitleAgent)
        assertEquals("Grok Build · main · Grok 4", grokCli.stageSubtitle)

        val customRun = cursorIde.copy(run = RunMetadata(harness = "Custom Loop"))
        assertEquals("Custom Loop", customRun.harnessDisplayName)
        assertEquals("Custom Loop", customRun.stageSubtitleAgent)

        assertEquals("OpenCode", formatAgentDisplayName("opencode"))
        assertEquals("Cursor", formatAgentDisplayName("grok", surface = AgentSurface.IDE))
        assertEquals("Grok Build", formatAgentDisplayName("grok", surface = AgentSurface.CLI))
        assertEquals("Gemini CLI", formatAgentDisplayName("gemini"))
    }

    @Test
    fun instrumentFactsDeduplicatesShortBranchAndPrioritizesTimeSubagentsTurn() {
        // Completed session with artifact-only file must NOT report "1 edited", and shows TIME + SUBAGENTS + TURN
        val completed = SessionSnapshot(
            sessionKey = "claude:done",
            agent = AgentKind.CLAUDE,
            surface = AgentSurface.CLI,
            projectName = "herdall",
            gitBranch = "main",
            status = SessionStatus.ENDED,
            turnSeq = 4,
            lastTurnDurationMs = 185_000L,
            filesTouched = listOf("/Users/dev/.gemini/antigravity/brain/550e8400/spec.md"),
            activeSubagents = listOf(
                ActiveSubagent(id = "1", label = "Audit", status = SubagentStatus.DONE),
                ActiveSubagent(id = "2", label = "Test", status = SubagentStatus.RUNNING),
            ),
        )
        assertEquals(0, completed.repoFilesTouchedCount)
        assertEquals(
            listOf("Time" to "3m 5s", "Subagents" to "1/2 done", "Turn" to "#4"),
            completed.instrumentFacts.map { it.label to it.value },
        )

        // Long branch (> 24 chars) is allowed in Grid even when shown in subtitle
        val longBranch = "feat/cross-agent-mobile-ux-polish-telemetry"
        val longBranchSess = SessionSnapshot(
            sessionKey = "ag:long",
            agent = AgentKind.ANTIGRAVITY,
            projectName = "herdall",
            gitBranch = longBranch,
            status = SessionStatus.RUNNING,
            filesTouched = listOf("src/main.rs"),
            digest = SessionDigest(
                phase = ActivityPhase.EDITING,
                headline = "Editing main.rs",
                stats = SessionDigestStats(reads = 3, edits = 2, commands = 0, filesEdited = 1),
            ),
        )
        assertEquals(
            listOf("Files" to "1 edited", "Tools" to "5 calls", "Branch" to longBranch),
            longBranchSess.instrumentFacts.map { it.label to it.value },
        )

        // When run.currentNode occupies subtitle, short gitBranch is allowed in Grid
        val nodeSess = SessionSnapshot(
            sessionKey = "custom:node",
            agent = AgentKind.CUSTOM,
            projectName = "herdall",
            gitBranch = "main",
            status = SessionStatus.RUNNING,
            run = RunMetadata(harness = "Eval", currentNode = "Verify"),
            filesTouched = listOf("src/a.rs"),
        )
        assertEquals("Verify", nodeSess.stageSubtitleBranch)
        assertTrue(nodeSess.instrumentFacts.any { it.label == "Branch" && it.value == "main" })
    }

    @Test
    fun doneTrailSuppressesOutWhenOutcomeCardPresentAndSkipsRawLast() {
        val withDetail = SessionSnapshot(
            sessionKey = "claude:done-detail",
            agent = AgentKind.CLAUDE,
            projectName = "herdall",
            status = SessionStatus.ENDED,
            lastToolSummary = "Bash → cargo test --all",
            lastOutcomePreview = "All tests passed cleanly",
            lastOutcomeDetail = "## Summary\nAll 42 tests passed cleanly across crates.",
            lastTurnDurationMs = 852_000L,
            filesTouched = listOf("/Users/dev/herdall/src/engine.rs", "/Users/dev/.gemini/antigravity/brain/uuid-123/spec.md"),
            usage = SessionUsage(costUsdMicros = 380_000L),
            digest = SessionDigest(
                phase = ActivityPhase.ENDED,
                headline = "Completed",
                goal = "Polish cross-agent telemetry",
                stats = SessionDigestStats(reads = 0, edits = 0, commands = 3, filesEdited = 1),
            ),
        )

        // missionReceiptLine omits redundant "1 file" because FILES is in Grid
        assertEquals("Finished in 14m · $0.38", withDetail.missionReceiptLine)

        val tags = withDetail.instrumentTrail.map { it.tag }
        assertFalse("OUT" in tags, "OUT must be suppressed when lastOutcomeDetail is present")
        assertFalse("LAST" in tags, "LAST must not lead on DONE")
        assertEquals(listOf("GOAL", "FILE"), tags)
        assertEquals("engine.rs, spec.md", withDetail.instrumentTrail[1].title)

        // Without lastOutcomeDetail, DONE leads with OUT then GOAL then FILE
        val withoutDetail = withDetail.copy(lastOutcomeDetail = null)
        assertEquals(listOf("OUT", "GOAL", "FILE"), withoutDetail.instrumentTrail.map { it.tag })

        // DONE with lastOutcomeDetail + empty goal/prompt/files + non-empty lastToolSummary must NEVER fall back to LAST
        val bareDone = SessionSnapshot(
            sessionKey = "claude:done-bare",
            agent = AgentKind.CLAUDE,
            projectName = "herdall",
            status = SessionStatus.ENDED,
            lastToolSummary = "Bash → grep -rn foo .",
            lastOutcomeDetail = "## Summary\nDone cleanly.",
            lastTurnDurationMs = 95_000L,
        )
        assertEquals(listOf("DONE"), bareDone.instrumentTrail.map { it.tag })
        assertEquals("Finished in 1m 35s", bareDone.instrumentTrail.first().title)

        val bareDoneNoDuration = bareDone.copy(lastTurnDurationMs = null)
        assertEquals(listOf("DONE"), bareDoneNoDuration.instrumentTrail.map { it.tag })
        assertEquals("Turn finished", bareDoneNoDuration.instrumentTrail.first().title)

        // Read-only IDLE (isCompletedState == false) with lastOutcomeDetail must suppress duplicate OUT
        val readOnlyIdle = SessionSnapshot(
            sessionKey = "claude:idle-ro",
            agent = AgentKind.CLAUDE,
            projectName = "herdall",
            status = SessionStatus.IDLE,
            lastOutcomePreview = "Found 3 callers of foo()",
            lastOutcomeDetail = "## Findings\nFound 3 callers of `foo()` across the workspace.",
            lastPromptPreview = "Where is foo called?",
        )
        assertFalse(readOnlyIdle.isCompletedState)
        val roTags = readOnlyIdle.instrumentTrail.map { it.tag }
        assertFalse("OUT" in roTags, "Read-only IDLE with lastOutcomeDetail must suppress duplicate OUT")
        assertTrue("TASK" in roTags)
    }

    @Test
    fun decodesEscalatedFromSubagentIdAndPopulatesLiveSurfaceAgentFields() {
        val store = A2uiStore()
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "mission_control",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "host": { "name": "Mac" },
                  "summary": { "running": 0, "waiting": 1, "error": 0, "idle": 0, "stale": 0, "ended": 0, "total": 1 },
                  "attention": [],
                  "sessions": {
                    "grok:ide": {
                      "session_key": "grok:ide",
                      "agent": "grok",
                      "surface": "ide",
                      "project_name": "herdall",
                      "status": "waiting_input",
                      "waiting": {
                        "reason": "permission",
                        "tool_name": "Bash",
                        "escalated_from_subagent_id": "sub-42"
                      }
                    }
                  },
                  "order": ["grok:ide"]
                }
              }
            }
            """.trimIndent(),
        )
        val sess = store.missionState.value.sessions["grok:ide"]!!
        assertEquals("sub-42", sess.waiting?.escalatedFromSubagentId)

        val live = store.missionState.value.projectLiveSurface("Mac")
        assertNotNull(live)
        assertEquals("grok", live.agentRawName)
        assertEquals("ide", live.surfaceRawName)
        assertEquals("Cursor", live.harnessName)
    }

    @Test
    fun decodesPlanStepsAndComputesStepMetricsAndHeadline() {
        val store = A2uiStore()
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "mission_control",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "host": { "name": "Mac" },
                  "summary": { "running": 2, "waiting": 0, "error": 0, "idle": 0, "stale": 0, "ended": 0, "total": 2 },
                  "attention": [],
                  "sessions": {
                    "ag:steps": {
                      "session_key": "ag:steps",
                      "agent": "antigravity",
                      "surface": "ide",
                      "project_name": "herdall",
                      "git_branch": "main",
                      "status": "running",
                      "files_touched": ["src/apns.rs"],
                      "digest": {
                        "phase": "editing",
                        "headline": "Editing apns.rs",
                        "stats": { "reads": 4, "edits": 2, "commands": 1, "files_edited": 1 }
                      },
                      "plan_steps": [
                        { "id": "s1", "label": "Audit schema", "state": "done" },
                        { "id": "s2", "label": "Skip legacy", "state": "skipped" },
                        { "id": "s3", "label": "  Wire UI block  ", "state": "active" },
                        { "id": "s4", "label": "Verify Live Activity", "state": "active" },
                        { "id": "s5", "label": "Run tests", "state": "pending" },
                        { "id": "s6", "label": "Check lint", "state": "pending" },
                        { "id": "s7", "label": "Build iOS", "state": "pending" },
                        { "id": "s8", "label": "Ship release", "state": "pending" }
                      ]
                    },
                    "claude:legacy": {
                      "session_key": "claude:legacy",
                      "agent": "claude",
                      "surface": "cli",
                      "project_name": "legacy",
                      "status": "running"
                    }
                  },
                  "order": ["ag:steps", "claude:legacy"]
                }
              }
            }
            """.trimIndent(),
        )

        val sess = store.missionState.value.sessions["ag:steps"]!!
        assertEquals(8, sess.planSteps.size)
        assertEquals(2, sess.completedStepsCount)
        assertEquals(2, sess.activeStepsCount)
        assertFalse(sess.hasFailedSteps)
        assertTrue(sess.hasChecklistSteps)
        // (2 + 0.5 * 2) / 8 = 3 / 8 = 0.375
        assertEquals(0.375f, sess.stepProgressFraction!!, 0.0001f)
        assertEquals("Wire UI block (+1)", sess.activeStepHeadline)

        // STEPS sits before FILES and TOOLS in instrumentFacts
        assertEquals(
            listOf("Steps" to "2/8", "Files" to "1 edited", "Tools" to "7 calls"),
            sess.instrumentFacts.map { it.label to it.value },
        )

        // Legacy payload omitting plan_steps defaults to emptyList()
        val legacy = store.missionState.value.sessions["claude:legacy"]!!
        assertTrue(legacy.planSteps.isEmpty())
        assertFalse(legacy.hasChecklistSteps)
        assertNull(legacy.stepProgressFraction)
        assertNull(legacy.activeStepHeadline)

        // Minimum floor 0.06f when all pending
        val allPending = legacy.copy(
            planSteps = (1..20).map { RunNode("p$it", "Step $it", "pending") },
        )
        assertEquals(0.06f, allPending.stepProgressFraction!!, 0.0001f)
        assertNull(allPending.activeStepHeadline)

        // UTF-16 > 80 chars omits (+1) suffix
        val longLabel = "A".repeat(78)
        val longActive = legacy.copy(
            planSteps = listOf(
                RunNode("1", longLabel, "active"),
                RunNode("2", "Second active", "active"),
            ),
        )
        assertEquals(longLabel, longActive.activeStepHeadline)

        // Exact 80 UTF-16 boundary includes (+1) (75 + 5 == 80)
        val exactLabel = "A".repeat(75)
        val exactActive = legacy.copy(
            planSteps = listOf(
                RunNode("1", exactLabel, "active"),
                RunNode("2", "Second active", "active"),
            ),
        )
        assertEquals("$exactLabel (+1)", exactActive.activeStepHeadline)

        // Custom run.nodes disables checklist replacement (hasChecklistSteps == false)
        val withNodes = sess.copy(
            run = RunMetadata(
                nodes = listOf(RunNode("n1", "Build", "active")),
                metrics = linkedMapOf("Eval" to "92%", "Cost" to "$1.20", "Pass" to "98%"),
            ),
        )
        assertFalse(withNodes.hasChecklistSteps)
        // Custom 3 run.metrics keeps all 3 slots without being displaced by STEPS
        assertEquals(listOf("Eval", "Cost", "Pass"), withNodes.instrumentFacts.map { it.label })

        // Custom run with 1 metric + progress leaves 3rd slot for STEPS
        val withOneMetric = sess.copy(
            run = RunMetadata(
                progressPct = 50,
                metrics = linkedMapOf("Cost" to "$0.40"),
            ),
        )
        assertTrue(withOneMetric.hasChecklistSteps)
        assertEquals(
            listOf("Cost" to "$0.40", "Progress" to "50%", "Steps" to "2/8"),
            withOneMetric.instrumentFacts.map { it.label to it.value },
        )
    }

    @Test
    fun compactPlanStepsWindowPrioritizesErrorActivePrevDoneAndNextPending() {
        val base = SessionSnapshot(
            sessionKey = "ag:win",
            agent = AgentKind.ANTIGRAVITY,
            projectName = "herdall",
            status = SessionStatus.RUNNING,
        )

        // Standard 8 steps: 2 done, 1 active, 5 pending
        val eightSteps = listOf(
            RunNode("1", "S1", "done"),
            RunNode("2", "S2", "done"),
            RunNode("3", "S3", "active"),
            RunNode("4", "S4", "pending"),
            RunNode("5", "S5", "pending"),
            RunNode("6", "S6", "pending"),
            RunNode("7", "S7", "pending"),
            RunNode("8", "S8", "pending"),
        )
        val s8 = base.copy(planSteps = eightSteps)
        assertEquals(listOf("2", "3", "4", "5"), s8.compactPlanSteps(4).map { it.id })
        assertEquals(listOf("2", "3", "4"), s8.compactPlanSteps(3).map { it.id })

        // Error + 2 active + prev done with limit 4
        val withError = base.copy(
            planSteps = listOf(
                RunNode("1", "S1", "done"),
                RunNode("2", "S2", "skipped"),
                RunNode("3", "S3", "error"),
                RunNode("4", "S4", "active"),
                RunNode("5", "S5", "active"),
                RunNode("6", "S6", "pending"),
            ),
        )
        assertTrue(withError.hasFailedSteps)
        assertEquals(listOf("2", "3", "4", "5"), withError.compactPlanSteps(4).map { it.id })
        assertEquals(listOf("3", "4", "5"), withError.compactPlanSteps(3).map { it.id })

        // Small list (<= limit) returns all steps unchanged
        val small = base.copy(planSteps = eightSteps.take(3))
        assertEquals(listOf("1", "2", "3"), small.compactPlanSteps(4).map { it.id })

        // DemoMissionData primary herdall session showcases 2/8 checklist
        val demo = DemoMissionData.buildInitialMissionState(1_700_000_000_000L)
        val demoHerdall = demo.sessions["demo:herdall"]
        assertNotNull(demoHerdall)
        assertEquals(8, demoHerdall.planSteps.size)
        assertEquals(2, demoHerdall.completedStepsCount)
        assertEquals(1, demoHerdall.activeStepsCount)
        assertTrue(demoHerdall.hasChecklistSteps)
        assertEquals("Steps", demoHerdall.instrumentFacts[0].label)
        assertEquals("2/8", demoHerdall.instrumentFacts[0].value)
    }

    @Test
    fun decodesInitialGoalAndActivePlanAndComputesDistinctLatestRequest() {
        val store = A2uiStore()
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "mission_control",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "host": { "name": "Mac" },
                  "summary": { "running": 2, "waiting": 0, "error": 0, "idle": 0, "stale": 0, "ended": 0, "total": 2 },
                  "attention": [],
                  "sessions": {
                    "ag:mission": {
                      "session_key": "ag:mission",
                      "agent": "antigravity",
                      "surface": "ide",
                      "project_name": "herdall",
                      "status": "running",
                      "initial_goal": "Polish cross-platform session goal context and file showcase",
                      "active_plan_path": "/Users/dev/.claude/plans/goal-context-plan.md",
                      "last_prompt_preview": "Bir görsel daha bunun hakkında ne düşünüyorsun?"
                    },
                    "claude:legacy": {
                      "session_key": "claude:legacy",
                      "agent": "claude",
                      "surface": "cli",
                      "project_name": "herdall",
                      "status": "running",
                      "last_prompt_preview": "Fix unit test flake"
                    }
                  },
                  "order": ["ag:mission", "claude:legacy"]
                }
              }
            }
            """.trimIndent(),
        )

        val mission = store.missionState.value.sessions["ag:mission"]!!
        assertEquals("Polish cross-platform session goal context and file showcase", mission.initialGoal)
        assertEquals("/Users/dev/.claude/plans/goal-context-plan.md", mission.activePlanPath)
        assertEquals("goal-context-plan.md", mission.activePlanDisplayName)
        assertEquals("Polish cross-platform session goal context and file showcase", mission.sessionGoalText)
        assertEquals("Bir görsel daha bunun hakkında ne düşünüyorsun?", mission.distinctLatestRequest)

        // instrumentTrail uses initialGoal as GOAL when digest.goal is absent
        assertEquals("GOAL", mission.instrumentTrail.first().tag)
        assertEquals("Polish cross-platform session goal context and file showcase", mission.instrumentTrail.first().title)

        // Legacy JSON omitting initial_goal and active_plan_path decodes cleanly
        val legacy = store.missionState.value.sessions["claude:legacy"]!!
        assertNull(legacy.initialGoal)
        assertNull(legacy.activePlanPath)
        assertNull(legacy.activePlanDisplayName)
        assertEquals("Fix unit test flake", legacy.sessionGoalText)
        // Identical to sessionGoalText -> suppressed
        assertNull(legacy.distinctLatestRequest)

        // Short (< 4 chars) latest prompt is suppressed
        assertNull(mission.copy(lastPromptPreview = "ok!").distinctLatestRequest)
        // Prefix of goal (case-insensitive) is suppressed
        assertNull(mission.copy(lastPromptPreview = "polish cross-platform session goal").distinctLatestRequest)
        // Goal is prefix of latest prompt (case-insensitive) is suppressed
        assertNull(
            mission.copy(
                lastPromptPreview = "POLISH CROSS-PLATFORM SESSION GOAL CONTEXT AND FILE SHOWCASE with extra details",
            ).distinctLatestRequest,
        )
        // >160-char Turn 1 prompt where initial_goal ends with "…" and last_prompt_preview is untruncated
        val longFullPrompt = "Implement cross-platform session goal context, active plan chip, and repo-first file showcase across Rust daemon, KMP shared models, iOS SwiftUI, Android Jetpack Compose, and macOS menu bar popover cleanly with full test coverage"
        val truncatedGoal = longFullPrompt.take(160) + "…"
        assertNull(
            mission.copy(
                initialGoal = truncatedGoal,
                lastPromptPreview = longFullPrompt,
            ).distinctLatestRequest,
        )
        // Bare ellipsis goal must NOT suppress a real distinct latest request
        assertEquals(
            "Check failing iOS test",
            mission.copy(
                initialGoal = "...",
                lastPromptPreview = "Check failing iOS test",
            ).distinctLatestRequest,
        )
        // Bare ellipsis latest prompt is suppressed
        assertNull(mission.copy(lastPromptPreview = "....").distinctLatestRequest)
        // Digest goal takes precedence over initialGoal
        val withDigestGoal = mission.copy(
            digest = SessionDigest(
                phase = ActivityPhase.EDITING,
                headline = "Editing models",
                goal = "Digest mission goal",
                detail = "Updating KMP and Swift",
            ),
        )
        assertEquals("Digest mission goal", withDigestGoal.sessionGoalText)
        assertEquals("GOAL", withDigestGoal.instrumentTrail.first().tag)
        assertEquals("Digest mission goal", withDigestGoal.instrumentTrail.first().title)
        assertEquals("Updating KMP and Swift", withDigestGoal.instrumentTrail.first().detail)
    }

    @Test
    fun prioritizedShowcaseFilesRanksRepoAheadOfScratchArtifactsAndFallsBackOnlyWhenEmpty() {
        val scratchPlist = "/Users/dev/.gemini/antigravity-cli/brain/550e8400-e29b-41d4-a716-446655440000/scratch/ExportOptions-TestFlight-Upload.plist"
        val scratchWin = "C:\\Users\\dev\\.gemini\\antigravity\\brain\\abc\\scratch\\tmp.txt"
        val geminiScratch = "~/.gemini/scratch/helper.sh"
        val relScratch = "scratch/ExportOptions.plist"
        val dotRelScratch = "./scratch/tmp.json"
        val repoScratch = "/Users/dev/herdall/src/scratch/experiment.rs"
        val nonScratchArtifact = "/Users/dev/.gemini/antigravity/brain/550e8400/spec.md"
        val planFile = "/Users/dev/.claude/plans/ux-polish.md"

        assertTrue(isScratchArtifactPath(scratchPlist))
        assertTrue(isScratchArtifactPath(scratchWin))
        assertTrue(isScratchArtifactPath(geminiScratch))
        assertTrue(isScratchArtifactPath(relScratch))
        assertTrue(isScratchArtifactPath(dotRelScratch))
        assertFalse(isScratchArtifactPath(repoScratch))
        assertFalse(isScratchArtifactPath(nonScratchArtifact))

        val mixed = SessionSnapshot(
            sessionKey = "ag:mixed",
            agent = AgentKind.ANTIGRAVITY,
            projectName = "herdall",
            status = SessionStatus.RUNNING,
            filesTouched = listOf(
                "   ",
                nonScratchArtifact,
                "/Users/dev/herdall/src/engine.rs",
                planFile,
                "  /Users/dev/herdall/src\\models.rs  ",
                "/Users/dev/herdall/src/models.rs",
                "/Users/dev/herdall/src/engine.rs", // duplicate older entry -> newest position wins
                relScratch,
                dotRelScratch,
                scratchPlist,
            ),
        )

        // Tier order: REPO (newest first, deduped) -> PLAN -> non-scratch ARTIFACT; scratch excluded!
        assertEquals(
            listOf(
                "/Users/dev/herdall/src/engine.rs",
                "/Users/dev/herdall/src/models.rs",
                planFile,
                nonScratchArtifact,
            ),
            mixed.prioritizedShowcaseFiles,
        )

        val fileRow = mixed.instrumentTrail.first { it.tag == "FILE" }
        assertEquals("engine.rs, models.rs", fileRow.title)
        assertEquals("+2 more", fileRow.detail)
        assertFalse(fileRow.title.contains("ExportOptions-TestFlight-Upload.plist"))

        // Completed branch also uses repo-first showcase
        val completedMixed = mixed.copy(status = SessionStatus.ENDED)
        val doneFileRow = completedMixed.instrumentTrail.first { it.tag == "FILE" }
        assertEquals("engine.rs, models.rs", doneFileRow.title)
        assertEquals("+2 more", doneFileRow.detail)

        // Scratch-only session falls back to scratch artifacts
        val scratchOnly = SessionSnapshot(
            sessionKey = "ag:scratch-only",
            agent = AgentKind.ANTIGRAVITY,
            projectName = "herdall",
            status = SessionStatus.RUNNING,
            filesTouched = listOf(scratchPlist),
        )
        assertEquals(listOf(scratchPlist), scratchOnly.prioritizedShowcaseFiles)
        val scratchRow = scratchOnly.instrumentTrail.first { it.tag == "FILE" }
        assertEquals("ExportOptions-TestFlight-Upload.plist", scratchRow.title)
        assertNull(scratchRow.detail)
    }

    @Test
    fun dualAnchorOutcomeCollapsedLeadClosingQuestionAndStageCaptionParity() {
        val trDetail = """
            Proje belleği repo köküne eklendi ve commit edildi (`37b89a6`):
            - `AGENTS.md`: mimari değişmezler
            - `CLAUDE.md`: ince referans

            Bu commit'i `origin/main`'e push edeyim mi? İsterseniz `docs/superpowers/` altındaki eski plan ve spec dosyalarını da temizleyebilirim.
        """.trimIndent()

        val withQuestion = SessionSnapshot(
            sessionKey = "antigravity:tr-q",
            agent = AgentKind.ANTIGRAVITY,
            projectName = "herdall",
            status = SessionStatus.IDLE,
            lastOutcomePreview = "Proje belleği repo köküne eklendi ve commit edildi (37b89a6).",
            lastOutcomeDetail = trDetail,
            digest = SessionDigest(
                phase = ActivityPhase.IDLE,
                headline = "Ready · 2 files updated",
                stats = SessionDigestStats(filesEdited = 2, edits = 2, reads = 4),
            ),
            lastTurnDurationMs = 126_000L,
        )
        assertEquals(
            "Proje belleği repo köküne eklendi ve commit edildi (37b89a6).",
            withQuestion.outcomeCollapsedLead,
        )
        assertEquals(
            "Bu commit'i origin/main'e push edeyim mi? İsterseniz docs/superpowers/ altındaki eski plan ve spec dosyalarını da temizleyebilirim.",
            withQuestion.outcomeClosingQuestion,
        )
        assertTrue(withQuestion.outcomeHasRichStructure)
        assertTrue(withQuestion.stageCaptionLine.contains("Finished in"))

        // Legacy raw markdown without lastOutcomePreview strips syntax cleanly
        val legacyMd = SessionSnapshot(
            sessionKey = "claude:legacy-md",
            agent = AgentKind.CLAUDE,
            projectName = "herdall",
            status = SessionStatus.IDLE,
            lastOutcomePreview = null,
            lastOutcomeDetail = "### **Summary**\n- Updated [AGENTS.md](file:///Users/dev/AGENTS.md) and `last_outcome_detail`",
        )
        val lead = legacyMd.outcomeCollapsedLead!!
        assertFalse(lead.contains("###"))
        assertFalse(lead.contains("**"))
        assertFalse(lead.contains("file:///"))
        assertTrue(lead.contains("last_outcome_detail"))
        assertNull(legacyMd.outcomeClosingQuestion)

        // Question marks inside URLs, inline code `Result?`, or fenced code blocks NEVER trigger closing question
        val nonQuestions = SessionSnapshot(
            sessionKey = "claude:non-q",
            agent = AgentKind.CLAUDE,
            projectName = "herdall",
            status = SessionStatus.IDLE,
            lastOutcomeDetail = "Checked [docs](https://example.com?foo=1) and fixed `Result?`.\n\n```rust\nfn ok() -> Result<()> { bar()? }\n```",
        )
        assertNull(nonQuestions.outcomeClosingQuestion)

        // Without lastOutcomeDetail, stageCaptionLine falls back to lastOutcomePreview on read-only IDLE
        val previewOnly = SessionSnapshot(
            sessionKey = "claude:prev-only",
            agent = AgentKind.CLAUDE,
            projectName = "herdall",
            status = SessionStatus.IDLE,
            lastOutcomePreview = "Found 3 callers of parse()",
            lastOutcomeDetail = null,
        )
        assertEquals("Found 3 callers of parse()", previewOnly.stageCaptionLine)
    }

    @Test
    fun proactiveHandoffSignalCoversAllFiveSignalsAcrossAgents() {
        val nowMs = 1_795_000_000_000L
        val base = SessionSnapshot(
            sessionKey = "cline:s1",
            agent = AgentKind.CLINE,
            projectName = "herdall",
            status = SessionStatus.RUNNING,
        )
        assertNull(base.proactiveHandoffSignal(emptyList(), nowMs))

        val fixLoop = base.copy(
            advisories = listOf(
                dev.herdall.shared.model.SessionAdvisory(
                    id = "a1",
                    kind = dev.herdall.shared.model.AdvisoryKind.FIX_LOOP,
                    title = "Fix loop",
                )
            )
        )
        assertEquals(
            dev.herdall.shared.model.ProactiveHandoffSignal.FIX_LOOP,
            fixLoop.proactiveHandoffSignal(emptyList(), nowMs),
        )
        assertTrue(fixLoop.hasRunwayContent(emptyList(), nowMs))

        val stalled = base.copy(
            advisories = listOf(
                dev.herdall.shared.model.SessionAdvisory(
                    id = "a2",
                    kind = dev.herdall.shared.model.AdvisoryKind.TOOL_STALL,
                    title = "Stalled",
                )
            )
        )
        assertEquals(
            dev.herdall.shared.model.ProactiveHandoffSignal.TOOL_STALL,
            stalled.proactiveHandoffSignal(emptyList(), nowMs),
        )

        val heavyContext = base.copy(
            usage = dev.herdall.shared.model.SessionUsage(contextUsedPct = 88)
        )
        assertEquals(
            dev.herdall.shared.model.ProactiveHandoffSignal.CONTEXT_ROT,
            heavyContext.proactiveHandoffSignal(emptyList(), nowMs),
        )
    }

    @Test
    fun passiveApprovalDetailHelpersMatchAcrossStates() {
        val passive = dev.herdall.shared.model.WaitingState(
            reason = dev.herdall.shared.model.WaitReason.PERMISSION,
            messagePreview = "Tool approval needed in Antigravity CLI",
            toolName = "run_command",
            targetSummary = "xcodebuild -scheme Herdall build",
        )
        assertTrue(passive.hasPassiveApprovalDetail)
        assertEquals("RUN_COMMAND", passive.passiveApprovalToolBadge)
        assertEquals("xcodebuild -scheme Herdall build", passive.passiveApprovalCodePreview)
        assertEquals("Tool approval needed in Antigravity CLI", passive.passiveApprovalCaption)

        val gated = passive.copy(
            gate = dev.herdall.shared.model.PendingGateInfo(
                gateId = "g1",
                payloadDigest = "d1",
                toolName = "Bash",
                commandPreview = "cargo test",
                expiresAtMs = 1_800_000_000_000L,
            )
        )
        assertFalse(gated.hasPassiveApprovalDetail)

        val question = dev.herdall.shared.model.WaitingState(
            reason = dev.herdall.shared.model.WaitReason.QUESTION,
            messagePreview = "Ship it?",
            toolName = "ask_question",
            questions = listOf(dev.herdall.shared.model.GateQuestionItem(question = "Ship it?")),
        )
        assertFalse(question.hasPassiveApprovalDetail)

        val empty = dev.herdall.shared.model.WaitingState(
            reason = dev.herdall.shared.model.WaitReason.PERMISSION,
            messagePreview = "   ",
            toolName = "",
            targetSummary = null,
        )
        assertFalse(empty.hasPassiveApprovalDetail)
        assertNull(empty.passiveApprovalToolBadge)
        assertNull(empty.passiveApprovalCodePreview)
        assertNull(empty.passiveApprovalCaption)
    }

    @Test
    fun gateCountdownHelpersFormatVisibleAndSpokenLabels() {
        val now = 1_800_000_000_000L
        assertEquals("2:54 left", dev.herdall.shared.model.formatGateCountdown(now + 174_000L, now))
        assertEquals("Expires in 2 minutes 54 seconds", dev.herdall.shared.model.formatGateCountdownAccessibility(now + 174_000L, now))
        assertEquals("0:05 left", dev.herdall.shared.model.formatGateCountdown(now + 5_900L, now))
        assertEquals("Expires in 5 seconds", dev.herdall.shared.model.formatGateCountdownAccessibility(now + 5_900L, now))
        assertEquals("1:00 left", dev.herdall.shared.model.formatGateCountdown(now + 60_000L, now))
        assertEquals("Expires in 1 minute", dev.herdall.shared.model.formatGateCountdownAccessibility(now + 60_000L, now))
        assertEquals("Expires in 1 minute 1 second", dev.herdall.shared.model.formatGateCountdownAccessibility(now + 61_000L, now))
        assertEquals("9:00 left", dev.herdall.shared.model.formatGateCountdown(now + 540_000L, now))
        assertEquals("0:00 left", dev.herdall.shared.model.formatGateCountdown(now - 3_000L, now))
        assertEquals("Expires in 0 seconds", dev.herdall.shared.model.formatGateCountdownAccessibility(now - 3_000L, now))

        val gate = dev.herdall.shared.model.PendingGateInfo(
            gateId = "g1",
            payloadDigest = "d1",
            expiresAtMs = now + 174_000L,
            maxExpiresAtMs = now + 540_000L,
        )
        assertTrue(gate.isExtendable)
        assertEquals(174L, gate.remainingSeconds(now))
        assertEquals("2:54 left", gate.countdownLabel(now))
        assertEquals("Expires in 2 minutes 54 seconds", gate.countdownAccessibilityLabel(now))
        assertFalse(gate.copy(maxExpiresAtMs = null).isExtendable)
        assertFalse(gate.copy(expiresAtMs = now + 540_000L).isExtendable)
    }

    @Test
    fun hostDisplayNameAndDeferLabelsFallBackToYourComputer() {
        assertEquals("Alex's MacBook Pro", dev.herdall.shared.model.hostDisplayName(" Alex's MacBook Pro "))
        assertEquals("Studio", dev.herdall.shared.model.hostDisplayName("  ", "Studio"))
        assertEquals("Studio", dev.herdall.shared.model.hostDisplayName("Herdall Host", "Studio"))
        assertEquals("your computer", dev.herdall.shared.model.hostDisplayName(null))
        assertEquals("your computer", dev.herdall.shared.model.hostDisplayName("", "Herdall Host"))
        assertEquals("your computer", dev.herdall.shared.model.hostDisplayName("This Mac"))

        assertEquals("Decide on computer", dev.herdall.shared.model.deferActionLabel())
        assertEquals("Decide on Mac", dev.herdall.shared.model.deferActionLabel("macOS"))
        assertEquals("Decide on computer", dev.herdall.shared.model.deferActionLabel("linux"))
        assertEquals("Decide on Alex's MacBook Pro", dev.herdall.shared.model.deferActionAccessibilityLabel("Alex's MacBook Pro"))
        assertEquals("Decide on your computer", dev.herdall.shared.model.deferActionAccessibilityLabel(null))
        assertEquals("Waiting for Studio\u2026", dev.herdall.shared.model.gateWaitingForHostLabel("Studio"))
    }

    @Test
    fun gateFallbackPostureAndAutoResumeHelpersMatchSwift() {
        val now = 1_800_000_000_000L
        val base = SessionSnapshot(
            sessionKey = "claude:s1",
            agent = AgentKind.CLAUDE,
            projectName = "herdall",
            status = SessionStatus.WAITING_INPUT,
        )
        assertNull(base.visibleGateFallback(now))
        assertNull(base.gateFallbackMessage("Studio", now))
        assertNull(base.approvalPostureBadge)
        assertNull(base.approvalPostureNotice)
        assertFalse(base.isRemoteApprovalOff)
        assertNull(base.quotaAutoResumeLine(now))

        fun fallback(reason: String, atMs: Long = now - 60_000L) =
            base.copy(lastGateFallback = dev.herdall.shared.model.GateFallbackInfo("g1", reason, atMs))
        assertEquals("Time's up. Decide on Studio.", fallback("timeout").gateFallbackMessage("Studio", now))
        assertEquals("Answered on Studio.", fallback("answered_on_host").gateFallbackMessage("Studio", now))
        assertEquals(
            "Herdall restarted. Decide on your computer.",
            fallback("shutdown").gateFallbackMessage("Herdall Host", now),
        )
        assertNull(fallback("future_reason").gateFallbackMessage("Studio", now))
        assertNotNull(fallback("future_reason").visibleGateFallback(now))
        // Older than 10 minutes, or hidden while a new gate is open.
        assertNull(fallback("timeout", now - 600_001L).gateFallbackMessage("Studio", now))
        assertNotNull(fallback("timeout", now - 600_000L).gateFallbackMessage("Studio", now))
        val withGate = fallback("timeout").copy(
            waiting = dev.herdall.shared.model.WaitingState(
                gate = dev.herdall.shared.model.PendingGateInfo(gateId = "g2", payloadDigest = "d2"),
            ),
        )
        assertNull(withGate.gateFallbackMessage("Studio", now))

        fun posture(posture: String, label: String) =
            base.copy(approvalPosture = dev.herdall.shared.model.ApprovalPosture(posture, label))
        assertNull(posture("gated", "Approvals on").approvalPostureBadge)
        assertEquals("Auto mode", posture("gated", "Auto mode").approvalPostureBadge)
        assertEquals("Edits auto-approved", posture("edits_auto", "Edits auto-approved").approvalPostureBadge)
        assertEquals("Plan mode", posture("plan_only", "Plan mode").approvalPostureBadge)
        val ungated = posture("ungated", "Approvals off")
        assertEquals("Approvals off", ungated.approvalPostureBadge)
        assertTrue(ungated.isRemoteApprovalOff)
        assertEquals("Remote approvals are off for this session.", ungated.approvalPostureNotice)
        assertNull(posture("edits_auto", "Edits auto-approved").approvalPostureNotice)
        assertEquals("Future", posture("future", "Future").approvalPostureBadge)
        assertNull(posture("ungated", "  ").approvalPostureBadge)

        fun resume(state: String, atMs: Long = now - 60_000L) =
            base.copy(quotaAutoResume = dev.herdall.shared.model.QuotaAutoResumeInfo(state, null, atMs))
        assertEquals("Claude resumed after the usage limit.", resume("fired").quotaAutoResumeLine(now))
        assertEquals(
            "Auto-resume is off. Resume the session on your computer when the limit resets.",
            resume("disabled").quotaAutoResumeLine(now),
        )
        assertEquals(
            "Auto-resume didn't run. Continue the session on your computer.",
            resume("stale").quotaAutoResumeLine(now),
        )
        assertNull(resume("future").quotaAutoResumeLine(now))
        assertNull(resume("fired", now - 1_800_001L).quotaAutoResumeLine(now))
        assertNotNull(resume("fired", now - 1_800_000L).visibleQuotaAutoResume(now))

        assertEquals("Waiting for your approval", dev.herdall.shared.model.waitingReasonLabel(dev.herdall.shared.model.WaitReason.PERMISSION))
        assertEquals("Waiting for your answer", dev.herdall.shared.model.waitingReasonLabel(dev.herdall.shared.model.WaitReason.QUESTION))
        assertEquals("Waiting for you", dev.herdall.shared.model.waitingReasonLabel(dev.herdall.shared.model.WaitReason.UNKNOWN))
        assertEquals(
            "When time runs out, approval moves to Studio; the agent waits.",
            dev.herdall.shared.model.gateTimeoutHint("Studio"),
        )
        assertEquals(
            "When time runs out, approval moves to your computer; the agent waits.",
            dev.herdall.shared.model.gateTimeoutHint(null),
        )
        val staleRun = base.copy(status = SessionStatus.STALE, run = RunMetadata())
        assertEquals(
            "No recent activity — check the tool running this agent on your computer.",
            staleRun.stageCaptionLine,
        )
    }

    @Test
    fun phase4ActiveAllowRulesVisibilityFiltersExpiredAndSortsByExpiry() {
        val now = 1_700_000_000_000L
        val session = SessionSnapshot(
            sessionKey = "claude:rules",
            agent = AgentKind.CLAUDE,
            projectName = "herdall",
            status = SessionStatus.RUNNING,
            activeAllowRules = listOf(
                dev.herdall.shared.model.ActiveAllowRuleInfo("shell", "expired*", now - 1_000L, "lan:d1"),
                dev.herdall.shared.model.ActiveAllowRuleInfo("shell", "npm test*", now + 900_000L, "lan:d1"),
                dev.herdall.shared.model.ActiveAllowRuleInfo("shell", "cargo test*", now + 300_000L, "lan:d1"),
                dev.herdall.shared.model.ActiveAllowRuleInfo("shell", "   ", now + 600_000L, "lan:d1"),
            ),
        )
        val visible = session.visibleAllowRules(now)
        assertEquals(listOf("cargo test*", "npm test*"), visible.map { it.pattern })
        assertEquals(5, visible[0].remainingMinutes(now))
        assertTrue(session.supportsIdleCliResume)
        assertFalse(session.copy(agent = AgentKind.ANTIGRAVITY).supportsIdleCliResume)
        assertFalse(session.copy(run = RunMetadata()).supportsIdleCliResume)

        val health = dev.herdall.shared.model.HealthResponse(remoteIdleReplyEnabled = true)
        assertTrue(health.toHostCapabilities().remoteIdleReplyEnabled)
    }
}
