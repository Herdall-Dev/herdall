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
import dev.herdall.shared.model.FilePreviewResponse
import dev.herdall.shared.model.GateFallbackInfo
import dev.herdall.shared.model.HostInfo
import dev.herdall.shared.model.LineTotals
import dev.herdall.shared.model.Milestone
import dev.herdall.shared.model.MissionSummary
import dev.herdall.shared.model.PendingGateInfo
import dev.herdall.shared.model.PullRequestInfo
import dev.herdall.shared.model.PulseOutcome
import dev.herdall.shared.model.QuotaAutoResumeInfo
import dev.herdall.shared.model.QuotaWindow
import dev.herdall.shared.model.RunKind
import dev.herdall.shared.model.RunMetadata
import dev.herdall.shared.model.RunNode
import dev.herdall.shared.model.SPEND_QUOTA_WINDOW_LABEL
import dev.herdall.shared.model.SessionDigest
import dev.herdall.shared.model.SessionDigestStats
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.SessionUsage
import dev.herdall.shared.model.SubagentStatus
import dev.herdall.shared.model.WaitReason
import dev.herdall.shared.model.WaitingState
import dev.herdall.shared.model.classifyTouchedPath
import kotlinx.datetime.Clock
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/**
 * Local interactive showcase dataset so first-time users (and App Store / Play Store reviewers)
 * can experience long-running autonomous loops, graph harnesses, IDE agents, webhooks,
 * Flight-Board overview, and Alerts before pairing a Mac.
 */
object DemoMissionData {
    fun nowMs(): Long = Clock.System.now().toEpochMilliseconds()

