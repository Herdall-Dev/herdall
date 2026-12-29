package dev.herdall.shared.demo

import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.a2ui.SESSION_DETAIL_SURFACE_PREFIX
import dev.herdall.shared.a2ui.SessionDetailUiState
import dev.herdall.shared.model.ActiveAllowRuleInfo
import dev.herdall.shared.model.ActiveSubagent
import dev.herdall.shared.model.ActiveTool
import dev.herdall.shared.model.ActivityPhase
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.AgentQuota
import dev.herdall.shared.model.AgentSurface
import dev.herdall.shared.model.ApprovalPosture
import dev.herdall.shared.model.AttentionItem
import dev.herdall.shared.model.CanonicalEvent
import dev.herdall.shared.model.DailyFlightDay
import dev.herdall.shared.model.DailyFlightLog
import dev.herdall.shared.model.FileLineDelta
import dev.herdall.shared.model.FilePreviewResponse
import dev.herdall.shared.model.FilePreviewResult
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.GatePromptKind
import dev.herdall.shared.model.GateQuestionItem
import dev.herdall.shared.model.GateQuestionOption
import dev.herdall.shared.model.GateRiskLevel
import dev.herdall.shared.model.HostInfo
import dev.herdall.shared.model.LineTotals
import dev.herdall.shared.model.Milestone
import dev.herdall.shared.model.MissionSummary
import dev.herdall.shared.model.PendingGateInfo
import dev.herdall.shared.model.PreviewImage
import dev.herdall.shared.model.PullRequestInfo
import dev.herdall.shared.model.QuotaWindow
import dev.herdall.shared.model.RunNode
import dev.herdall.shared.model.SessionDigest
import dev.herdall.shared.model.SessionDigestStats
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.SessionUsage
import dev.herdall.shared.model.SubagentStatus
import dev.herdall.shared.model.WaitReason
import dev.herdall.shared.model.WaitingState
import dev.herdall.shared.model.classifyTouchedPath
import dev.herdall.shared.model.imageSize
import dev.herdall.shared.model.stripOutcomeMarkdownToPlainText
import dev.herdall.shared.relay.Base64Url
import kotlinx.datetime.Clock
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/**
 * The demo inbox: the first thing a new user (or a store reviewer) sees before pairing. It tells
 * one small story in fictional repositories, with one session for every state the inbox knows.
 */
object DemoMissionData {
    const val HOST_NAME: String = "studio-mac"

    const val LOGIN_KEY: String = "demo:login"
    const val EXPORT_KEY: String = "demo:csv"
    const val LANDING_KEY: String = "demo:landing"
    const val IMPORT_KEY: String = "demo:import"
    const val DOCS_KEY: String = "demo:docs"
    const val SYNC_KEY: String = "demo:sync"
    const val EVALS_KEY: String = "demo:evals"

    const val LOGIN_EDIT_GATE_ID: String = "demo:gate-login-edit"
    const val LOGIN_PUSH_GATE_ID: String = "demo:gate-login-push"
    const val EXPORT_GATE_ID: String = "demo:gate-csv-question"

    /** How long a demo request can be answered before it goes back to the computer. */
    const val GATE_WINDOW_MS: Long = 60_000L
    private const val GATE_MAX_MS: Long = 9L * 60_000L
    private const val MIN: Long = 60_000L

    fun nowMs(): Long = Clock.System.now().toEpochMilliseconds()

    fun buildInitialMissionState(now: Long = nowMs()): MissionControlUiState {
        val sessions = listOf(
            login(now),
            export(now),
            landing(now),
            importJob(now),
            docs(now),
            sync(now),
            evals(now),
        )
        return rebuildState(sessions.associateBy { it.sessionKey }, quotas(now), FLIGHT_LOG)
    }

    /** Sessions of the sample story that left the list. */
    fun history(now: Long = nowMs()): List<SessionSnapshot> {
        fun ended(
            id: String, agent: AgentKind, repo: String, title: String, ask: String, result: String, hoursAgo: Long,
        ) = SessionSnapshot(
            sessionKey = "demo:history-$id",
            agent = agent,
            surface = AgentSurface.CLI,
            projectName = repo,
            projectRoot = "/Users/demo/code/$repo",
            repoRoot = "/Users/demo/code/$repo",
            gitBranch = "main",
            status = SessionStatus.ENDED,
            agentTitle = title,
            initialGoal = ask,
            lastPromptPreview = ask,
            lastOutcomePreview = result,
            lastOutcomeDetail = result,
            replyRoute = "closed",
            keptOpen = true,
            startedAtMs = now - (hoursAgo * 60 + 20) * MIN,
            statusChangedAtMs = now - hoursAgo * 60 * MIN,
            lastEventAtMs = now - hoursAgo * 60 * MIN,
            lastTurnDurationMs = 11 * MIN,
        )
        return listOf(
            ended(
                "flaky", AgentKind.CLAUDE, "api-gateway", "Fix the flaky login test",
                "The login test fails about once in ten runs. Find out why and fix it.",
                "The test shared one clock with two others. It has its own now and passed 200 runs.", 5,
            ),
            ended(
                "icons", AgentKind.CODEX, "landing", "Shrink the icon files",
                "Make the icons on the landing page smaller without changing how they look.",
                "All 34 icons are SVG now. The page loads 410 KB less.", 26,
            ),
            ended(
                "backup", AgentKind.ANTIGRAVITY, "ops-scripts", "Check the nightly backup",
                "Does the nightly backup still work? Restore one to a scratch database.",
                "Last night's backup restored without errors in 4 minutes.", 73,
            ),
        )
    }

