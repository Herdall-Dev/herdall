@testable import HerdallMacCore
import XCTest

final class UiPolishModelsTests: XCTestCase {
    func testShortModelNameFormatting() {
        XCTAssertNil(formatShortModelName(nil))
        XCTAssertNil(formatShortModelName("  "))
        XCTAssertEqual(formatShortModelName("anthropic/claude-opus-4-6-20250514"), "Opus 4.6")
        XCTAssertEqual(formatShortModelName("claude-opus-4-20250514-v1:0"), "Opus 4")
        XCTAssertEqual(formatShortModelName("claude-sonnet-4-5-20250929"), "Sonnet 4.5")
        XCTAssertEqual(formatShortModelName("claude-haiku-4-5-20251001"), "Haiku 4.5")
        XCTAssertEqual(formatShortModelName("claude-3-5-sonnet-20241022"), "Sonnet 3.5")
        XCTAssertEqual(formatShortModelName("google/gemini-4-pro-preview"), "Gemini 4")
        XCTAssertEqual(formatShortModelName("gemini-4"), "Gemini 4")
        XCTAssertEqual(formatShortModelName("google/gemini-2.5-pro-exp-03-25"), "Gemini 2.5 Pro")
        XCTAssertEqual(formatShortModelName("gemini-2.5-flash-lite"), "Gemini 2.5 Flash")
        XCTAssertEqual(formatShortModelName("openai/gpt-4o-2024-11-20"), "GPT-4o")
        XCTAssertEqual(formatShortModelName("openai/gpt-5.3-codex"), "GPT-5.3-codex")
        XCTAssertEqual(formatShortModelName("openai/o3-mini-20250131"), "o3-mini")
        XCTAssertEqual(formatShortModelName("o4-mini"), "o4-mini")
        XCTAssertEqual(formatShortModelName("deepseek-r1"), "Deepseek R1")

        let fallback = formatShortModelName("some-super-extraordinarily-long-custom-model-name")
        XCTAssertNotNil(fallback)
        XCTAssertLessThanOrEqual(fallback?.count ?? 99, 18)
    }

    func testClassifyTouchedPathStripsUuidsAndHomePrefix() {
        let ag1 = classifyTouchedPath("/Users/alice/.gemini/antigravity/brain/b6938da0-74e1-49a1-8c9d-1234567890ab/spec.md")
        XCTAssertEqual(ag1.fileClass, .artifact)
        XCTAssertEqual(ag1.badgeLabel, "ARTIFACT")
        XCTAssertEqual(ag1.fileName, "spec.md")
        XCTAssertNil(ag1.directory)

        let ag2 = classifyTouchedPath("/Users/alice/.gemini/antigravity-cli/brain/550e8400/doc.md")
        XCTAssertEqual(ag2.fileClass, .artifact)
        XCTAssertNil(ag2.directory)

        let ag3 = classifyTouchedPath("~/.gemini/antigravity-ide/brain/abc-123/walkthrough.md")
        XCTAssertEqual(ag3.fileClass, .artifact)
        XCTAssertNil(ag3.directory)

        let plan = classifyTouchedPath("/Users/alice/.claude/plans/ux-polish.md")
        XCTAssertEqual(plan.fileClass, .plan)
        XCTAssertEqual(plan.badgeLabel, "PLAN")
        XCTAssertEqual(plan.fileName, "ux-polish.md")
        XCTAssertNil(plan.directory)

        let mem = classifyTouchedPath("/Users/alice/.claude/projects/herdall/memory/MEMORY.md")
        XCTAssertEqual(mem.fileClass, .memory)
        XCTAssertEqual(mem.badgeLabel, "MEMORY")
        XCTAssertEqual(mem.fileName, "MEMORY.md")
        XCTAssertNil(mem.directory)

        let notMem = classifyTouchedPath("/tmp/memory/repo/.claude/projects/x/settings.json")
        XCTAssertEqual(notMem.fileClass, .repo)
        XCTAssertNil(notMem.badgeLabel)

        let absRepo = classifyTouchedPath("/Users/alice/Desktop/Projects/herdall/src/engine.rs")
        XCTAssertEqual(absRepo.fileClass, .repo)
        XCTAssertEqual(absRepo.fileName, "engine.rs")
        XCTAssertEqual(absRepo.directory, "herdall/src")

        let homeDirect = classifyTouchedPath("/Users/alice/notes.md")
        XCTAssertEqual(homeDirect.fileClass, .repo)
        XCTAssertEqual(homeDirect.fileName, "notes.md")
        XCTAssertNil(homeDirect.directory)

        // Non-brain UUID segments must be filtered out of parent directory
        let nonBrainUuidAbs = classifyTouchedPath(
            "/Users/alice/.gemini/antigravity/conversations/b6938da0-74e1-49a1-8c9d-1234567890ab/notes.md"
        )
        XCTAssertEqual(nonBrainUuidAbs.fileClass, .repo)
        XCTAssertEqual(nonBrainUuidAbs.fileName, "notes.md")
        XCTAssertEqual(nonBrainUuidAbs.directory, "antigravity/conversations")
        XCTAssertFalse(nonBrainUuidAbs.directory?.contains("b6938da0") == true)

        let nonBrainUuidRel = classifyTouchedPath("b6938da0-74e1-49a1-8c9d-1234567890ab/research.md")
        XCTAssertEqual(nonBrainUuidRel.fileClass, .repo)
        XCTAssertEqual(nonBrainUuidRel.fileName, "research.md")
        XCTAssertNil(nonBrainUuidRel.directory)
    }