    fun buildInitialMissionState(now: Long = nowMs()): MissionControlUiState {
        val ralphLoop = SessionSnapshot(
            sessionKey = "demo:ralph",
            agent = AgentKind.CUSTOM,
            surface = AgentSurface.CLI,
            projectName = "Nightly Test Fixer",
            gitBranch = "autofix/nightly",
            status = SessionStatus.RUNNING,
            seq = 32,
            turnSeq = 14,
            filesTouched = listOf(
                "src/webhooks/retry.rs",
                "src/auth/token.rs",
                "tests/webhook_integration.rs",
            ),
            startedAtMs = now - (3 * 60 + 42) * 60_000L,
            statusChangedAtMs = now - 14 * 60_000L,
            lastEventAtMs = now - 8_000L,
            pinned = true,
            activeAllowRules = listOf(
                ActiveAllowRuleInfo(
                    toolKind = "shell",
                    pattern = "cargo test*",
                    expiresAtMs = now + 22 * 60_000L,
                    createdBy = "demo",
                ),
            ),
            digest = SessionDigest(
                phase = ActivityPhase.BUILDING_TESTING,
                headline = "Fixed flaky webhook retry · iter 14",
                goal = "Resolve all 20 flaky integration specs overnight",
                detail = "Iteration 14/20 · 94% pass",
                stats = SessionDigestStats(reads = 28, edits = 14, commands = 19, filesEdited = 9),
            ),
            run = RunMetadata(
                kind = RunKind.LOOP,
                title = "Nightly Test Fixer",
                harness = "Ralph Loop",
                badge = "RL",
                accent = "emerald",
                progressPct = 70,
                iterationCurrent = 14,
                iterationTotal = 20,
                nodes = listOf(
                    RunNode("scan", "Scan", "done"),
                    RunNode("patch", "Patch", "done"),
                    RunNode("verify", "Verify", "active"),
                    RunNode("pr", "PR", "pending"),
                ),
                currentNode = "Verify",
                pulse = "Fixed flaky webhook retry · 0 regressions",
                heartbeatTtlSec = 1800,
                metrics = linkedMapOf("cost" to "$1.84", "pass" to "94%"),
                rhythm = listOf(
                    PulseOutcome.OK,
                    PulseOutcome.OK,
                    PulseOutcome.OK,
                    PulseOutcome.WARN,
                    PulseOutcome.OK,
                    PulseOutcome.OK,
                    PulseOutcome.OK,
                    PulseOutcome.OK,
                    PulseOutcome.WARN,
                    PulseOutcome.OK,
                    PulseOutcome.OK,
                    PulseOutcome.OK,
                ),
            ),
            usage = SessionUsage(
                contextTokens = 122_000L,
                contextWindowTokens = 200_000L,
                contextUsedPct = 61,
                costUsdMicros = 1_840_000L,
            ),
            approvalPosture = ApprovalPosture(posture = "ungated", label = "Approvals off"),
        )

        val langGraph = SessionSnapshot(
            sessionKey = "demo:langgraph",
            agent = AgentKind.CLAUDE,
            surface = AgentSurface.CLI,
            projectName = "Billing Migration",
            gitBranch = "feat/billing-v3",
            status = SessionStatus.WAITING_INPUT,
            model = "claude-sonnet-4-6",
            seq = 24,
            turnSeq = 5,
            waiting = WaitingState(
                reason = WaitReason.PERMISSION,
                messagePreview = "Approve Bash command in Billing Migration?",
                toolName = "Bash",
                targetSummary = "cargo test --workspace",
                sinceMs = now - 25_000L,
                gate = PendingGateInfo(
                    gateId = "demo:gate-1",
                    payloadDigest = "demo-digest-v1",
                    toolName = "Bash",
                    commandPreview = "cargo test --workspace -- --nocapture",
                    expiresAtMs = now + 180_000L,
                    remoteAllowed = true,
                    maxExpiresAtMs = now + 540_000L,
                ),
            ),
            filesTouched = listOf(
                "migrations/2026_billing_v3.sql",
                "services/billing/stripe_sync.py",
            ),
            startedAtMs = now - (1 * 60 + 28) * 60_000L,
            statusChangedAtMs = now - 25_000L,
            lastEventAtMs = now - 25_000L,
            digest = SessionDigest(
                phase = ActivityPhase.WAITING_APPROVAL,
                headline = "Approve Bash command",
                goal = "Zero-downtime Stripe billing v3 migration",
                detail = "Awaiting tool permission · Turn 5",
                stats = SessionDigestStats(reads = 14, edits = 11, commands = 6, filesEdited = 11),
            ),
            usage = SessionUsage(
                contextTokens = 114_000L,
                contextWindowTokens = 200_000L,
                contextUsedPct = 57,
                costUsdMicros = 890_000L,
            ),
            quotaObserved = true,
            rhythm = listOf(
                PulseOutcome.OK,
                PulseOutcome.OK,
                PulseOutcome.OK,
                PulseOutcome.OK,
                PulseOutcome.WARN,
            ),
            activeMs = 12 * 60_000L,
            approvalPosture = ApprovalPosture(posture = "gated", label = "Approvals on"),
        )

        // A Claude session that auto-resumed after its usage limit, then asked for a Bash
        // approval that timed out on the phone and now waits at the computer.
        val gateway = SessionSnapshot(
            sessionKey = "demo:gateway",
            agent = AgentKind.CLAUDE,
            surface = AgentSurface.CLI,
            projectName = "API Gateway",
            projectRoot = "/Users/demo/code/api-gateway",
            gitBranch = "feat/rate-limits",
            status = SessionStatus.WAITING_INPUT,
            model = "claude-opus-4-6",
            seq = 41,
            turnSeq = 9,
            waiting = WaitingState(
                reason = WaitReason.PERMISSION,
                messagePreview = "Approve Bash command in API Gateway?",
                toolName = "Bash",
                targetSummary = "cargo bench -p limits",
                sinceMs = now - 4 * 60_000L,
            ),
            filesTouched = listOf("src/limits/token_bucket.rs", "src/limits/mod.rs"),
            startedAtMs = now - (2 * 60 + 5) * 60_000L,
            statusChangedAtMs = now - 4 * 60_000L,
            lastEventAtMs = now - 60_000L,
            digest = SessionDigest(
                phase = ActivityPhase.WAITING_APPROVAL,
                headline = "Approve Bash command on the computer",
                goal = "Per-tenant token bucket rate limits",
                detail = "Resumed after the usage limit · Turn 9",
                stats = SessionDigestStats(reads = 21, edits = 7, commands = 5, filesEdited = 2),
            ),
            usage = SessionUsage(
                contextTokens = 96_000L,
                contextWindowTokens = 200_000L,
                contextUsedPct = 48,
                costUsdMicros = 1_210_000L,
            ),
            quotaObserved = true,
            rhythm = listOf(PulseOutcome.OK, PulseOutcome.WARN, PulseOutcome.OK, PulseOutcome.OK),
            activeMs = 21 * 60_000L,
            lastGateFallback = GateFallbackInfo(
                gateId = "demo:gate-0",
                reason = "timeout",
                atMs = now - 60_000L,
            ),
            approvalPosture = ApprovalPosture(posture = "edits_auto", label = "Edits auto-approved"),
            quotaAutoResume = QuotaAutoResumeInfo(
                state = "fired",
                message = "Usage limit reset. Resuming your session.",
                atMs = now - 12 * 60_000L,
            ),
            agentTitle = "Per-tenant rate limits",
            pullRequest = PullRequestInfo(
                number = 1234,
                url = "https://github.com/acme/api-gateway/pull/1234",
                reviewState = "approved",
            ),
            lineTotals = LineTotals(added = 156, removed = 23),
            repoRoot = "/Users/demo/code/api-gateway",
        )

        val herdall = SessionSnapshot(
            sessionKey = "demo:herdall",
            agent = AgentKind.ANTIGRAVITY,
            surface = AgentSurface.IDE,
            projectName = "herdall",
            gitBranch = "main",
            status = SessionStatus.RUNNING,
            model = "gemini-2.5-pro",
            seq = 18,
            turnSeq = 6,
            planSteps = listOf(
                RunNode("step-1", "Audit protocol schema & plan_steps contract", "done"),
                RunNode("step-2", "Wire Rust engine lifecycle & APNs projection", "done"),
                RunNode("step-3", "Build adaptive InstrumentStepsBlock on iOS & Android", "active"),
                RunNode("step-4", "Sync macOS menu bar popover checklist folding", "pending"),
                RunNode("step-5", "Verify Dynamic Island & Live Update 2/8 chip parity", "pending"),
                RunNode("step-6", "Run unit tests across Rust, KMP, and Swift", "pending"),
                RunNode("step-7", "Check WCAG AA contrast & reduced motion", "pending"),
                RunNode("step-8", "Tag release candidate & publish notes", "pending"),
            ),
            activeSubagents = listOf(
                ActiveSubagent(
                    id = "demo:sub-design",
                    label = "EGM Design Critic",
                    startedAtMs = now - 96_000L,
                    status = SubagentStatus.DONE,
                    activity = "Completed",
                    updatedAtMs = now - 48_000L,
                ),
                ActiveSubagent(
                    id = "demo:sub-zoom",
                    label = "EGM Zoom-Out Architect",
                    startedAtMs = now - 72_000L,
                    status = SubagentStatus.RUNNING,
                    activity = "Reading engine.rs",
                    updatedAtMs = now - 4_000L,
                ),
                ActiveSubagent(
                    id = "demo:sub-details",
                    label = "EGM Codebase Details",
                    startedAtMs = now - 54_000L,
                    status = SubagentStatus.RUNNING,
                    activity = "Running Rust tests",
                    updatedAtMs = now - 2_000L,
                ),
            ),
            filesTouched = listOf(
                "~/.gemini/antigravity-cli/brain/9a7b8c9d-1234-4abc-9def-0123456789ab/release-checklist.md",
                "docs/prototypes/2026-12-10-phase1-instrument-prototype.html",
                "src/file_preview.rs",
                "mobile/androidApp/src/main/java/dev/herdall/android/ui/components/MissionComponents.kt",
                "mobile/iosApp/Herdall/Views/MissionComponents.swift",
                "src/server.rs",
            ),
            startedAtMs = now - 14 * 60_000L,
            statusChangedAtMs = now - 42_000L,
            lastEventAtMs = now - 4_000L,
            digest = SessionDigest(
                phase = ActivityPhase.DELEGATING,
                headline = "Running subagents · 1/3 done",
                goal = "Ship Flight Board & adaptive Hero Stage",
                detail = "3 files edited · 2 subagents active · Turn 6",
                stats = SessionDigestStats(reads = 9, edits = 6, commands = 3, filesEdited = 3),
            ),
            usage = SessionUsage(
                contextTokens = 420_000L,
                contextWindowTokens = 1_000_000L,
                contextUsedPct = 42,
            ),
            rhythm = listOf(
                PulseOutcome.OK,
                PulseOutcome.OK,
                PulseOutcome.OK,
                PulseOutcome.WARN,
                PulseOutcome.OK,
                PulseOutcome.OK,
                PulseOutcome.OK,
            ),
            activeMs = 14 * 60_000L,
        )

        val webhookRun = SessionSnapshot(
            sessionKey = "demo:webhook",
            agent = AgentKind.CUSTOM,
            surface = AgentSurface.CLI,
            projectName = "PR #418 Auto-Fix",
            gitBranch = "pr/418",
            status = SessionStatus.ENDED,
            seq = 12,
            turnSeq = 4,
            filesTouched = listOf("src/api/rate_limit.ts", "tests/rate_limit.spec.ts"),
            startedAtMs = now - 38 * 60_000L,
            statusChangedAtMs = now - 20 * 60_000L,
            lastEventAtMs = now - 20 * 60_000L,
            digest = SessionDigest(
                phase = ActivityPhase.ENDED,
                headline = "All 4 checks green · PR updated",
                goal = "Auto-fix CI lint and flaky timer test on PR #418",
                detail = "Done in 18m · 4/4 stages",
                stats = SessionDigestStats(reads = 4, edits = 2, commands = 4, filesEdited = 2),
            ),
            run = RunMetadata(
                kind = RunKind.WORKFLOW,
                title = "PR #418 Auto-Fix",
                harness = "Webhook",
                badge = "WH",
                accent = "cyan",
                progressPct = 100,
                nodes = listOf(
                    RunNode("fetch", "Fetch", "done"),
                    RunNode("lint", "Lint", "done"),
                    RunNode("fix", "Fix", "done"),
                    RunNode("pr", "PR", "done"),
                ),
                currentNode = "PR",
                pulse = "All 4 checks green · PR updated",
                metrics = linkedMapOf("time" to "18m", "checks" to "4/4"),
                rhythm = listOf(
                    PulseOutcome.OK,
                    PulseOutcome.OK,
                    PulseOutcome.OK,
                    PulseOutcome.OK,
                ),
            ),
        )

        val docsErr = SessionSnapshot(
            sessionKey = "demo:quota",
            agent = AgentKind.CLAUDE,
            surface = AgentSurface.CLI,
            projectName = "docs-bot",
            gitBranch = "docs/v2",
            status = SessionStatus.ERROR,
            seq = 8,
            turnSeq = 2,
            lastError = "Rate limit reached — retry in a moment",
            startedAtMs = now - 55 * 60_000L,
            statusChangedAtMs = now - 31 * 60_000L,
            lastEventAtMs = now - 31 * 60_000L,
            digest = SessionDigest(
                phase = ActivityPhase.ERROR,
                headline = "API rate limit reached",
                goal = "Regenerate OpenAPI reference pages",
                detail = "Paused after 429 response",
                stats = SessionDigestStats(reads = 3, edits = 0, commands = 1, filesEdited = 0),
            ),
            usage = SessionUsage(
                contextTokens = 178_000L,
                contextWindowTokens = 200_000L,
                contextUsedPct = 89,
                costUsdMicros = 2_140_000L,
            ),
            quotaObserved = true,
            rhythm = listOf(PulseOutcome.OK, PulseOutcome.OK, PulseOutcome.ERROR),
            activeMs = 8 * 60_000L,
        )

        val demoQuotas = listOf(
            AgentQuota(
                agent = AgentKind.CLAUDE,
                windows = listOf(
                    QuotaWindow(label = "5h", remainingPct = 76, resetsAtMs = now + (2 * 60 + 14) * 60_000L),
                    QuotaWindow(label = "7d", remainingPct = 58, resetsAtMs = now + (3 * 24 + 6) * 3600_000L),
                    QuotaWindow(
                        label = SPEND_QUOTA_WINDOW_LABEL,
                        remainingPct = 64,
                        resetsAtMs = now + 12L * 24L * 3600_000L,
                        period = "monthly",
                    ),
                ),
                updatedAtMs = now - 15_000L,
            ),
            AgentQuota(
                agent = AgentKind.CODEX,
                windows = listOf(
                    QuotaWindow(label = "5h", remainingPct = 84, resetsAtMs = now + (3 * 60 + 40) * 60_000L),
                    QuotaWindow(label = "7d", remainingPct = 91, resetsAtMs = now + (5 * 24 + 2) * 3600_000L),
                ),
                updatedAtMs = now - 30_000L,
            ),
        )

        val demoFlightLog = DailyFlightLog(
            todayMissions = 5,
            todayActiveMs = (2 * 60 + 14) * 60_000L,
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

        val sessions = linkedMapOf(
            ralphLoop.sessionKey to ralphLoop,
            langGraph.sessionKey to langGraph,
            gateway.sessionKey to gateway,
            herdall.sessionKey to herdall,
            webhookRun.sessionKey to webhookRun,
            docsErr.sessionKey to docsErr,
        )
        return rebuildState(sessions, demoQuotas, demoFlightLog)
    }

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
            host = HostInfo(name = "MacBook Pro (Demo)", daemonEpoch = "demo", seq = 32, version = "0.1.0"),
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
                title = session.stageCaptionLine,
                detail = session.digest?.detail,
                count = 1,
                startedAtMs = now - 65_000L,
                endedAtMs = now - 5_000L,
                ok = session.status != SessionStatus.ERROR,
            ),
            Milestone(
                id = "${session.sessionKey}-m2",
                phase = ActivityPhase.EDITING,
                title = if (session.filesTouched.isEmpty()) "Completed checkpoint" else "Updated ${session.filesTouched.size} files",
                detail = session.filesTouched.take(2).joinToString(", ") { it.substringAfterLast('/') },
                count = session.filesTouched.size.coerceAtLeast(1),
                startedAtMs = now - 240_000L,
                endedAtMs = now - 70_000L,
                ok = true,
            ),
            Milestone(
                id = "${session.sessionKey}-m1",
                phase = ActivityPhase.EXPLORING,
                title = "Initialized ${session.harnessDisplayName}",
                detail = session.digest?.goal ?: "Prepared workspace & plan",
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
                    put("target_summary", session.stageCaptionLine)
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
                    put("target_summary", session.filesTouched.firstOrNull()?.substringAfterLast('/') ?: "main.rs")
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
        val fileClass = classifyTouchedPath(path).fileClass.wireName

        if (normalized.endsWith("/release-checklist.md") || displayName == "release-checklist.md") {
            val md = DEMO_RELEASE_CHECKLIST_MD
            return FilePreviewResponse(
                ok = true,
                path = path,
                displayName = "release-checklist.md",
                fileClass = "artifact",
                activeMode = "content",
                availableModes = listOf("content"),
                language = "markdown",
                content = md,
                truncated = false,
                originalBytes = md.encodeToByteArray().size.toLong(),
            )
        }

        if (normalized.endsWith("2026-12-10-phase1-instrument-prototype.html")) {
            val useDiff = mode == "diff"
            val body = if (useDiff) DEMO_PROTOTYPE_DIFF else DEMO_PROTOTYPE_HTML
            return FilePreviewResponse(
                ok = true,
                path = path,
                displayName = "2026-12-10-phase1-instrument-prototype.html",
                fileClass = "repo",
                activeMode = if (useDiff) "diff" else "content",
                availableModes = listOf("content", "diff"),
                language = if (useDiff) "diff" else "html",
                content = body,
                truncated = false,
                originalBytes = body.encodeToByteArray().size.toLong(),
            )
        }

        if (normalized == "src/file_preview.rs" || normalized.endsWith("/src/file_preview.rs")) {
            val useContent = mode == "content"
            val body = if (useContent) DEMO_FILE_PREVIEW_RS_CONTENT else DEMO_FILE_PREVIEW_RS_DIFF
            return FilePreviewResponse(
                ok = true,
                path = path,
                displayName = "file_preview.rs",
                fileClass = "repo",
                activeMode = if (useContent) "content" else "diff",
                availableModes = listOf("diff", "content"),
                language = if (useContent) "rust" else "diff",
                content = body,
                truncated = false,
                originalBytes = body.encodeToByteArray().size.toLong(),
            )
        }

        val fallbackDiff = """
            --- a/$normalized
            +++ b/$normalized
            @@ -1,4 +1,6 @@
             // Demo preview fixture for $displayName
            +// Touched during active session checkpoint
            +// Pair your Mac to inspect live working-tree diffs and artifacts.
             fn checkpoint() -> bool {
                 true
             }
        """.trimIndent()
        val fallbackContent = """
            // Demo preview fixture for $displayName
            // Touched during active session checkpoint
            // Pair your Mac to inspect live working-tree diffs and artifacts.
            fn checkpoint() -> bool {
                true
            }
        """.trimIndent()
        val useContent = mode == "content"
        val body = if (useContent) fallbackContent else fallbackDiff
        return FilePreviewResponse(
            ok = true,
            path = path,
            displayName = displayName,
            fileClass = fileClass,
            activeMode = if (useContent) "content" else "diff",
            availableModes = listOf("diff", "content"),
            language = if (useContent) null else "diff",
            content = body,
            truncated = false,
            originalBytes = body.encodeToByteArray().size.toLong(),
        )
    }