    // The longest wait comes first in the inbox, so the request a visitor can answer waits longest.
    private fun login(now: Long): SessionSnapshot = SessionSnapshot(
        sessionKey = LOGIN_KEY,
        agent = AgentKind.CLAUDE,
        surface = AgentSurface.CLI,
        projectName = "api-gateway",
        projectRoot = "/Users/demo/code/api-gateway",
        repoRoot = "/Users/demo/code/api-gateway",
        gitBranch = "feat/rate-limit",
        status = SessionStatus.WAITING_INPUT,
        model = "claude-opus-4-6",
        seq = 24,
        turnSeq = 2,
        agentTitle = "Rate-limit the login route",
        initialGoal = LOGIN_ASK,
        lastPromptPreview = LOGIN_ASK,
        waiting = WaitingState(
            reason = WaitReason.PERMISSION,
            toolName = "Edit",
            targetSummary = LOGIN_FILE,
            sinceMs = now - 6 * MIN,
            gate = PendingGateInfo(
                gateId = LOGIN_EDIT_GATE_ID,
                payloadDigest = "demo-digest-login-edit",
                toolName = "Edit",
                commandPreview = "Edit \u2192 $LOGIN_FILE",
                expiresAtMs = now + GATE_WINDOW_MS,
                maxExpiresAtMs = now + GATE_MAX_MS,
                remoteAllowed = true,
                kind = GatePromptKind.FILE_EDIT,
                targetPath = LOGIN_FILE,
                diffPreview = LOGIN_DIFF,
                linesAdded = 3,
                linesRemoved = 1,
                riskLevel = GateRiskLevel.MEDIUM,
                sessionRuleSuggestion = "Edit src/routes/*",
            ),
        ),
        startedAtMs = now - 12 * MIN,
        statusChangedAtMs = now - 6 * MIN,
        lastEventAtMs = now - 6 * MIN,
        digest = SessionDigest(
            phase = ActivityPhase.WAITING_APPROVAL,
            headline = "Needs approval \u00b7 Edit login.ts",
            goal = LOGIN_ASK,
            stats = SessionDigestStats(reads = 6, commands = 1),
        ),
        usage = SessionUsage(contextTokens = 76_000L, contextWindowTokens = 200_000L, contextUsedPct = 38),
        quotaObserved = true,
        activeMs = 6 * MIN,
        approvalPosture = ApprovalPosture(posture = "gated", label = "Approvals on"),
    )

    private fun export(now: Long): SessionSnapshot {
        val question = GateQuestionItem(
            header = "Date format",
            question = "Which date format should the export use?",
            options = listOf(
                GateQuestionOption(label = "2026-12-23", detail = "ISO 8601"),
                GateQuestionOption(label = "23.12.2026", detail = "Reader\u2019s locale"),
            ),
        )
        return SessionSnapshot(
            sessionKey = EXPORT_KEY,
            agent = AgentKind.CLAUDE,
            surface = AgentSurface.CLI,
            projectName = "billing-web",
            projectRoot = "/Users/demo/code/billing-web",
            repoRoot = "/Users/demo/code/billing-web",
            gitBranch = "csv-export",
            status = SessionStatus.WAITING_INPUT,
            model = "claude-sonnet-4-6",
            seq = 31,
            turnSeq = 1,
            agentTitle = "Export reports as CSV",
            initialGoal = EXPORT_ASK,
            lastPromptPreview = EXPORT_ASK,
            waiting = WaitingState(
                reason = WaitReason.QUESTION,
                toolName = "AskUserQuestion",
                messagePreview = question.question,
                sinceMs = now - 4 * MIN,
                questions = listOf(question),
                gate = PendingGateInfo(
                    gateId = EXPORT_GATE_ID,
                    payloadDigest = "demo-digest-csv-question",
                    toolName = "AskUserQuestion",
                    commandPreview = question.question,
                    expiresAtMs = now + 5 * MIN,
                    maxExpiresAtMs = now + GATE_MAX_MS,
                    remoteAllowed = true,
                    kind = GatePromptKind.QUESTION,
                    riskLevel = GateRiskLevel.LOW,
                    questions = listOf(question),
                ),
            ),
            filesTouched = listOf("src/reports/export.ts"),
            fileDeltas = mapOf("src/reports/export.ts" to FileLineDelta(added = 41)),
            startedAtMs = now - 13 * MIN,
            statusChangedAtMs = now - 4 * MIN,
            lastEventAtMs = now - 4 * MIN,
            digest = SessionDigest(
                phase = ActivityPhase.WAITING_ANSWER,
                headline = "Waiting for your answer",
                goal = EXPORT_ASK,
                stats = SessionDigestStats(reads = 9, edits = 2, commands = 1, filesEdited = 1),
            ),
            usage = SessionUsage(contextTokens = 82_000L, contextWindowTokens = 200_000L, contextUsedPct = 41),
            quotaObserved = true,
            activeMs = 9 * MIN,
            approvalPosture = ApprovalPosture(posture = "gated", label = "Approvals on"),
        )
    }