    func testStructuredSubtitleDoneTrailDedupAndEscalatedSubagentDecoding() {
        let store = A2uiStore()
        let ok = store.applyRawJson("""
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "dataModel": {
              "host": { "name": "Mac" },
              "summary": { "running": 0, "waiting": 1, "error": 0, "idle": 0, "stale": 0, "ended": 1, "total": 2 },
              "attention": [],
              "sessions": {
                "grok:ide": {
                  "session_key": "grok:ide",
                  "agent": "grok",
                  "surface": "ide",
                  "project_name": "herdall",
                  "git_branch": "main",
                  "model": "anthropic/claude-opus-4-6-20250514",
                  "status": "waiting_input",
                  "waiting": {
                    "reason": "permission",
                    "tool_name": "Bash",
                    "escalated_from_subagent_id": "sub-9"
                  }
                },
                "claude:done": {
                  "session_key": "claude:done",
                  "agent": "claude",
                  "surface": "cli",
                  "project_name": "herdall",
                  "git_branch": "feat/cross-agent-mobile-ux-polish-telemetry",
                  "status": "ended",
                  "turn_seq": 3,
                  "last_turn_duration_ms": 852000,
                  "last_tool_summary": "Bash → cargo test --all",
                  "last_outcome_preview": "All checks green",
                  "last_outcome_detail": "## Summary\\nAll checks passed.",
                  "files_touched": [
                    "/Users/dev/herdall/src/engine.rs",
                    "/Users/dev/.gemini/antigravity/brain/uuid-123/spec.md"
                  ],
                  "usage": { "cost_usd_micros": 380000 },
                  "digest": {
                    "phase": "ended",
                    "headline": "Completed",
                    "goal": "Polish UI",
                    "stats": { "reads": 0, "edits": 0, "commands": 2, "files_edited": 1 }
                  }
                }
              },
              "order": ["grok:ide", "claude:done"]
            }
          }
        }
        """)
        XCTAssertTrue(ok)

        let cursor = store.missionState.sessions["grok:ide"]!
        XCTAssertEqual(cursor.harnessDisplayName, "Cursor")
        XCTAssertEqual(cursor.stageSubtitleAgent, "Cursor")
        XCTAssertEqual(cursor.stageSubtitleBranch, "main")
        XCTAssertEqual(
            AgentBrandGlyph.resolve(
                agentRaw: cursor.agent.rawValue,
                surfaceRaw: cursor.surface.rawValue,
                harnessName: cursor.harnessDisplayName
            ),
            .cursor
        )
        XCTAssertEqual(cursor.waiting?.escalatedFromSubagentId, "sub-9")
        XCTAssertEqual(AgentKind.grok.displayName, "Grok Build")

        let done = store.missionState.sessions["claude:done"]!
        XCTAssertEqual(done.repoFilesTouchedCount, 1)
        XCTAssertEqual(done.missionReceiptLine, "Finished in 14m · $0.38")
        XCTAssertEqual(done.instrumentFacts.map(\.label), ["Files", "Tools", "Time"])
        XCTAssertEqual(done.instrumentFacts.map(\.value), ["1 edited", "2 calls", "14m"])

        let bareStore = A2uiStore()
        XCTAssertTrue(bareStore.applyRawJson("""
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "dataModel": {
              "host": { "name": "Mac" },
              "summary": { "running": 0, "waiting": 0, "error": 0, "idle": 0, "stale": 0, "ended": 2, "total": 2 },
              "attention": [],
              "sessions": {
                "claude:done-bare": {
                  "session_key": "claude:done-bare",
                  "agent": "claude",
                  "surface": "cli",
                  "project_name": "herdall",
                  "status": "ended",
                  "last_tool_summary": "Bash → grep -rn foo .",
                  "last_outcome_detail": "## Summary\\nDone cleanly.",
                  "last_turn_duration_ms": 95000
                },
                "grok:cli": {
                  "session_key": "grok:cli",
                  "agent": "grok",
                  "surface": "cli",
                  "project_name": "herdall",
                  "status": "ended",
                  "last_tool_summary": "Bash → ls",
                  "last_outcome_detail": "Done."
                }
              },
              "order": ["claude:done-bare", "grok:cli"]
            }
          }
        }
        """))
        let grokCli = bareStore.missionState.sessions["grok:cli"]!
        XCTAssertEqual(grokCli.harnessDisplayName, "Grok Build")
        XCTAssertEqual(
            AgentBrandGlyph.resolve(
                agentRaw: grokCli.agent.rawValue,
                surfaceRaw: grokCli.surface.rawValue,
                harnessName: grokCli.harnessDisplayName
            ),
            .grok
        )
    }

    func testInstrumentFactsParity() {
        let store = A2uiStore()
        XCTAssertTrue(store.applyRawJson("""
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "dataModel": {
              "host": { "name": "Mac" },
              "summary": { "running": 1, "waiting": 0, "error": 0, "idle": 1, "stale": 0, "ended": 2, "total": 4 },
              "attention": [],
              "sessions": {
                "artifact:only": {
                  "session_key": "artifact:only",
                  "agent": "claude",
                  "surface": "cli",
                  "project_name": "herdall",
                  "git_branch": "main",
                  "status": "ended",
                  "turn_seq": 4,
                  "last_turn_duration_ms": 185000,
                  "files_touched": ["/Users/dev/.gemini/antigravity/brain/550e8400/spec.md"],
                  "active_subagents": [
                    { "id": "1", "label": "Audit", "status": "done", "started_at_ms": 1000 },
                    { "id": "2", "label": "Test", "status": "running", "started_at_ms": 2000 }
                  ]
                },
                "custom:node": {
                  "session_key": "custom:node",
                  "agent": "custom",
                  "project_name": "herdall",
                  "git_branch": "main",
                  "status": "running",
                  "run": { "harness": "Eval", "current_node": "Verify" },
                  "files_touched": ["src/a.rs"]
                },
                "done:no-detail": {
                  "session_key": "done:no-detail",
                  "agent": "claude",
                  "project_name": "herdall",
                  "status": "ended",
                  "last_outcome_preview": "All tests passed",
                  "files_touched": ["src/engine.rs"],
                  "digest": { "phase": "ended", "headline": "Done", "goal": "Ship fix" }
                },
                "idle:readonly": {
                  "session_key": "idle:readonly",
                  "agent": "claude",
                  "project_name": "herdall",
                  "status": "idle",
                  "last_outcome_preview": "Found 3 callers",
                  "last_outcome_detail": "## Findings\\nFound 3 callers.",
                  "last_prompt_preview": "Where is foo called?"
                }
              },
              "order": ["artifact:only", "custom:node", "done:no-detail", "idle:readonly"]
            }
          }
        }
        """))

        // Artifact-only file must NOT count as edited; Grid falls through to Time, Subagents, Turn
        let artOnly = store.missionState.sessions["artifact:only"]!
        XCTAssertEqual(artOnly.repoFilesTouchedCount, 0)
        XCTAssertEqual(artOnly.instrumentFacts.map(\.label), ["Time", "Subagents", "Turn"])
        XCTAssertEqual(artOnly.instrumentFacts.map(\.value), ["3m 5s", "1/2 done", "#4"])

        // When run.currentNode occupies subtitle, short gitBranch is allowed in Grid
        let nodeSess = store.missionState.sessions["custom:node"]!
        XCTAssertEqual(nodeSess.stageSubtitleBranch, "Verify")
        XCTAssertTrue(nodeSess.instrumentFacts.contains(where: { $0.label == "Branch" && $0.value == "main" }))

        let roIdle = store.missionState.sessions["idle:readonly"]!
        XCTAssertFalse(roIdle.isCompletedState)
    }