    private val DEMO_RELEASE_CHECKLIST_MD: String = """
        # Herdall Mobile Release Checklist

        > **Target:** Cross-Agent Mobile UX Polish (`v0.9.4`)
        > **Scope:** Read-only file & artifact preview over pinned LAN TLS and E2EE Relay

        ## Pre-Flight Verification

        - [x] Verify `POST /v1/sessions/:key/file-preview` rejects non-touched paths
        - [x] Confirm `.env`, `*.pem`, and SSH keys return `blocked_sensitive`
        - [x] Validate E2EE Relay chunk budget stays below 32 KiB per frame
        - [ ] Exercise iOS WKWebView & Android WebView with JavaScript OFF by default
        - [ ] Run WCAG AA contrast audit in Light & Dark modes

        ## Preview Mode Matrix

        | Setting | Artifacts (`brain/`, `plans/`) | Repo Diffs & Files | Remote Relay |
        | --- | --- | --- | --- |
        | `off` | Blocked | Blocked | Blocked |
        | `artifacts_only` | Allowed | Blocked | Opt-in |
        | `all_touched` | Allowed | Allowed | Opt-in |

        ## Quick Smoke Command

        ```bash
        cargo test --lib file_preview
        ./mobile/gradlew -p mobile :shared:testDebugUnitTest
        ```
    """.trimIndent()