    private fun landing(now: Long): SessionSnapshot = SessionSnapshot(
        sessionKey = LANDING_KEY,
        agent = AgentKind.ANTIGRAVITY,
        surface = AgentSurface.IDE,
        projectName = "landing-page",
        projectRoot = "/Users/demo/code/landing-page",
        repoRoot = "/Users/demo/code/landing-page",
        gitBranch = "main",
        status = SessionStatus.WAITING_INPUT,
        model = "gemini-3-pro",
        seq = 17,
        turnSeq = 1,
        agentTitle = "Shrink the landing page images",
        initialGoal = LANDING_ASK,
        lastPromptPreview = LANDING_ASK,
        waiting = WaitingState(
            reason = WaitReason.PERMISSION,
            toolName = "run_command",
            targetSummary = "npm run build",
            sinceMs = now - 1 * MIN,
        ),
        filesTouched = listOf("src/components/Hero.astro", HERO_IMAGE),
        fileDeltas = mapOf("src/components/Hero.astro" to FileLineDelta(added = 8, removed = 3)),
        startedAtMs = now - 10 * MIN,
        statusChangedAtMs = now - 1 * MIN,
        lastEventAtMs = now - 1 * MIN,
        digest = SessionDigest(
            phase = ActivityPhase.WAITING_APPROVAL,
            headline = "Needs approval \u00b7 npm run build",
            goal = LANDING_ASK,
            stats = SessionDigestStats(reads = 5, edits = 2, filesEdited = 2),
        ),
        usage = SessionUsage(contextTokens = 290_000L, contextWindowTokens = 1_000_000L, contextUsedPct = 29),
        activeMs = 9 * MIN,
    )

    private fun importJob(now: Long): SessionSnapshot = SessionSnapshot(
        sessionKey = IMPORT_KEY,
        agent = AgentKind.OPENCODE,
        surface = AgentSurface.CLI,
        projectName = "importer",
        projectRoot = "/Users/demo/code/importer",
        repoRoot = "/Users/demo/code/importer",
        gitBranch = "fix-retry",
        status = SessionStatus.ERROR,
        seq = 28,
        turnSeq = 1,
        agentTitle = "Fix the import job",
        initialGoal = IMPORT_ASK,
        lastPromptPreview = IMPORT_ASK,
        lastError = "Usage limit reached for this account",
        filesTouched = listOf("src/retry.ts", "src/job.ts"),
        fileDeltas = mapOf(
            "src/retry.ts" to FileLineDelta(added = 22, removed = 4),
            "src/job.ts" to FileLineDelta(added = 6, removed = 11),
        ),
        startedAtMs = now - 31 * MIN,
        statusChangedAtMs = now - 9 * MIN,
        lastEventAtMs = now - 9 * MIN,
        digest = SessionDigest(
            phase = ActivityPhase.ERROR,
            headline = "Quota / rate limit reached",
            goal = IMPORT_ASK,
            stats = SessionDigestStats(reads = 7, edits = 5, commands = 3, filesEdited = 2),
        ),
        activeMs = 22 * MIN,
    )

    private fun docs(now: Long): SessionSnapshot = SessionSnapshot(
        sessionKey = DOCS_KEY,
        agent = AgentKind.GEMINI,
        surface = AgentSurface.CLI,
        projectName = "docs",
        projectRoot = "/Users/demo/code/docs",
        repoRoot = "/Users/demo/code/docs",
        gitBranch = "main",
        status = SessionStatus.IDLE,
        model = "gemini-3-pro",
        seq = 44,
        turnSeq = 1,
        agentTitle = "Rewrite the install guide",
        initialGoal = DOCS_ASK,
        lastPromptPreview = DOCS_ASK,
        lastOutcomePreview = stripOutcomeMarkdownToPlainText(DOCS_MESSAGE),
        lastOutcomeDetail = DOCS_MESSAGE,
        replyRoute = "closed",
        filesTouched = listOf("docs/docker.md", "docs/index.md", "docs/linux.md", "docs/install.md"),
        fileDeltas = mapOf(
            "docs/install.md" to FileLineDelta(added = 104, removed = 9),
            "docs/linux.md" to FileLineDelta(added = 49),
            "docs/index.md" to FileLineDelta(added = 3, removed = 2),
            "docs/docker.md" to FileLineDelta(removed = 12),
        ),
        lineTotals = LineTotals(added = 156, removed = 23),
        pullRequest = PullRequestInfo(
            number = 128,
            url = "https://github.com/example/docs/pull/128",
            reviewState = "pending",
        ),
        startedAtMs = now - 30 * MIN,
        statusChangedAtMs = now - 12 * MIN,
        lastEventAtMs = now - 12 * MIN,
        lastTurnDurationMs = 18 * MIN,
        digest = SessionDigest(
            phase = ActivityPhase.IDLE,
            headline = "Ready \u00b7 4 files updated",
            goal = DOCS_ASK,
            stats = SessionDigestStats(reads = 12, edits = 9, commands = 2, filesEdited = 4),
        ),
        activeMs = 18 * MIN,
    )