    func testPlanStepsDecodingMetricsHeadlineFactsAndCompactWindow() {
        let store = A2uiStore()
        XCTAssertTrue(store.applyRawJson("""
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "dataModel": {
              "host": { "name": "Mac" },
              "summary": { "running": 6, "waiting": 0, "error": 0, "idle": 0, "stale": 0, "ended": 0, "total": 6 },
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
                "ag:error-steps": {
                  "session_key": "ag:error-steps",
                  "agent": "antigravity",
                  "project_name": "herdall",
                  "status": "running",
                  "plan_steps": [
                    { "id": "1", "label": "S1", "state": "done" },
                    { "id": "2", "label": "S2", "state": "skipped" },
                    { "id": "3", "label": "S3", "state": "error" },
                    { "id": "4", "label": "S4", "state": "active" },
                    { "id": "5", "label": "S5", "state": "active" },
                    { "id": "6", "label": "S6", "state": "pending" }
                  ]
                },
                "ag:utf16": {
                  "session_key": "ag:utf16",
                  "agent": "claude",
                  "project_name": "herdall",
                  "status": "running",
                  "plan_steps": [
                    { "id": "1", "label": "123456789012345678901234567890123456789012345678901234567890123456789012345678", "state": "active" },
                    { "id": "2", "label": "Second", "state": "active" }
                  ]
                },
                "custom:nodes": {
                  "session_key": "custom:nodes",
                  "agent": "custom",
                  "project_name": "loop",
                  "status": "running",
                  "run": {
                    "nodes": [{ "id": "n1", "label": "Build", "state": "active" }],
                    "metrics": { "a_eval": "92%", "b_cost": "$1.20", "c_pass": "98%" }
                  },
                  "plan_steps": [
                    { "id": "s1", "label": "Step 1", "state": "done" }
                  ]
                },
                "claude:legacy": {
                  "session_key": "claude:legacy",
                  "agent": "claude",
                  "surface": "cli",
                  "project_name": "legacy",
                  "status": "running"
                },
                "ag:all-pending": {
                  "session_key": "ag:all-pending",
                  "agent": "antigravity",
                  "project_name": "herdall",
                  "status": "running",
                  "plan_steps": [
                    { "id": "p1", "label": "Step 1", "state": "pending" },
                    { "id": "p2", "label": "Step 2", "state": "pending" },
                    { "id": "p3", "label": "Step 3", "state": "pending" },
                    { "id": "p4", "label": "Step 4", "state": "pending" },
                    { "id": "p5", "label": "Step 5", "state": "pending" },
                    { "id": "p6", "label": "Step 6", "state": "pending" },
                    { "id": "p7", "label": "Step 7", "state": "pending" },
                    { "id": "p8", "label": "Step 8", "state": "pending" },
                    { "id": "p9", "label": "Step 9", "state": "pending" },
                    { "id": "p10", "label": "Step 10", "state": "pending" },
                    { "id": "p11", "label": "Step 11", "state": "pending" },
                    { "id": "p12", "label": "Step 12", "state": "pending" },
                    { "id": "p13", "label": "Step 13", "state": "pending" },
                    { "id": "p14", "label": "Step 14", "state": "pending" },
                    { "id": "p15", "label": "Step 15", "state": "pending" },
                    { "id": "p16", "label": "Step 16", "state": "pending" },
                    { "id": "p17", "label": "Step 17", "state": "pending" },
                    { "id": "p18", "label": "Step 18", "state": "pending" },
                    { "id": "p19", "label": "Step 19", "state": "pending" },
                    { "id": "p20", "label": "Step 20", "state": "pending" }
                  ]
                }
              },
              "order": ["ag:steps", "ag:error-steps", "ag:utf16", "custom:nodes", "claude:legacy", "ag:all-pending"]
            }
          }
        }
        """))

        let sess = store.missionState.sessions["ag:steps"]!
        XCTAssertEqual(sess.planSteps.count, 8)
        XCTAssertEqual(sess.completedStepsCount, 2)
        XCTAssertFalse(sess.hasFailedSteps)
        XCTAssertEqual(sess.activeStepHeadline, "Wire UI block (+1)")
        XCTAssertEqual(sess.instrumentFacts.map(\.label), ["Steps", "Files", "Tools"])
        XCTAssertEqual(sess.instrumentFacts.map(\.value), ["2/8", "1 edited", "7 calls"])
        XCTAssertEqual(sess.compactPlanSteps(limit: 4).map(\.id), ["s2", "s3", "s4", "s5"])
        XCTAssertEqual(sess.compactPlanSteps(limit: 3).map(\.id), ["s2", "s3", "s4"])

        let errSess = store.missionState.sessions["ag:error-steps"]!
        XCTAssertTrue(errSess.hasFailedSteps)
        XCTAssertEqual(errSess.compactPlanSteps(limit: 4).map(\.id), ["2", "3", "4", "5"])
        XCTAssertEqual(errSess.compactPlanSteps(limit: 3).map(\.id), ["3", "4", "5"])

        // 78 + " (+1)" (5) = 83 > 80 UTF-16 code units -> omits suffix
        let utf16Sess = store.missionState.sessions["ag:utf16"]!
        XCTAssertEqual(
            utf16Sess.activeStepHeadline,
            "123456789012345678901234567890123456789012345678901234567890123456789012345678"
        )

        // A custom run keeps its 3 run.metrics
        let customNodes = store.missionState.sessions["custom:nodes"]!
        XCTAssertEqual(customNodes.instrumentFacts.count, 3)
        XCTAssertFalse(customNodes.instrumentFacts.contains(where: { $0.label == "Steps" }))

        // Legacy payload omitting plan_steps defaults cleanly
        let legacy = store.missionState.sessions["claude:legacy"]!
        XCTAssertTrue(legacy.planSteps.isEmpty)
        XCTAssertNil(legacy.activeStepHeadline)

        // An all-pending checklist has no active step headline
        let allPending = store.missionState.sessions["ag:all-pending"]!
        XCTAssertEqual(allPending.planSteps.count, 20)
        XCTAssertEqual(allPending.completedStepsCount, 0)
        XCTAssertNil(allPending.activeStepHeadline)
    }