    private val DEMO_PROTOTYPE_HTML: String = """
        <!DOCTYPE html>
        <html lang="en">
        <head>
          <meta charset="utf-8" />
          <meta name="viewport" content="width=device-width, initial-scale=1" />
          <title>Herdall Phase 1 — Instrument Prototype</title>
          <style>
            :root {
              color-scheme: dark light;
              --bg: #0f1218;
              --card: #171c26;
              --border: #2a3345;
              --text: #edf2ff;
              --muted: #93a1be;
              --accent: #38bdf8;
              --ok: #34d399;
              --warn: #fbbf24;
            }
            @media (prefers-color-scheme: light) {
              :root {
                --bg: #f6f8fc;
                --card: #ffffff;
                --border: #dbe2ef;
                --text: #111827;
                --muted: #52607a;
                --accent: #0284c7;
                --ok: #059669;
                --warn: #d97706;
              }
            }
            * { box-sizing: border-box; }
            body {
              margin: 0;
              padding: 20px;
              font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", "Inter", sans-serif;
              background: var(--bg);
              color: var(--text);
            }
            .card {
              max-width: 460px;
              margin: 0 auto;
              background: var(--card);
              border: 1px solid var(--border);
              border-radius: 16px;
              padding: 18px;
              box-shadow: 0 12px 28px rgba(0, 0, 0, 0.18);
            }
            .eyebrow {
              display: flex;
              justify-content: space-between;
              align-items: center;
              font-size: 12px;
              letter-spacing: 0.06em;
              text-transform: uppercase;
              color: var(--muted);
            }
            .pill {
              display: inline-flex;
              align-items: center;
              gap: 6px;
              padding: 3px 9px;
              border-radius: 999px;
              background: rgba(52, 211, 153, 0.14);
              color: var(--ok);
              font-weight: 600;
            }
            h1 { font-size: 19px; margin: 10px 0 4px; }
            p.sub { margin: 0 0 14px; font-size: 13px; color: var(--muted); }
            .steps { display: grid; grid-template-columns: repeat(4, 1fr); gap: 8px; margin-bottom: 14px; }
            .step {
              padding: 8px 6px;
              border-radius: 10px;
              border: 1px solid var(--border);
              text-align: center;
              font-size: 12px;
              color: var(--muted);
            }
            .step.done { border-color: var(--ok); color: var(--ok); }
            .step.active { border-color: var(--accent); color: var(--accent); font-weight: 600; }
            .facts {
              display: flex;
              justify-content: space-between;
              gap: 8px;
              padding: 10px 12px;
              border-radius: 10px;
              border: 1px solid var(--border);
              font-size: 12px;
              margin-bottom: 14px;
            }
            .facts strong { display: block; font-size: 14px; color: var(--text); }
            button {
              width: 100%;
              border: 1px solid var(--border);
              background: transparent;
              color: var(--text);
              padding: 10px 12px;
              border-radius: 10px;
              font-size: 13px;
              font-weight: 600;
              cursor: pointer;
            }
          </style>
        </head>
        <body>
          <article class="card">
            <div class="eyebrow">
              <span>Antigravity · main</span>
              <span class="pill" id="phase-badge">EDIT · 2/4</span>
            </div>
            <h1>herdall</h1>
            <p class="sub">Ship Flight Board &amp; adaptive Hero Stage</p>
            <div class="steps" id="steps">
              <div class="step done">Read</div>
              <div class="step active">Edit</div>
              <div class="step">Build</div>
              <div class="step">Done</div>
            </div>
            <div class="facts">
              <div><span>Steps</span><strong>2/8</strong></div>
              <div><span>Context</span><strong>42%</strong></div>
              <div><span>Subagents</span><strong>2 live</strong></div>
            </div>
            <button type="button" id="cycle-btn">Advance Stage (JS Interactive Demo)</button>
          </article>
          <script>
            (function () {
              var stages = ["Read", "Edit", "Build", "Done"];
              var idx = 1;
              var btn = document.getElementById("cycle-btn");
              var badge = document.getElementById("phase-badge");
              var nodes = document.querySelectorAll("#steps .step");
              if (!btn || !badge) return;
              btn.addEventListener("click", function () {
                idx = (idx + 1) % stages.length;
                badge.textContent = stages[idx].toUpperCase() + " · " + (idx + 1) + "/4";
                nodes.forEach(function (el, i) {
                  el.className = "step" + (i < idx ? " done" : (i === idx ? " active" : ""));
                });
              });
            })();
          </script>
        </body>
        </html>
    """.trimIndent()