    private fun sync(now: Long): SessionSnapshot = SessionSnapshot(
        sessionKey = SYNC_KEY,
        agent = AgentKind.CODEX,
        surface = AgentSurface.CLI,
        projectName = "mobile-core",
        projectRoot = "/Users/demo/code/mobile-core",
        repoRoot = "/Users/demo/code/mobile-core",
        gitBranch = "sync-queue",
        status = SessionStatus.RUNNING,
        model = "gpt-5.2-codex",
        seq = 63,
        turnSeq = 3,
        agentTitle = "Move sync to a queue",
        initialGoal = SYNC_ASK,
        lastPromptPreview = SYNC_ASK,
        planSteps = listOf(
            RunNode("sync-1", "Read the sync service", "done"),
            RunNode("sync-2", "Add the queue table", "done"),
            RunNode("sync-3", "Move writes to the queue", "done"),
            RunNode("sync-4", "Running the integration tests", "active"),
            RunNode("sync-5", "Remove the old lock", "pending"),
        ),
        activeTools = listOf(
            ActiveTool(name = "shell", targetSummary = "./gradlew integrationTest", startedAtMs = now - 2 * MIN),
        ),
        filesTouched = listOf("core/db/Schema.sq", "core/sync/SyncService.kt", "core/sync/Queue.kt"),
        fileDeltas = mapOf(
            "core/sync/Queue.kt" to FileLineDelta(added = 88),
            "core/sync/SyncService.kt" to FileLineDelta(added = 31, removed = 46),
            "core/db/Schema.sq" to FileLineDelta(added = 9),
        ),
        lineTotals = LineTotals(added = 128, removed = 46),
        startedAtMs = now - 95 * MIN,
        statusChangedAtMs = now - 22 * MIN,
        lastEventAtMs = now - 20_000L,
        digest = SessionDigest(
            phase = ActivityPhase.BUILDING_TESTING,
            headline = "Running test suite",
            goal = SYNC_ASK,
            stats = SessionDigestStats(reads = 18, edits = 11, commands = 7, filesEdited = 3),
        ),
        usage = SessionUsage(contextTokens = 228_000L, contextWindowTokens = 400_000L, contextUsedPct = 57),
        quotaObserved = true,
        activeMs = 48 * MIN,
        approvalPosture = ApprovalPosture(posture = "gated", label = "Approvals on"),
        activeAllowRules = listOf(
            ActiveAllowRuleInfo(
                toolKind = "edit",
                pattern = "Edit core/sync/*",
                expiresAtMs = now + 18 * MIN,
                createdBy = "demo",
            ),
        ),
    )

    private fun evals(now: Long): SessionSnapshot = SessionSnapshot(
        sessionKey = EVALS_KEY,
        agent = AgentKind.CLAUDE,
        surface = AgentSurface.CLI,
        projectName = "evals",
        projectRoot = "/Users/demo/code/evals",
        repoRoot = "/Users/demo/code/evals",
        gitBranch = "main",
        status = SessionStatus.RUNNING,
        model = "claude-opus-4-6",
        seq = 52,
        turnSeq = 1,
        agentTitle = "Nightly evals",
        initialGoal = EVALS_ASK,
        lastPromptPreview = EVALS_ASK,
        activeSubagents = listOf(
            ActiveSubagent(
                id = "demo:sub-search",
                label = "Search quality",
                startedAtMs = now - 21 * MIN,
                status = SubagentStatus.RUNNING,
                activity = "Case 41 of 60",
                updatedAtMs = now - 6_000L,
            ),
            ActiveSubagent(
                id = "demo:sub-summary",
                label = "Summaries",
                startedAtMs = now - 21 * MIN,
                status = SubagentStatus.RUNNING,
                activity = "Case 18 of 40",
                updatedAtMs = now - 4_000L,
            ),
            ActiveSubagent(
                id = "demo:sub-latency",
                label = "Latency",
                startedAtMs = now - 20 * MIN,
                status = SubagentStatus.RUNNING,
                activity = "Warming up",
                updatedAtMs = now - 9_000L,
            ),
        ),
        filesTouched = listOf(REPORT_FILE),
        fileDeltas = mapOf(REPORT_FILE to FileLineDelta(added = 64)),
        startedAtMs = now - 41 * MIN,
        statusChangedAtMs = now - 41 * MIN,
        lastEventAtMs = now - 4_000L,
        digest = SessionDigest(
            phase = ActivityPhase.DELEGATING,
            headline = "Running 3 subagents",
            goal = EVALS_ASK,
            stats = SessionDigestStats(reads = 8, edits = 1, commands = 4, filesEdited = 1),
        ),
        usage = SessionUsage(contextTokens = 126_000L, contextWindowTokens = 200_000L, contextUsedPct = 63),
        quotaObserved = true,
        activeMs = 41 * MIN,
        approvalPosture = ApprovalPosture(posture = "gated", label = "Approvals on"),
    )

    private fun quotas(now: Long): List<AgentQuota> = listOf(
        AgentQuota(
            agent = AgentKind.CLAUDE,
            windows = listOf(
                QuotaWindow(label = "5h", remainingPct = 24, resetsAtMs = now + (2 * 60 + 14) * MIN),
                QuotaWindow(label = "7d", remainingPct = 58, resetsAtMs = now + (4 * 24 + 6) * 60 * MIN),
            ),
            updatedAtMs = now - 15_000L,
        ),
        AgentQuota(
            agent = AgentKind.CODEX,
            windows = listOf(
                QuotaWindow(label = "5h", remainingPct = 82, resetsAtMs = now + (3 * 60 + 49) * MIN),
                QuotaWindow(label = "7d", remainingPct = 71, resetsAtMs = now + (2 * 24 + 8) * 60 * MIN),
            ),
            updatedAtMs = now - 30_000L,
        ),
    )