    func testFilePreviewConfigAndHealthResponseDecoding() throws {
        let cfgJson = """
        {"mode":"artifacts_only","allow_remote":true}
        """.data(using: .utf8)!
        let cfg = try JSONDecoder().decode(FilePreviewConfig.self, from: cfgJson)
        XCTAssertEqual(cfg.mode, "artifacts_only")
        XCTAssertTrue(cfg.allowRemote)

        let emptyCfg = try JSONDecoder().decode(FilePreviewConfig.self, from: "{}".data(using: .utf8)!)
        XCTAssertEqual(emptyCfg.mode, "off")
        XCTAssertFalse(emptyCfg.allowRemote)

        let healthFull = """
        {
          "ok": true,
          "version": "0.1.0",
          "daemon_epoch": "ep-1",
          "uptime_sec": 42,
          "active_sessions": 2,
          "sse_clients": 1,
          "gate_enabled": false,
          "can_approve": false,
          "steering_enabled": false,
          "can_steer": false,
          "inbox_enabled": true,
          "remote_handoff_enabled": false,
          "file_preview_mode": "all_touched",
          "file_preview_remote_enabled": true,
          "long_turn_notify_secs": 0,
          "alert_host_tag": "cd3e173db37abb78"
        }
        """.data(using: .utf8)!
        let decodedFull = try JSONDecoder().decode(HealthResponse.self, from: healthFull)
        XCTAssertEqual(decodedFull.filePreviewMode, "all_touched")
        XCTAssertEqual(decodedFull.filePreviewRemoteEnabled, true)
        XCTAssertEqual(decodedFull.longTurnNotifySecs, 0)
        XCTAssertEqual(decodedFull.alertHostTag, "cd3e173db37abb78")

        // Backwards compatibility with older daemon omitting file_preview_* fields
        let healthLegacy = """
        {
          "ok": true,
          "version": "0.1.0",
          "daemon_epoch": "ep-0",
          "uptime_sec": 10,
          "active_sessions": 0,
          "sse_clients": 0
        }
        """.data(using: .utf8)!
        let decodedLegacy = try JSONDecoder().decode(HealthResponse.self, from: healthLegacy)
        XCTAssertTrue(decodedLegacy.ok)
        XCTAssertNil(decodedLegacy.filePreviewMode)
        XCTAssertNil(decodedLegacy.filePreviewRemoteEnabled)
        XCTAssertNil(decodedLegacy.longTurnNotifySecs)
        XCTAssertNil(decodedLegacy.alertHostTag)
    }

    func testInitialGoalActivePlanDistinctLatestAndRepoFirstShowcase() {
        let scratchPlist = "/Users/dev/.gemini/antigravity-cli/brain/550e8400-e29b-41d4-a716-446655440000/scratch/ExportOptions-TestFlight-Upload.plist"
        let scratchWin = "C:\\Users\\dev\\.gemini\\antigravity\\brain\\abc\\scratch\\tmp.txt"
        let geminiScratch = "~/.gemini/scratch/helper.sh"
        let relScratch = "scratch/ExportOptions.plist"
        let dotRelScratch = "./scratch/tmp.json"
        let repoScratch = "/Users/dev/herdall/src/scratch/experiment.rs"
        let nonScratchArtifact = "/Users/dev/.gemini/antigravity/brain/550e8400/spec.md"
        let planFile = "/Users/dev/.claude/plans/ux-polish.md"
        let longFullPrompt = "Implement cross-platform session goal context, active plan chip, and repo-first file showcase across Rust daemon, KMP shared models, iOS SwiftUI, Android Jetpack Compose, and macOS menu bar popover cleanly with full test coverage"
        let truncatedGoal = String(longFullPrompt.prefix(160)) + "…"

        XCTAssertTrue(isScratchArtifactPath(scratchPlist))
        XCTAssertTrue(isScratchArtifactPath(scratchWin))
        XCTAssertTrue(isScratchArtifactPath(geminiScratch))
        XCTAssertTrue(isScratchArtifactPath(relScratch))
        XCTAssertTrue(isScratchArtifactPath(dotRelScratch))
        XCTAssertFalse(isScratchArtifactPath(repoScratch))
        XCTAssertFalse(isScratchArtifactPath(nonScratchArtifact))

        let store = A2uiStore()
        XCTAssertTrue(store.applyRawJson("""
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "dataModel": {
              "host": { "name": "Mac" },
              "summary": { "running": 7, "waiting": 0, "error": 0, "idle": 0, "stale": 0, "ended": 1, "total": 8 },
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
                  "last_prompt_preview": "Bir görsel daha bunun hakkında ne düşünüyorsun?",
                  "files_touched": [
                    "   ",
                    "\(nonScratchArtifact)",
                    "/Users/dev/herdall/src/engine.rs",
                    "\(planFile)",
                    "  /Users/dev/herdall/src\\\\models.rs  ",
                    "/Users/dev/herdall/src/models.rs",
                    "/Users/dev/herdall/src/engine.rs",
                    "\(relScratch)",
                    "\(dotRelScratch)",
                    "\(scratchPlist)"
                  ]
                },
                "ag:done-mixed": {
                  "session_key": "ag:done-mixed",
                  "agent": "antigravity",
                  "project_name": "herdall",
                  "status": "ended",
                  "initial_goal": "Ship release build",
                  "files_touched": [
                    "/Users/dev/herdall/src/engine.rs",
                    "\(scratchPlist)"
                  ]
                },
                "ag:scratch-only": {
                  "session_key": "ag:scratch-only",
                  "agent": "antigravity",
                  "project_name": "herdall",
                  "status": "running",
                  "files_touched": ["\(scratchPlist)"]
                },
                "ag:short-latest": {
                  "session_key": "ag:short-latest",
                  "agent": "antigravity",
                  "project_name": "herdall",
                  "status": "running",
                  "initial_goal": "Refactor models",
                  "last_prompt_preview": "ok!"
                },
                "ag:prefix-latest": {
                  "session_key": "ag:prefix-latest",
                  "agent": "antigravity",
                  "project_name": "herdall",
                  "status": "running",
                  "initial_goal": "Polish cross-platform session goal context",
                  "last_prompt_preview": "polish cross-platform session goal"
                },
                "ag:ellipsis-turn1": {
                  "session_key": "ag:ellipsis-turn1",
                  "agent": "antigravity",
                  "project_name": "herdall",
                  "status": "running",
                  "initial_goal": "\(truncatedGoal)",
                  "last_prompt_preview": "\(longFullPrompt)"
                },
                "ag:bare-ellipsis-goal": {
                  "session_key": "ag:bare-ellipsis-goal",
                  "agent": "antigravity",
                  "project_name": "herdall",
                  "status": "running",
                  "initial_goal": "...",
                  "last_prompt_preview": "Check failing iOS test"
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
              "order": ["ag:mission", "ag:done-mixed", "ag:scratch-only", "ag:short-latest", "ag:prefix-latest", "ag:ellipsis-turn1", "ag:bare-ellipsis-goal", "claude:legacy"]
            }
          }
        }
        """))

        let mission = store.missionState.sessions["ag:mission"]!
        XCTAssertEqual(mission.initialGoal, "Polish cross-platform session goal context and file showcase")
        XCTAssertEqual(mission.activePlanPath, "/Users/dev/.claude/plans/goal-context-plan.md")
        XCTAssertEqual(mission.activePlanDisplayName, "goal-context-plan.md")
        XCTAssertEqual(mission.sessionGoalText, "Polish cross-platform session goal context and file showcase")
        XCTAssertEqual(mission.distinctLatestRequest, "Bir görsel daha bunun hakkında ne düşünüyorsun?")

        XCTAssertEqual(
            mission.prioritizedShowcaseFiles,
            [
                "/Users/dev/herdall/src/engine.rs",
                "/Users/dev/herdall/src/models.rs",
                planFile,
                nonScratchArtifact,
            ]
        )
        let scratchOnly = store.missionState.sessions["ag:scratch-only"]!
        XCTAssertEqual(scratchOnly.prioritizedShowcaseFiles, [scratchPlist])

        let shortLatest = store.missionState.sessions["ag:short-latest"]!
        XCTAssertNil(shortLatest.distinctLatestRequest)

        let prefixLatest = store.missionState.sessions["ag:prefix-latest"]!
        XCTAssertNil(prefixLatest.distinctLatestRequest)

        let ellipsisTurn1 = store.missionState.sessions["ag:ellipsis-turn1"]!
        XCTAssertNil(ellipsisTurn1.distinctLatestRequest)

        let bareEllipsisGoal = store.missionState.sessions["ag:bare-ellipsis-goal"]!
        XCTAssertEqual(bareEllipsisGoal.distinctLatestRequest, "Check failing iOS test")

        let legacy = store.missionState.sessions["claude:legacy"]!
        XCTAssertNil(legacy.initialGoal)
        XCTAssertNil(legacy.activePlanPath)
        XCTAssertNil(legacy.activePlanDisplayName)
        XCTAssertEqual(legacy.sessionGoalText, "Fix unit test flake")
        XCTAssertNil(legacy.distinctLatestRequest)
    }