    private val DEMO_PROTOTYPE_DIFF: String = """
        --- a/docs/prototypes/2026-12-10-phase1-instrument-prototype.html
        +++ b/docs/prototypes/2026-12-10-phase1-instrument-prototype.html
        @@ -48,7 +48,8 @@
             <div class="facts">
               <div><span>Steps</span><strong>2/8</strong></div>
               <div><span>Context</span><strong>42%</strong></div>
        -      <div><span>Subagents</span><strong>1 live</strong></div>
        +      <div><span>Subagents</span><strong>2 live</strong></div>
             </div>
        +    <button type="button" id="cycle-btn">Advance Stage (JS Interactive Demo)</button>
           </article>
    """.trimIndent()

    private val DEMO_FILE_PREVIEW_RS_DIFF: String = """
        --- a/src/file_preview.rs
        +++ b/src/file_preview.rs
        @@ -51,9 +51,12 @@
         impl FilePreviewConfig {
             pub fn effective_mode_for(&self, is_remote: bool) -> FilePreviewMode {
                 if is_remote && !self.allow_remote {
                     FilePreviewMode::Off
                 } else {
                     self.mode
                 }
             }
         }
        +
        +pub const MAX_PREVIEW_BYTES: usize = 96 * 1024;
        +pub const MAX_IN_FLIGHT: usize = 2;
    """.trimIndent()

    private val DEMO_FILE_PREVIEW_RS_CONTENT: String = """
        use serde::{Deserialize, Serialize};

        pub const MAX_PREVIEW_BYTES: usize = 96 * 1024;
        pub const MAX_IN_FLIGHT: usize = 2;

        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum FilePreviewMode {
            #[default]
            Off,
            ArtifactsOnly,
            AllTouched,
        }

        #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
        pub struct FilePreviewConfig {
            #[serde(default)]
            pub mode: FilePreviewMode,
            #[serde(default)]
            pub allow_remote: bool,
        }

        impl FilePreviewConfig {
            pub fn effective_mode_for(&self, is_remote: bool) -> FilePreviewMode {
                if is_remote && !self.allow_remote {
                    FilePreviewMode::Off
                } else {
                    self.mode
                }
            }
        }
    """.trimIndent()
}