    private val FLIGHT_LOG = DailyFlightLog(
        todayMissions = 5,
        todayActiveMs = (2 * 60 + 14) * MIN,
        todayEdits = 18,
        todayCommands = 42,
        todayRepos = 3,
        last7Days = listOf(
            DailyFlightDay("Mon", 3),
            DailyFlightDay("Tue", 2),
            DailyFlightDay("Wed", 6),
            DailyFlightDay("Thu", 4),
            DailyFlightDay("Fri", 7),
            DailyFlightDay("Sat", 1),
            DailyFlightDay("Sun", 5),
        ),
    )

    // region What the demo agents do next

    /** Opening a request restarts its window, so nobody meets an already expired demo. */
    internal fun withFreshGate(session: SessionSnapshot, now: Long): SessionSnapshot {
        val waiting = session.waiting ?: return session
        val gate = waiting.gate ?: return session
        if (gate.expiresAtMs >= now + GATE_WINDOW_MS) return session
        return session.copy(
            waiting = waiting.copy(
                gate = gate.copy(expiresAtMs = now + GATE_WINDOW_MS, maxExpiresAtMs = now + GATE_MAX_MS),
            ),
        )
    }

    internal fun afterDecision(
        session: SessionSnapshot,
        decision: GateDecision,
        hasReason: Boolean,
        rememberForSession: Boolean,
        now: Long,
    ): SessionSnapshot {
        val waiting = session.waiting ?: return session
        val gate = waiting.gate ?: return session
        return when (decision) {
            GateDecision.ALLOW -> {
                val isEdit = gate.kind == GatePromptKind.FILE_EDIT
                val editedPath = gate.targetPath?.takeIf { isEdit }
                val rule = gate.sessionRuleSuggestion?.takeIf { rememberForSession }?.let {
                    ActiveAllowRuleInfo(
                        toolKind = if (isEdit) "edit" else "shell",
                        pattern = it,
                        expiresAtMs = now + 30 * MIN,
                        createdBy = "demo",
                    )
                }
                running(
                    session,
                    headline = when (gate.gateId) {
                        LOGIN_PUSH_GATE_ID -> "Pushing branch"
                        EXPORT_GATE_ID -> "Writing the export"
                        else -> "Editing $LOGIN_FILE"
                    },
                    now = now,
                ).copy(
                    filesTouched = (session.filesTouched + listOfNotNull(editedPath)).distinct(),
                    fileDeltas = if (editedPath == null) {
                        session.fileDeltas
                    } else {
                        session.fileDeltas + (
                            editedPath to FileLineDelta(added = gate.linesAdded ?: 0, removed = gate.linesRemoved ?: 0)
                            )
                    },
                    activeAllowRules = session.activeAllowRules + listOfNotNull(rule),
                )
            }

            // An agent goes on after a "no"; it does not stop.
            GateDecision.DENY -> running(
                session,
                headline = if (hasReason) "Trying another way" else "Thinking on task",
                now = now,
            )

            // The request itself stays: the agent now asks for it in its own terminal.
            GateDecision.DEFER_LOCAL -> session.copy(waiting = waiting.copy(gate = null))
        }
    }

    internal fun running(session: SessionSnapshot, headline: String, now: Long): SessionSnapshot = session.copy(
        status = SessionStatus.RUNNING,
        waiting = null,
        lastTurnDurationMs = null,
        replyRoute = null,
        keptOpen = false,
        statusChangedAtMs = now,
        lastEventAtMs = now,
        digest = session.digest?.copy(phase = ActivityPhase.EDITING, headline = headline),
    )

    /** After the edit is allowed, the login session asks for the one risky thing in the demo. */
    internal fun askForPush(session: SessionSnapshot, now: Long): SessionSnapshot = session.copy(
        status = SessionStatus.WAITING_INPUT,
        waiting = WaitingState(
            reason = WaitReason.PERMISSION,
            toolName = "Bash",
            targetSummary = LOGIN_PUSH_COMMAND,
            sinceMs = now,
            gate = PendingGateInfo(
                gateId = LOGIN_PUSH_GATE_ID,
                payloadDigest = "demo-digest-login-push",
                toolName = "Bash",
                commandPreview = LOGIN_PUSH_COMMAND,
                expiresAtMs = now + GATE_WINDOW_MS,
                maxExpiresAtMs = now + GATE_MAX_MS,
                remoteAllowed = true,
                kind = GatePromptKind.COMMAND,
                riskLevel = GateRiskLevel.HIGH,
                riskReasons = listOf("Pushes 3 commits to the remote"),
            ),
        ),
        statusChangedAtMs = now,
        lastEventAtMs = now,
        digest = session.digest?.copy(
            phase = ActivityPhase.WAITING_APPROVAL,
            headline = "Needs approval \u00b7 $LOGIN_PUSH_COMMAND",
        ),
    )

    internal fun afterPush(session: SessionSnapshot, now: Long): SessionSnapshot = session.copy(
        status = SessionStatus.IDLE,
        waiting = null,
        statusChangedAtMs = now,
        lastEventAtMs = now,
        lastTurnDurationMs = (now - session.startedAtMs).coerceAtLeast(0L),
        lastOutcomePreview = stripOutcomeMarkdownToPlainText(LOGIN_MESSAGE),
        lastOutcomeDetail = LOGIN_MESSAGE,
        replyRoute = "open",
        digest = session.digest?.copy(phase = ActivityPhase.IDLE, headline = "Ready \u00b7 1 file updated"),
    )