    func testDualAnchorOutcomeCollapsedLeadClosingQuestionAndStageCaptionParity() {
        let store = A2uiStore()
        let json = """
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "dataModel": {
              "host": { "name": "Mac" },
              "summary": { "running": 0, "waiting": 0, "error": 0, "idle": 4, "stale": 0, "ended": 0, "total": 4 },
              "attention": [],
              "sessions": {
                "antigravity:tr-q": {
                  "session_key": "antigravity:tr-q",
                  "agent": "antigravity",
                  "surface": "cli",
                  "project_name": "herdall",
                  "status": "idle",
                  "last_turn_duration_ms": 126000,
                  "last_outcome_preview": "Proje belleği repo köküne eklendi ve commit edildi (37b89a6).",
                  "last_outcome_detail": "Proje belleği repo köküne eklendi ve commit edildi (`37b89a6`):\\n- `AGENTS.md`: mimari değişmezler\\n\\nBu commit'i `origin/main`'e push edeyim mi? İsterseniz `docs/superpowers/` altındaki eski plan ve spec dosyalarını da temizleyebilirim.",
                  "digest": {
                    "phase": "idle",
                    "headline": "Ready · 2 files updated",
                    "stats": { "files_edited": 2, "edits": 2, "reads": 4 }
                  }
                },
                "claude:legacy-md": {
                  "session_key": "claude:legacy-md",
                  "agent": "claude",
                  "surface": "cli",
                  "project_name": "herdall",
                  "status": "idle",
                  "last_outcome_detail": "### **Summary**\\n- Updated [AGENTS.md](file:///Users/dev/AGENTS.md) and `last_outcome_detail`"
                },
                "claude:non-q": {
                  "session_key": "claude:non-q",
                  "agent": "claude",
                  "surface": "cli",
                  "project_name": "herdall",
                  "status": "idle",
                  "last_outcome_detail": "Checked [docs](https://example.com?foo=1) and fixed `Result?`.\\n\\n```rust\\nfn ok() -> Result<()> { bar()? }\\n```"
                },
                "claude:prev-only": {
                  "session_key": "claude:prev-only",
                  "agent": "claude",
                  "surface": "cli",
                  "project_name": "herdall",
                  "status": "idle",
                  "last_outcome_preview": "Found 3 callers of parse()"
                }
              }
            }
          }
        }
        """
        XCTAssertTrue(store.applyRawJson(json))

        let withQuestion = store.missionState.sessions["antigravity:tr-q"]!
        XCTAssertEqual(
            withQuestion.outcomeCollapsedLead,
            "Proje belleği repo köküne eklendi ve commit edildi (37b89a6)."
        )
        XCTAssertEqual(
            withQuestion.outcomeClosingQuestion,
            "Bu commit'i origin/main'e push edeyim mi? İsterseniz docs/superpowers/ altındaki eski plan ve spec dosyalarını da temizleyebilirim."
        )
        XCTAssertTrue(withQuestion.stageCaptionLine.contains("Finished in"))

        let legacyMd = store.missionState.sessions["claude:legacy-md"]!
        let lead = legacyMd.outcomeCollapsedLead ?? ""
        XCTAssertFalse(lead.contains("###"))
        XCTAssertFalse(lead.contains("**"))
        XCTAssertFalse(lead.contains("file:///"))
        XCTAssertTrue(lead.contains("last_outcome_detail"))
        XCTAssertNil(legacyMd.outcomeClosingQuestion)

        let nonQ = store.missionState.sessions["claude:non-q"]!
        XCTAssertNil(nonQ.outcomeClosingQuestion)

        let prevOnly = store.missionState.sessions["claude:prev-only"]!
        XCTAssertEqual(prevOnly.stageCaptionLine, "Found 3 callers of parse()")
    }