    internal fun afterReply(session: SessionSnapshot, text: String, now: Long): SessionSnapshot =
        running(session, headline = "Reading your reply", now = now).copy(
            turnSeq = session.turnSeq + 1,
            lastPromptPreview = text,
            lastOutcomePreview = null,
            lastOutcomeDetail = null,
        )

    // endregion

    fun rebuildState(
        sessions: Map<String, SessionSnapshot>,
        quotas: List<AgentQuota> = emptyList(),
        flightLog: DailyFlightLog = DailyFlightLog(),
    ): MissionControlUiState {
        val list = sessions.values.toList()
        val summary = MissionSummary(
            running = list.count { it.status == SessionStatus.RUNNING },
            waiting = list.count { it.status == SessionStatus.WAITING_INPUT },
            error = list.count { it.status == SessionStatus.ERROR },
            idle = list.count { it.status == SessionStatus.IDLE },
            stale = list.count { it.status == SessionStatus.STALE },
            ended = list.count { it.status == SessionStatus.ENDED },
            total = list.size,
        )
        val attention = list
            .filter { it.status.isAttentionRequired }
            .map { s ->
                AttentionItem(
                    sessionKey = s.sessionKey,
                    agent = s.harnessDisplayName,
                    projectName = s.displayTitle,
                    status = s.status,
                    headline = s.stageCaptionLine,
                    detail = s.digest?.detail,
                    sinceMs = s.timerAnchorMs,
                    muted = s.muted,
                )
            }
        return MissionControlUiState(
            host = HostInfo(name = HOST_NAME, daemonEpoch = "demo", seq = 32, version = "0.1.0"),
            summary = summary,
            attention = attention,
            sessions = sessions,
            order = list.map { it.sessionKey },
            quotas = quotas,
            flightLog = flightLog,
            isInitialLoaded = true,
        )
    }

    fun buildDetailState(session: SessionSnapshot, now: Long = nowMs()): SessionDetailUiState {
        val milestones = listOf(
            Milestone(
                id = "${session.sessionKey}-m3",
                phase = session.digest?.phase ?: ActivityPhase.BUILDING_TESTING,
                title = session.inboxLine,
                detail = session.digest?.detail,
                count = 1,
                startedAtMs = now - 65_000L,
                endedAtMs = now - 5_000L,
                ok = session.status != SessionStatus.ERROR,
            ),
            Milestone(
                id = "${session.sessionKey}-m2",
                phase = ActivityPhase.EDITING,
                title = when (session.filesTouched.size) {
                    0 -> "Looked at the project"
                    1 -> "Changed 1 file"
                    else -> "Changed ${session.filesTouched.size} files"
                },
                detail = session.filesTouched.take(2).joinToString(", ") { it.substringAfterLast('/') },
                count = session.filesTouched.size.coerceAtLeast(1),
                startedAtMs = now - 240_000L,
                endedAtMs = now - 70_000L,
                ok = true,
            ),
            Milestone(
                id = "${session.sessionKey}-m1",
                phase = ActivityPhase.EXPLORING,
                title = "Read the code",
                detail = session.digest?.goal,
                count = 4,
                startedAtMs = now - 420_000L,
                endedAtMs = now - 250_000L,
                ok = true,
            ),
        )
        val events = listOf(
            CanonicalEvent(
                id = 103,
                seq = 103,
                source = if (session.isCustomRun) "run_api" else "hook",
                sessionKey = session.sessionKey,
                agent = session.agent,
                surface = session.surface,
                timestampMs = now - 5_000L,
                kind = buildJsonObject {
                    put("type", "tool_finished")
                    put("tool_name", session.run?.currentNode ?: "run_command")
                    put("target_summary", session.inboxLine)
                    put("ok", session.status != SessionStatus.ERROR)
                },
            ),
            CanonicalEvent(
                id = 102,
                seq = 102,
                source = if (session.isCustomRun) "run_api" else "hook",
                sessionKey = session.sessionKey,
                agent = session.agent,
                surface = session.surface,
                timestampMs = now - 75_000L,
                kind = buildJsonObject {
                    put("type", "tool_finished")
                    put("tool_name", "Edit")
                    put("target_summary", session.filesTouched.firstOrNull()?.substringAfterLast('/') ?: "README.md")
                    put("ok", true)
                    put("duration_ms", 420L)
                },
            ),
        )
        return SessionDetailUiState(
            surfaceId = "$SESSION_DETAIL_SURFACE_PREFIX${session.sessionKey}",
            session = session,
            events = events,
            milestones = milestones,
        )
    }

    fun previewFor(path: String, mode: String = "auto"): FilePreviewResponse {
        val normalized = path.trim().replace('\\', '/')
        val displayName = normalized.substringAfterLast('/')
        if (normalized == HERO_IMAGE) {
            // As a computer answers an app that did not ask for images.
            return FilePreviewResponse(path = path, displayName = displayName, errorCode = "binary_file")
        }
        val fixture = PREVIEWS[normalized] ?: Preview(
            language = null,
            content = "Sample file for $displayName.\nPair your computer to see your own files here.",
            diff = """
                --- a/$normalized
                +++ b/$normalized
                @@ -1 +1,2 @@
                 Sample file for $displayName.
                +Pair your computer to see your own files here.
            """.trimIndent(),
        )
        val useContent = when (mode) {
            "content" -> true
            "diff" -> false
            else -> fixture.contentFirst
        }
        val body = if (useContent) fixture.content else fixture.diff
        return FilePreviewResponse(
            ok = true,
            path = path,
            displayName = displayName,
            fileClass = classifyTouchedPath(path).fileClass.wireName,
            activeMode = if (useContent) "content" else "diff",
            availableModes = if (fixture.contentFirst) listOf("content", "diff") else listOf("diff", "content"),
            language = if (useContent) fixture.language else "diff",
            content = body,
            truncated = false,
            originalBytes = body.encodeToByteArray().size.toLong(),
        )
    }