    func testProactiveHandoffSignalCoversMultiAgentAdvisoriesAndContextRot() {
        let store = A2uiStore()
        let json = """
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "dataModel": {
              "host": { "name": "Mac" },
              "summary": { "running": 3, "waiting": 0, "error": 0, "idle": 0, "stale": 0, "ended": 0, "total": 3 },
              "attention": [],
              "sessions": {
                "cline:loop": {
                  "session_key": "cline:loop",
                  "agent": "cline",
                  "project_name": "herdall",
                  "status": "running",
                  "advisories": [
                    { "id": "a1", "kind": "fix_loop", "severity": "critical", "title": "Fix loop" }
                  ]
                },
                "windsurf:stall": {
                  "session_key": "windsurf:stall",
                  "agent": "windsurf",
                  "project_name": "herdall",
                  "status": "running",
                  "advisories": [
                    { "id": "a2", "kind": "tool_stall", "severity": "warning", "title": "Stalled" }
                  ]
                },
                "codex:ctx": {
                  "session_key": "codex:ctx",
                  "agent": "codex",
                  "project_name": "herdall",
                  "status": "running",
                  "usage": { "context_used_pct": 89 }
                }
              },
              "order": ["cline:loop", "windsurf:stall", "codex:ctx"]
            }
          }
        }
        """
        XCTAssertTrue(store.applyRawJson(json))
        let nowMs: Int64 = 1_795_000_000_000
        XCTAssertEqual(
            store.missionState.sessions["cline:loop"]?.proactiveHandoffSignal(quotas: [], nowMs: nowMs),
            .fixLoop
        )
        XCTAssertEqual(
            store.missionState.sessions["windsurf:stall"]?.proactiveHandoffSignal(quotas: [], nowMs: nowMs),
            .toolStall
        )
        XCTAssertEqual(
            store.missionState.sessions["codex:ctx"]?.proactiveHandoffSignal(quotas: [], nowMs: nowMs),
            .contextRot
        )
    }

    func testPassiveApprovalDetailHelpersMatchAcrossStates() {
        let passive = WaitingState(
            reason: .permission,
            messagePreview: "Tool approval needed in Antigravity CLI",
            toolName: "run_command",
            targetSummary: "xcodebuild -scheme Herdall build"
        )
        XCTAssertTrue(passive.hasPassiveApprovalDetail)
        XCTAssertEqual(passive.passiveApprovalToolBadge, "RUN_COMMAND")
        XCTAssertEqual(passive.passiveApprovalCodePreview, "xcodebuild -scheme Herdall build")
        XCTAssertEqual(passive.passiveApprovalCaption, "Tool approval needed in Antigravity CLI")

        let gated = WaitingState(
            reason: .permission,
            messagePreview: "Tool approval needed in Antigravity CLI",
            toolName: "Bash",
            targetSummary: "cargo test",
            gate: PendingGateInfo(
                gateId: "g1",
                payloadDigest: "d1",
                toolName: "Bash",
                commandPreview: "cargo test",
                expiresAtMs: 1_800_000_000_000,
                remoteAllowed: true
            )
        )
        XCTAssertFalse(gated.hasPassiveApprovalDetail)

        let question = WaitingState(
            reason: .question,
            messagePreview: "Ship it?",
            toolName: "ask_question",
            questions: [GateQuestionItem(question: "Ship it?", options: [])]
        )
        XCTAssertFalse(question.hasPassiveApprovalDetail)

        let empty = WaitingState(
            reason: .permission,
            messagePreview: "   ",
            toolName: "",
            targetSummary: nil
        )
        XCTAssertFalse(empty.hasPassiveApprovalDetail)
        XCTAssertNil(empty.passiveApprovalToolBadge)
        XCTAssertNil(empty.passiveApprovalCodePreview)
        XCTAssertNil(empty.passiveApprovalCaption)
    }

    // MARK: - Phase 2 approval-flow helpers (mirror KMP UiPolishModelsTest)

    func testGateCountdownHelpersFormatVisibleAndSpokenLabels() {
        let now: Int64 = 1_800_000_000_000
        XCTAssertEqual(formatGateCountdown(expiresAtMs: now + 174_000, nowMs: now), "2:54 left")
        XCTAssertEqual(formatGateCountdownAccessibility(expiresAtMs: now + 174_000, nowMs: now), "Expires in 2 minutes 54 seconds")
        XCTAssertEqual(formatGateCountdown(expiresAtMs: now + 5_900, nowMs: now), "0:05 left")
        XCTAssertEqual(formatGateCountdownAccessibility(expiresAtMs: now + 5_900, nowMs: now), "Expires in 5 seconds")
        XCTAssertEqual(formatGateCountdown(expiresAtMs: now + 60_000, nowMs: now), "1:00 left")
        XCTAssertEqual(formatGateCountdownAccessibility(expiresAtMs: now + 60_000, nowMs: now), "Expires in 1 minute")
        XCTAssertEqual(formatGateCountdownAccessibility(expiresAtMs: now + 61_000, nowMs: now), "Expires in 1 minute 1 second")
        XCTAssertEqual(formatGateCountdown(expiresAtMs: now + 540_000, nowMs: now), "9:00 left")
        XCTAssertEqual(formatGateCountdown(expiresAtMs: now - 3_000, nowMs: now), "0:00 left")
        XCTAssertEqual(formatGateCountdownAccessibility(expiresAtMs: now - 3_000, nowMs: now), "Expires in 0 seconds")

        let gate = PendingGateInfo(
            gateId: "g1",
            payloadDigest: "d1",
            toolName: "Bash",
            commandPreview: "ls",
            expiresAtMs: now + 174_000,
            maxExpiresAtMs: now + 540_000
        )
        XCTAssertTrue(gate.isExtendable)
        XCTAssertEqual(gate.remainingSeconds(nowMs: now), 174)
        XCTAssertEqual(gate.countdownLabel(nowMs: now), "2:54 left")
        XCTAssertEqual(gate.countdownAccessibilityLabel(nowMs: now), "Expires in 2 minutes 54 seconds")
        XCTAssertFalse(PendingGateInfo(gateId: "g1", payloadDigest: "d1", toolName: "Bash", commandPreview: "ls", expiresAtMs: now).isExtendable)
        XCTAssertFalse(PendingGateInfo(
            gateId: "g1", payloadDigest: "d1", toolName: "Bash", commandPreview: "ls",
            expiresAtMs: now + 540_000, maxExpiresAtMs: now + 540_000
        ).isExtendable)
    }

    func testHostDisplayNameAndDeferLabelsFallBackToYourComputer() {
        XCTAssertEqual(hostDisplayName(" Alex's MacBook Pro "), "Alex's MacBook Pro")
        XCTAssertEqual(hostDisplayName("  ", "Studio"), "Studio")
        XCTAssertEqual(hostDisplayName("Herdall Host", "Studio"), "Studio")
        XCTAssertEqual(hostDisplayName(nil), "your computer")
        XCTAssertEqual(hostDisplayName("", "Herdall Host"), "your computer")
        XCTAssertEqual(hostDisplayName("This Mac"), "your computer")

        XCTAssertEqual(deferActionLabel(), "Decide on computer")
        XCTAssertEqual(deferActionLabel(hostPlatform: "macOS"), "Decide on Mac")
        XCTAssertEqual(deferActionLabel(hostPlatform: "linux"), "Decide on computer")
        XCTAssertEqual(deferActionAccessibilityLabel(hostName: "Alex's MacBook Pro"), "Decide on Alex's MacBook Pro")
        XCTAssertEqual(deferActionAccessibilityLabel(hostName: nil), "Decide on your computer")
    }

    private func phase2Session(_ extras: String, gate: String? = nil) throws -> SessionSnapshot {
        let waiting = gate.map { #","waiting":{"reason":"permission","gate":\#($0)}"# } ?? ""
        let json = #"{"session_key":"claude:s1","agent":"claude","project_name":"herdall","status":"waiting_input"\#(waiting)\#(extras)}"#
        return try JSONDecoder().decode(SessionSnapshot.self, from: Data(json.utf8))
    }

    func testGateFallbackPostureAndAutoResumeHelpersMatchKmp() throws {
        let now: Int64 = 1_800_000_000_000
        let base = try phase2Session("")
        XCTAssertNil(base.visibleGateFallback(nowMs: now))
        XCTAssertNil(base.gateFallbackMessage(hostName: "Studio", nowMs: now))
        XCTAssertNil(base.approvalPostureBadge)
        XCTAssertNil(base.approvalPostureNotice)
        XCTAssertFalse(base.isRemoteApprovalOff)
        XCTAssertNil(base.quotaAutoResumeLine(nowMs: now))

        func fallback(_ reason: String, atMs: Int64 = now - 60_000, gate: String? = nil) throws -> SessionSnapshot {
            try phase2Session(#","last_gate_fallback":{"gate_id":"g1","reason":"\#(reason)","at_ms":\#(atMs)}"#, gate: gate)
        }
        XCTAssertEqual(try fallback("timeout").gateFallbackMessage(hostName: "Studio", nowMs: now), "Time's up. Decide on Studio.")
        XCTAssertEqual(try fallback("answered_on_host").gateFallbackMessage(hostName: "Studio", nowMs: now), "Answered on Studio.")
        XCTAssertEqual(
            try fallback("shutdown").gateFallbackMessage(hostName: "Herdall Host", nowMs: now),
            "Herdall restarted. Decide on your computer."
        )
        XCTAssertNil(try fallback("future_reason").gateFallbackMessage(hostName: "Studio", nowMs: now))
        XCTAssertNotNil(try fallback("future_reason").visibleGateFallback(nowMs: now))
        // Older than 10 minutes, or hidden while a new gate is open.
        XCTAssertNil(try fallback("timeout", atMs: now - 600_001).gateFallbackMessage(hostName: "Studio", nowMs: now))
        XCTAssertNotNil(try fallback("timeout", atMs: now - 600_000).gateFallbackMessage(hostName: "Studio", nowMs: now))
        XCTAssertNil(try fallback("timeout", gate: #"{"gate_id":"g2","payload_digest":"d2"}"#)
            .gateFallbackMessage(hostName: "Studio", nowMs: now))

        func posture(_ posture: String, _ label: String) throws -> SessionSnapshot {
            try phase2Session(#","approval_posture":{"posture":"\#(posture)","label":"\#(label)"}"#)
        }
        XCTAssertNil(try posture("gated", "Approvals on").approvalPostureBadge)
        XCTAssertEqual(try posture("gated", "Auto mode").approvalPostureBadge, "Auto mode")
        XCTAssertEqual(try posture("edits_auto", "Edits auto-approved").approvalPostureBadge, "Edits auto-approved")
        XCTAssertEqual(try posture("plan_only", "Plan mode").approvalPostureBadge, "Plan mode")
        let ungated = try posture("ungated", "Approvals off")
        XCTAssertEqual(ungated.approvalPostureBadge, "Approvals off")
        XCTAssertTrue(ungated.isRemoteApprovalOff)
        XCTAssertEqual(ungated.approvalPostureNotice, "Remote approvals are off for this session.")
        XCTAssertNil(try posture("edits_auto", "Edits auto-approved").approvalPostureNotice)
        XCTAssertEqual(try posture("future", "Future").approvalPostureBadge, "Future")
        XCTAssertNil(try posture("ungated", "  ").approvalPostureBadge)

        func resume(_ state: String, atMs: Int64 = now - 60_000) throws -> SessionSnapshot {
            try phase2Session(#","quota_auto_resume":{"state":"\#(state)","at_ms":\#(atMs)}"#)
        }
        XCTAssertEqual(try resume("fired").quotaAutoResumeLine(nowMs: now), "Claude resumed after the usage limit.")
        XCTAssertEqual(
            try resume("disabled").quotaAutoResumeLine(nowMs: now),
            "Auto-resume is off. Resume the session on your computer when the limit resets."
        )
        XCTAssertEqual(
            try resume("stale").quotaAutoResumeLine(nowMs: now),
            "Auto-resume didn't run. Continue the session on your computer."
        )
        XCTAssertEqual(
            try resume("stale").quotaAutoResumeLine(nowMs: now, locale: .tr),
            "Otomatik devam çalışmadı. Oturumu bilgisayarda sürdür."
        )
        XCTAssertNil(try resume("future").quotaAutoResumeLine(nowMs: now))
        XCTAssertNil(try resume("fired", atMs: now - 1_800_001).quotaAutoResumeLine(nowMs: now))
        XCTAssertNotNil(try resume("fired", atMs: now - 1_800_000).visibleQuotaAutoResume(nowMs: now))

        XCTAssertEqual(waitingReasonLabel(.permission), "Waiting for your approval")
        XCTAssertEqual(waitingReasonLabel(.question), "Waiting for your answer")
        XCTAssertEqual(waitingReasonLabel(.unknown), "Waiting for you")
        XCTAssertEqual(waitingReasonLabel(.permission, locale: .tr), "Onayını bekliyor")
        XCTAssertEqual(waitingReasonLabel(.question, locale: .tr), "Cevabını bekliyor")
        XCTAssertEqual(waitingReasonLabel(.unknown, locale: .tr), "Seni bekliyor")

        XCTAssertEqual(
            gateTimeoutHint(hostName: "Studio"),
            "When time runs out, approval moves to Studio; the agent waits."
        )
        XCTAssertEqual(
            gateTimeoutHint(hostName: nil),
            "When time runs out, approval moves to your computer; the agent waits."
        )
        XCTAssertEqual(
            gateTimeoutHint(hostName: nil, locale: .tr),
            "Süre dolarsa onay bilgisayarına geçer; ajan bekler."
        )
        XCTAssertEqual(
            gateTimeoutHint(hostName: "Studio", locale: .tr),
            "Süre dolarsa onay Studio üzerine geçer; ajan bekler."
        )
        XCTAssertEqual(deferActionLabel(locale: .tr), "Bilgisayarda cevapla")
    }

    func testPruneSeenOutcomesKeepsTheNewest() {
        let bigMap = Dictionary(uniqueKeysWithValues: (1...250).map { ("s\($0)", Int64($0)) })
        let pruned = pruneSeenOutcomes(bigMap, maxEntries: 200)
        XCTAssertEqual(pruned.count, 200)
        XCTAssertNotNil(pruned["s250"])
        XCTAssertNil(pruned["s1"])
    }

    func testPhase4ActiveAllowRulesDecodeAndVisibilityParity() throws {
        let now: Int64 = 1_700_000_000_000
        let json = """
        {
          "session_key": "claude:rules",
          "agent": "claude",
          "project_name": "herdall",
          "status": "running",
          "active_allow_rules": [
            { "tool_kind": "shell", "pattern": "expired*", "expires_at_ms": \(now - 1_000), "created_by": "lan:d1" },
            { "tool_kind": "shell", "pattern": "npm test*", "expires_at_ms": \(now + 900_000), "created_by": "lan:d1" },
            { "tool_kind": "shell", "pattern": "cargo test*", "expires_at_ms": \(now + 300_000), "created_by": "lan:d1" }
          ]
        }
        """
        let sess = try JSONDecoder().decode(SessionSnapshot.self, from: Data(json.utf8))
        let visible = sess.visibleAllowRules(nowMs: now)
        XCTAssertEqual(visible.map(\.pattern), ["cargo test*", "npm test*"])
        XCTAssertTrue(sess.supportsIdleCliResume)

        let cfgDefault = try JSONDecoder().decode(HandoffConfig.self, from: Data("{}".utf8))
        XCTAssertFalse(cfgDefault.allowRemoteIdleReply)
        let cfgEnabled = try JSONDecoder().decode(
            HandoffConfig.self,
            from: Data(#"{"allow_remote_idle_reply":true,"allowed_repo_roots":["/tmp/repo"]}"#.utf8)
        )
        XCTAssertTrue(cfgEnabled.allowRemoteIdleReply)
        XCTAssertEqual(cfgEnabled.allowedRepoRoots, ["/tmp/repo"])
    }

    func testOpenReplyFieldsDecodeAndDefaultToOff() throws {
        func decode<T: Decodable>(_ json: String) throws -> T { try JSONDecoder().decode(T.self, from: Data(json.utf8)) }
        let old: HandoffConfig = try decode("{}")
        XCTAssertFalse(old.openReplyEnabled || old.allowRemoteOpenReply)
        let config: HandoffConfig = try decode(#"{"open_reply_enabled":true,"allow_remote_open_reply":true}"#)
        XCTAssertTrue(config.openReplyEnabled && config.allowRemoteOpenReply)

        let health = #"{"ok":true,"version":"1","daemon_epoch":"e""#
        let oldHealth: HealthResponse = try decode(health + "}")
        XCTAssertFalse(oldHealth.openReplyEnabled || oldHealth.remoteOpenReplyEnabled)
        let newHealth: HealthResponse = try decode(health + #","open_reply_enabled":true,"remote_open_reply_enabled":true}"#)
        XCTAssertTrue(newHealth.openReplyEnabled && newHealth.remoteOpenReplyEnabled)

        let session = #"{"session_key":"a","agent":"claude","status":"idle""#
        let plain: SessionSnapshot = try decode(session + "}")
        XCTAssertNil(plain.replyRoute)
        let routed: SessionSnapshot = try decode(session + #","reply_route":"new_kind"}"#)
        XCTAssertEqual(routed.replyRoute, "new_kind")
        // A malformed value never drops the session.
        let malformed: SessionSnapshot = try decode(session + #","reply_route":7}"#)
        XCTAssertNil(malformed.replyRoute)
    }

    func testOpenReplyStatesInWords() throws {
        let json = #"""
        {"enabled":true,"agents":[
          {"agent":"claude","state":"ready"},{"agent":"opencode","state":"restart"},{"agent":"cline","state":"off"},
          {"agent":"codex","state":"failed","detail":"exit 1"},{"agent":"claude","state":"too_old","detail":"2.1.0"},
          {"agent":"gemini","state":"not_installed"},{"agent":"brand-new","state":"brand-new"}
        ]}
        """#
        let agents = try JSONDecoder().decode(OpenReplyStatus.self, from: Data(json.utf8)).agents
        XCTAssertEqual(agents.map(\.stateText), [
            "Ready", "Works in sessions you open from now on", "Off", "Could not be set up",
            "Needs version 2.1.0 or newer", "Not found on this Mac", "Not ready",
        ])
        XCTAssertEqual(agents.map(\.needsAttention), [false, false, false, true, true, false, false])
        XCTAssertEqual(agents.first?.name, "Claude")
        XCTAssertEqual(agents.last?.name, "brand-new")
    }
}