    /** The one image of the demo, or null when [path] is another file. */
    fun imagePreviewFor(path: String): FilePreviewResult? {
        if (path.trim() != HERO_IMAGE) return null
        val bytes = Base64Url.decode(HERO_PNG) ?: return null
        val (width, height) = imageSize(bytes) ?: return null
        return FilePreviewResult(
            FilePreviewResponse(
                ok = true,
                path = path,
                displayName = HERO_IMAGE.substringAfterLast('/'),
                fileClass = classifyTouchedPath(path).fileClass.wireName,
                activeMode = "content",
                availableModes = listOf("content"),
                originalBytes = bytes.size.toLong(),
            ),
            PreviewImage("image/png", bytes, width, height),
        )
    }

    private class Preview(
        val language: String?,
        val content: String,
        val diff: String,
        val contentFirst: Boolean = false,
    )

    private const val HERO_IMAGE = "public/hero.png"
    /** A small drawn landscape, 480 by 270, made for this demo. */
    private const val HERO_PNG =
        "iVBORw0KGgoAAAANSUhEUgAAAeAAAAEOBAMAAACjtNlUAAAAFVBMVEXo7PDW3ub358SqusiAlKZYbID6-vozfqMxAAAD90lEQVR42u3YTW7bMB" +
        "CG4UEX3svqAZLcQGAvUNi5QbTPyvc_QtGihetYPxQ5fxx-79qw-GDGsmwihBBCCCGEEEIIIYQQQgghhBBCCCGEEEIIIYRQcafb1_rShjbfNvrs" +
        "Z7pRp3zb7bOr-YaYcQ4yjvhWUEezbRtcyGUGv_3txeUys4O_vd3rzSssLvd-SnlFxQ7nKyo-ORjvgldO7OL7aMErdq8-Ofj2XRqw2IhP9g8ay1" +
        "4psQPwildqqa1uVLsDFltqY68-mGy9qxst-FBt6l0fsPHTh9S1N7ySv5vs_rAzAm8utuSfdVsbLf47cXHOwpe0BRu06VX48wNg040OuNPdgXe8" +
        "8XYa4ODgvY9wuA8xwAADDDDAAAMMMMAAAwwwwAD3CMZfPABTZx9iAjj2Tr8AHHynCeDYO_0CcPCdJuprxEUDHtx3XgWXvBvADlvzvkYFnxkH3A" +
        "R4RTzEBQ9sC90K-Mw24EbAC-IhNvhJPEQHfxEP8cEP4qEH8P1e_Tp0AmYJYIABBhhggJ8b01JBwWmzYOAxZTRFAWdphc3kZZO1zORvuLJk8suV" +
        "uYWRa64AmZxz2cnknstMpga4rGRqgst4xxYEJ-Ym3-AkkGPwmGTyCk5iTR7BSTR34DFJ5wucFJr8gMekkxdwUmvyAE6qmYPHpJ0tOBk02YHHZJ" +
        "MVOJk1WYCTaergMVmnC04OmvTAyUlK4DH5SQHsiZu_19T8Nh8kUxhuJpkCcbPIFIqbQaZg3F0yNX1nLiBTQO7m9zKF1G6MmfK-va5PXfxKnw_7" +
        "83_w7nPZ9-talxaw_3oAr2_AdadLG9q7mbbe4Mc1JyfazMNS7Ts4GXP2Wan6HTyQD5yUOLjG5EPnpLpldkA-eEri4hrdvg4flhi22Y5cMBvi5G" +
        "rvdckBiWmbDYZcdljiHK8muXQ2xDtetb0uPhvxcxWGXHFY4t1mnSHXHIwExis85LrDksR4RYdceSqSGa_YkKsPS-kq2MXZeH-Dr7L5Gq8CmHPI" +
        "LOcRB7ORmU6jAGbZa7Y7qwq4fsh8R9EBVw6Z84tTC1xB5n1O0AMX7jX3Y5EiuIjMfgZV8GGywAmUwUfIMs_46uDc25fUTxoLcMaY5S5tA942i1" +
        "7XDLyCFr-mKdgigAEGGGCAARZtzikCeC7oo03wXFFj4Pe5NurI2hB45ot6wvoHz_xRT1i_4Fkuino3bgMsjP0DfnjQjLrHX8H26FkteniyjrrH" +
        "K2ADtC52CayI1seugRU-07NZtP1zOcxg88Dso57to7yXfTQ-18PgCrYbagH4ENwZtArccgADDDDAAAMMMMAAAwwwwAADDDDAAAMMMMAAAwwwwA" +
        "ADDDDAAAMMMMAN9gtT85uxnPbTIQAAAABJRU5ErkJggg"

    private const val LOGIN_FILE = "src/routes/login.ts"
    private const val REPORT_FILE = "reports/nightly.html"
    private const val LOGIN_PUSH_COMMAND = "git push origin feat/rate-limit"

    private const val LOGIN_ASK = "Add rate limiting to the login route. Five tries a minute per IP."
    private const val EXPORT_ASK = "Let people export any report as CSV."
    private const val LANDING_ASK = "Make the landing page images smaller without a visible difference."
    private const val IMPORT_ASK = "The nightly import fails on the first timeout. Make it retry."
    private const val DOCS_ASK =
        "Rewrite the install guide. Homebrew first, then Linux. Drop anything that no longer works."
    private const val SYNC_ASK = "Move sync writes to a queue so the UI thread never waits on the network."
    private const val EVALS_ASK = "Run the nightly evals and write the report."

    private val LOGIN_DIFF = """
        - const user = await signIn(req.body)
        + const hit = await limiter.take(req.ip)
        + if (!hit.ok) return tooMany(res, hit)
        + const user = await signIn(req.body)
    """.trimIndent()

    private val LOGIN_MESSAGE = """
        The login route now allows **five tries a minute per IP** and answers with `429` after that.

        The change is on `feat/rate-limit`.
    """.trimIndent()

    private val DOCS_MESSAGE = """
        The install guide now starts with **Homebrew** and has its own Linux section. I removed the Docker steps because the image no longer exists.

        Two links on the old page still point to it:

        - `README.md`
        - `docs/faq.md`
    """.trimIndent()

    private val PREVIEWS: Map<String, Preview> = mapOf(
        LOGIN_FILE to Preview(
            language = "typescript",
            content = """
                import { limiter, tooMany } from "../limiter"
                import { signIn } from "../auth"

                export async function login(req, res) {
                  const hit = await limiter.take(req.ip)
                  if (!hit.ok) return tooMany(res, hit)
                  const user = await signIn(req.body)
                  return res.json({ user })
                }
            """.trimIndent(),
            diff = """
                --- a/src/routes/login.ts
                +++ b/src/routes/login.ts
                @@ -4,4 +4,6 @@
                 export async function login(req, res) {
                -  const user = await signIn(req.body)
                +  const hit = await limiter.take(req.ip)
                +  if (!hit.ok) return tooMany(res, hit)
                +  const user = await signIn(req.body)
                   return res.json({ user })
                 }
            """.trimIndent(),
        ),
        "docs/install.md" to Preview(
            language = "markdown",
            contentFirst = true,
            content = """
                # Install

                ## Homebrew

                ```bash
                brew install example
                example --version
                ```

                ## Linux

                See [Install on Linux](linux.md) for packages and the systemd unit.

                | System | Command |
                | --- | --- |
                | Debian, Ubuntu | `apt install example` |
                | Fedora | `dnf install example` |
            """.trimIndent(),
            diff = """
                --- a/docs/install.md
                +++ b/docs/install.md
                @@ -1,5 +1,8 @@
                 # Install

                -## Docker
                +## Homebrew

                -docker pull example/example
                +brew install example
                +example --version
                +
                +## Linux
            """.trimIndent(),
        ),
        "core/sync/Queue.kt" to Preview(
            language = "kotlin",
            content = """
                class Queue(private val db: Database) {
                    fun add(change: Change) = db.queue.insert(change)

                    suspend fun drain(send: suspend (Change) -> Unit) {
                        for (change in db.queue.pending()) {
                            send(change)
                            db.queue.remove(change.id)
                        }
                    }
                }
            """.trimIndent(),
            diff = """
                --- /dev/null
                +++ b/core/sync/Queue.kt
                @@ -0,0 +1,3 @@
                +class Queue(private val db: Database) {
                +    fun add(change: Change) = db.queue.insert(change)
                +}
            """.trimIndent(),
        ),
        REPORT_FILE to Preview(
            language = "html",
            contentFirst = true,
            content = """
                <!DOCTYPE html>
                <html lang="en">
                <head>
                  <meta charset="utf-8" />
                  <meta name="viewport" content="width=device-width, initial-scale=1" />
                  <title>Nightly evals</title>
                  <style>
                    :root { color-scheme: light dark; }
                    body { margin: 0; padding: 20px; font: 16px/1.5 -apple-system, system-ui, sans-serif; }
                    table { width: 100%; border-collapse: collapse; }
                    th, td { padding: 8px 0; text-align: left; border-bottom: 1px solid rgba(128, 128, 128, 0.3); }
                    td:last-child, th:last-child { text-align: right; }
                  </style>
                </head>
                <body>
                  <h1>Nightly evals</h1>
                  <table>
                    <tr><th>Suite</th><th>Passed</th></tr>
                    <tr><td>Search quality</td><td>39 of 41</td></tr>
                    <tr><td>Summaries</td><td>18 of 18</td></tr>
                    <tr><td>Latency</td><td>not started</td></tr>
                  </table>
                </body>
                </html>
            """.trimIndent(),
            diff = """
                --- a/reports/nightly.html
                +++ b/reports/nightly.html
                @@ -20,2 +20,2 @@
                -    <tr><td>Search quality</td><td>12 of 12</td></tr>
                +    <tr><td>Search quality</td><td>39 of 41</td></tr>
                     <tr><td>Summaries</td><td>18 of 18</td></tr>
            """.trimIndent(),
        ),
    )
}
