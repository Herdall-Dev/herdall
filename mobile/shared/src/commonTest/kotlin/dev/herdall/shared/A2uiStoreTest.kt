package dev.herdall.shared

import dev.herdall.shared.a2ui.A2uiStore
import dev.herdall.shared.a2ui.CallAgentFunctionEnvelope
import dev.herdall.shared.a2ui.CallAgentFunctionPayload
import dev.herdall.shared.controller.HerdallController
import dev.herdall.shared.i18n.HerdallLocale
import dev.herdall.shared.i18n.HerdallLocalization
import dev.herdall.shared.model.ActivityPhase
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.CanonicalEvent
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PulseOutcome
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.SubagentStatus
import dev.herdall.shared.model.cleanDiscoveredServiceName
import dev.herdall.shared.model.diagnosePairingError
import dev.herdall.shared.model.formatCompactTokens
import dev.herdall.shared.model.formatFlightDuration
import dev.herdall.shared.model.formatLongElapsed
import dev.herdall.shared.model.formatResetCountdown
import dev.herdall.shared.model.formatUsdMicros
import dev.herdall.shared.net.HerdallClient
import dev.herdall.shared.net.encodeBase64UrlNoPad
import dev.herdall.shared.net.fingerprintShortHex
import kotlinx.coroutines.sync.withLock
import dev.herdall.shared.storage.InMemoryHostConfigStorage
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class A2uiStoreTest {
    @BeforeTest
    fun pinEnglishLocale() {
        HerdallLocalization.setLocaleOverride(HerdallLocale.EN)
    }

    @AfterTest
    fun resetLocale() {
        HerdallLocalization.setLocaleOverride(null)
    }
    @Test
    fun appliesCreateSurfaceDeltaUpdateNullDeletionAndDetailEvents() {
        val store = A2uiStore()
        val createJson = """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "mission_control",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "components": [],
                "dataModel": {
                  "host": { "name": "Alexs-MacBook-Pro", "daemon_epoch": "ep1", "seq": 1, "version": "0.1.0" },
                  "summary": { "running": 1, "waiting": 0, "error": 0, "idle": 0, "stale": 0, "ended": 0, "total": 1 },
                  "attention": [],
                  "sessions": {
                    "claude:s1": {
                      "session_key": "claude:s1",
                      "agent": "claude",
                      "surface": "desktop",
                      "project_name": "herdall",
                      "git_branch": "main",
                      "status": "running",
                      "seq": 1,
                      "turn_seq": 1,
                      "active_tools": [{ "name": "Edit", "target_summary": "src/server.rs", "started_at_ms": 1000 }],
                      "started_at_ms": 900,
                      "status_changed_at_ms": 1000,
                      "last_event_at_ms": 1000,
                      "pinned": false,
                      "muted": false
                    }
                  },
                  "order": ["claude:s1"]
                }
              }
            }
        """.trimIndent()

        store.applyRawJson(createJson)
        val s0 = store.missionState.value
        assertTrue(s0.isInitialLoaded)
        assertEquals("Alexs-MacBook-Pro", s0.host.name)
        assertEquals(1, s0.summary.running)
        assertEquals(1, s0.orderedSessions.size)
        assertEquals(AgentKind.CLAUDE, s0.orderedSessions[0].agent)
        assertEquals("TOOL", s0.orderedSessions[0].displayBadge)

        // Delta update: pin session and update summary
        store.applyRawJson(
            """{"version":"1.0","updateDataModel":{"surfaceId":"mission_control","path":"/sessions/claude:s1/pinned","value":true}}"""
        )
        assertTrue(store.missionState.value.sessions["claude:s1"]!!.pinned)

        // Explicit null deletion removes session per A2UI v1.0
        store.applyRawJson(
            """{"version":"1.0","updateDataModel":{"surfaceId":"mission_control","path":"/sessions/claude:s1","value":null}}"""
        )
        assertTrue(store.missionState.value.sessions.isEmpty())

        // Detail surface create + live /events delta + deleteSurface
        store.setWatchedDetailSession("claude:s1")
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "session_detail:claude:s1",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "session": {
                    "session_key": "claude:s1",
                    "agent": "claude",
                    "project_name": "herdall",
                    "status": "waiting_input",
                    "started_at_ms": 100,
                    "status_changed_at_ms": 200,
                    "last_event_at_ms": 200
                  },
                  "events": []
                }
              }
            }
            """.trimIndent()
        )
        val detail1 = store.detailState.value
        assertNotNull(detail1)
        assertEquals(SessionStatus.WAITING_INPUT, detail1.session.status)
        assertTrue(detail1.events.isEmpty())

        store.applyRawJson(
            """
            {
              "version": "1.0",
              "updateDataModel": {
                "surfaceId": "session_detail:claude:s1",
                "path": "/events",
                "value": [
                  {
                    "id": 42,
                    "seq": 5,
                    "source": "hook",
                    "session_key": "claude:s1",
                    "agent": "claude",
                    "surface": "desktop",
                    "timestamp_ms": 500,
                    "kind": { "type": "tool_finished", "tool_name": "Bash", "target_summary": "cargo test", "ok": true, "duration_ms": 139 }
                  }
                ]
              }
            }
            """.trimIndent()
        )
        val detail2 = store.detailState.value!!
        assertEquals(1, detail2.events.size)
        assertEquals("Bash → cargo test", detail2.events[0].summaryLine)
        assertEquals(139L, detail2.events[0].durationMs)

        store.applyRawJson(
            """{"version":"1.0","deleteSurface":{"surfaceId":"session_detail:claude:s1"}}"""
        )
        assertNull(store.detailState.value)
    }

    @Test
    fun actionEnvelopeSerializesExplicitVersion10() {
        val client = HerdallClient()
        val envelope = CallAgentFunctionEnvelope(
            callAgentFunction = CallAgentFunctionPayload(
                callId = "mob-1",
                surfaceId = "mission_control",
                function = "pin_session",
                arguments = buildJsonObject { put("session_key", "claude:s1") },
            )
        )
        val encoded = client.json.encodeToString(envelope)
        assertTrue(encoded.contains("\"version\":\"1.0\""), "Expected explicit version in $encoded")
    }

    @Test
    fun bonjourFpMatchesShortHexAndFailsClosed() {
        val rawDigest = ByteArray(32) { i -> (0xA0 + i).toByte() }
        val fpB64 = encodeBase64UrlNoPad(rawDigest)
        val expectedHex = "a0a1a2a3a4a5a6a7"
        assertEquals(expectedHex, fingerprintShortHex(fpB64))

        val storage = InMemoryHostConfigStorage().apply {
            save(
                PairedHostConfig(
                    hostName = "Mac",
                    hosts = listOf("100.64.0.1"),
                    tlsPort = 7338,
                    fingerprintB64Url = fpB64,
                    deviceId = "dev1",
                    deviceToken = "secret-token",
                )
            )
        }
        val controller = HerdallController(storage = storage)

        // Missing or mismatched fp must fail closed
        controller.onLanEndpointDiscovered("192.168.1.99", 7338, null)
        controller.onLanEndpointDiscovered("192.168.1.99", 7338, "")
        controller.onLanEndpointDiscovered("192.168.1.99", 7338, "deadbeef00000000")
        assertEquals(listOf("100.64.0.1"), controller.pairedHost.value?.hosts)

        // Exact 16-char lowercase hex prefix (case-insensitive) succeeds
        controller.onLanEndpointDiscovered("192.168.1.42", 7338, expectedHex.uppercase())
        assertEquals(listOf("192.168.1.42", "100.64.0.1"), controller.pairedHost.value?.hosts)
        controller.destroy()
    }

    @Test
    fun canonicalEventDecodesJsonStringsAndIgnoresBlankErrors() {
        val ev = CanonicalEvent(
            sessionKey = "claude:s1",
            agent = AgentKind.CLAUDE,
            kind = buildJsonObject {
                put("type", "tool_finished")
                put("tool_name", "Bash")
                put("target_summary", "echo \"hi\"\nnext")
                put("ok", true)
                put("error_summary", "")
            },
        )
        assertEquals("Bash → echo \"hi\"\nnext", ev.summaryLine)
        assertFalse(ev.isError)
    }

    @Test
    fun decodesExecutiveDigestAndLiveMilestonesUpdates() {
        val store = A2uiStore()
        store.setWatchedDetailSession("antigravity:s1")
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "session_detail:antigravity:s1",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "session": {
                    "session_key": "antigravity:s1",
                    "agent": "antigravity",
                    "project_name": "herdall",
                    "status": "running",
                    "started_at_ms": 100,
                    "status_changed_at_ms": 200,
                    "last_event_at_ms": 200,
                    "digest": {
                      "phase": "building_testing",
                      "headline": "Building Android app",
                      "goal": "Executive summary UI",
                      "detail": "3 files edited · Turn 2",
                      "stats": { "reads": 4, "edits": 3, "commands": 1, "files_edited": 3 }
                    }
                  },
                  "events": [],
                  "milestones": [
                    {
                      "id": "m-1-edit",
                      "phase": "editing",
                      "title": "Edited 3 files",
                      "detail": "MainActivity.kt, PairHostScreen.kt",
                      "count": 3,
                      "started_at_ms": 100,
                      "ended_at_ms": 180,
                      "ok": true
                    }
                  ]
                }
              }
            }
            """.trimIndent()
        )
        val detail = store.detailState.value!!
        assertEquals("BUILD", detail.session.displayBadge)
        assertEquals("Building Android app", detail.session.primaryActivityLine)
        assertEquals("Executive summary UI", detail.session.secondarySummaryLine)
        assertEquals(1, detail.milestones.size)
        assertEquals(ActivityPhase.EDITING, detail.milestones[0].phase)

        store.applyRawJson(
            """
            {
              "version": "1.0",
              "updateDataModel": {
                "surfaceId": "session_detail:antigravity:s1",
                "path": "/milestones",
                "value": [
                  {
                    "id": "m-2-build",
                    "phase": "building_testing",
                    "title": "Building Android app",
                    "detail": "Completed in 11.0s",
                    "count": 1,
                    "started_at_ms": 200,
                    "ended_at_ms": 300,
                    "ok": true
                  }
                ]
              }
            }
            """.trimIndent()
        )
        assertEquals(1, store.detailState.value!!.milestones.size)
        assertEquals("Building Android app", store.detailState.value!!.milestones[0].title)
    }

    @Test
    fun stageSessionsPrioritizeWaitingPinnedRunningIdleAndIsolateOldErrors() {
        val store = A2uiStore()
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "mission_control",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "host": { "name": "MacBook Pro" },
                  "summary": { "running": 1, "waiting": 1, "error": 1, "idle": 1, "stale": 0, "ended": 0, "total": 4 },
                  "attention": [],
                  "sessions": {
                    "err:old": {
                      "session_key": "err:old",
                      "agent": "claude",
                      "project_name": "old-quota",
                      "status": "error",
                      "last_error": "Rate limit hit",
                      "last_event_at_ms": 5000
                    },
                    "idle:proj": {
                      "session_key": "idle:proj",
                      "agent": "grok",
                      "project_name": "gallery",
                      "status": "idle",
                      "files_touched": ["a.kt", "b.kt"],
                      "last_event_at_ms": 4000
                    },
                    "run:proj": {
                      "session_key": "run:proj",
                      "agent": "antigravity",
                      "project_name": "herdall",
                      "git_branch": "main",
                      "status": "running",
                      "last_event_at_ms": 3000,
                      "digest": {
                        "phase": "building_testing",
                        "headline": "Running cargo test",
                        "stats": { "reads": 2, "edits": 4, "commands": 1, "files_edited": 4 }
                      }
                    },
                    "wait:proj": {
                      "session_key": "wait:proj",
                      "agent": "claude",
                      "project_name": "payments",
                      "status": "waiting_input",
                      "last_event_at_ms": 2000,
                      "digest": {
                        "phase": "waiting_approval",
                        "headline": "Approve bash command",
                        "stats": { "reads": 1, "edits": 1, "commands": 0, "files_edited": 1 }
                      }
                    }
                  },
                  "order": ["err:old", "idle:proj", "run:proj", "wait:proj"]
                }
              }
            }
            """.trimIndent()
        )
        val state = store.missionState.value
        assertEquals(listOf("wait:proj", "run:proj", "idle:proj"), state.stageSessions.map { it.sessionKey })
        assertEquals(listOf("wait:proj", "err:old"), state.alertSessions.map { it.sessionKey })
        assertEquals(listOf("err:old"), state.dismissibleErrorSessions.map { it.sessionKey })
        assertTrue(state.hasUnmutedWaitingAlert)

        val runSess = state.sessions["run:proj"]!!
        assertEquals(2, runSess.stageStepIndex)
        assertEquals(0.82f, runSess.stageRingProgress)
        assertEquals("BUILD", runSess.stagePhaseLabel)
        assertEquals("Running cargo test", runSess.stageCaptionLine)
        assertEquals("Antigravity · main", runSess.stageSubtitle)

        val idleSess = state.sessions["idle:proj"]!!
        assertEquals(3, idleSess.stageStepIndex)
        assertEquals(1.0f, idleSess.stageRingProgress)
        assertEquals("DONE", idleSess.stagePhaseLabel)
        assertEquals("2 files updated", idleSess.stageCaptionLine)
        assertTrue(idleSess.hasCompletedWork)

        val waitSess = state.sessions["wait:proj"]!!
        assertEquals(1, waitSess.stageStepIndex)
        assertEquals(0.78f, waitSess.stageRingProgress)
        assertEquals("APPROVE", waitSess.stagePhaseLabel)
        assertEquals("Approve bash command", waitSess.stageCaptionLine)
    }

    @Test
    fun stageSessionsFallBackToErrorsWhenNoLiveSessionsExist() {
        val store = A2uiStore()
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "mission_control",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "host": { "name": "MacBook Pro" },
                  "summary": { "running": 0, "waiting": 0, "error": 1, "idle": 0, "stale": 0, "ended": 0, "total": 1 },
                  "attention": [],
                  "sessions": {
                    "err:only": {
                      "session_key": "err:only",
                      "agent": "claude",
                      "project_name": "payments",
                      "status": "error",
                      "last_error": "Quota exceeded",
                      "last_event_at_ms": 5000
                    }
                  },
                  "order": ["err:only"]
                }
              }
            }
            """.trimIndent()
        )
        val state = store.missionState.value
        assertEquals(listOf("err:only"), state.stageSessions.map { it.sessionKey })
        assertEquals("ERROR", state.stageSessions[0].stagePhaseLabel)
        assertEquals("Quota exceeded", state.stageSessions[0].stageCaptionLine)
    }

    @Test
    fun pairingErrorDiagnosticsServiceCleaningAndInteractiveDemoModeWorkOffline() {
        val expired = diagnosePairingError("HTTP 401: pairing rejected")
        assertTrue(expired.title.contains("expired", ignoreCase = true))
        assertFalse(expired.suggestOpenSettings)

        val net = diagnosePairingError("Socket timeout / EHOSTUNREACH")
        assertTrue(net.suggestOpenSettings)

        val tls = diagnosePairingError("TLS certificate pin mismatch")
        assertTrue(tls.title.contains("certificate", ignoreCase = true))

        assertEquals("Alexs-MacBook-Pro", cleanDiscoveredServiceName("Herdall (Alexs-MacBook-Pro.local)"))

        val ctrl = HerdallController(storage = InMemoryHostConfigStorage())
        ctrl.onLanHostHint("Herdall (MacBook-Pro)")
        assertEquals("MacBook-Pro", ctrl.discoveredLanHost.value)

        ctrl.enterDemoMode()
        assertTrue(ctrl.isDemoMode.value)
        assertEquals(5, ctrl.missionState.value.stageSessions.size)
        assertEquals(3, ctrl.missionState.value.alertSessions.size)
        assertEquals(1, ctrl.missionState.value.dismissibleErrorSessions.size)

        // Mutating demo state works purely offline and preserves demo quotas
        assertEquals(2, ctrl.missionState.value.quotas.size)
        ctrl.pinSession("demo:langgraph", true)
        assertTrue(ctrl.missionState.value.sessions["demo:langgraph"]!!.pinned)
        assertEquals(2, ctrl.missionState.value.quotas.size)

        ctrl.openSessionDetail("demo:ralph")
        assertNotNull(ctrl.detailState.value)
        assertEquals(3, ctrl.detailState.value!!.milestones.size)

        ctrl.dismissAllErrors()
        assertTrue(ctrl.missionState.value.dismissibleErrorSessions.isEmpty())

        ctrl.exitDemoMode()
        assertFalse(ctrl.isDemoMode.value)
        assertTrue(ctrl.missionState.value.sessions.isEmpty())
        ctrl.destroy()
    }

    @Test
    fun runMetadataProgressSmartDockAndLongDurationFormattingWork() {
        assertEquals("00:45", formatLongElapsed(45_000L))
        assertEquals("14:05", formatLongElapsed((14 * 60 + 5) * 1000L))
        assertEquals("3h 42m", formatLongElapsed((3 * 60 + 42) * 60_000L))
        assertEquals("1d 4h", formatLongElapsed(28 * 3600_000L))

        val store = A2uiStore()
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "mission_control",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "host": { "name": "Mac", "daemon_epoch": "e1", "seq": 1 },
                  "summary": { "running": 3, "total": 3 },
                  "attention": [],
                  "order": ["custom:loop1", "antigravity:a1", "antigravity:a2"],
                  "sessions": {
                    "custom:loop1": {
                      "session_key": "custom:loop1",
                      "agent": "custom",
                      "project_name": "Nightly Fixer",
                      "status": "running",
                      "started_at_ms": 1000,
                      "last_event_at_ms": 5000,
                      "run": {
                        "kind": "loop",
                        "title": "Nightly Fixer",
                        "harness": "Ralph Loop",
                        "iteration_current": 14,
                        "iteration_total": 20,
                        "nodes": [
                          { "id": "scan", "label": "Scan", "state": "done" },
                          { "id": "test", "label": "Test", "state": "active" }
                        ],
                        "current_node": "Test",
                        "pulse": "14/20 green",
                        "rhythm": ["ok", "warn", "ok"],
                        "metrics": { "cost": "${'$'}1.20" }
                      }
                    },
                    "antigravity:a1": {
                      "session_key": "antigravity:a1",
                      "agent": "antigravity",
                      "project_name": "herdall",
                      "git_branch": "main",
                      "status": "running"
                    },
                    "antigravity:a2": {
                      "session_key": "antigravity:a2",
                      "agent": "antigravity",
                      "project_name": "herdall",
                      "git_branch": "feat/ux",
                      "status": "running"
                    }
                  }
                }
              }
            }
            """.trimIndent()
        )
        val stage = store.missionState.value.stageSessions
        assertEquals(3, stage.size)
        val loop = stage[0]
        assertEquals("Nightly Fixer", loop.displayTitle)
        assertEquals("RL", loop.harnessBadge)
        assertEquals("14 / 20", loop.dialHeroValue)
        assertEquals(0.7f, loop.stageRingProgress)
        assertEquals("14/20 green", loop.stageCaptionLine)
        assertEquals("Ralph Loop · Test", loop.stageSubtitle)

        // Duplicate project names disambiguate cleanly in the dock
        assertEquals("herdall · main", stage[1].smartDockLabel(stage))
        assertEquals("herdall · feat/ux", stage[2].smartDockLabel(stage))
    }

    @Test
    fun decodesQuotasAndSessionUsageElementWiseAndFormatsHelpers() {
        assertEquals("128k", formatCompactTokens(128_000L))
        assertEquals("1.0M", formatCompactTokens(1_000_000L))
        assertEquals("$1.45", formatUsdMicros(1_450_000L))
        assertEquals("<$0.01", formatUsdMicros(5_000L))
        assertNull(formatUsdMicros(0L))
        assertEquals("2h 14m", formatResetCountdown(10_000_000L + (2 * 60 + 14) * 60_000L, 10_000_000L))

        val store = A2uiStore()
        val nowMs = 1_800_000_000_000L
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "mission_control",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "host": { "name": "Mac", "daemon_epoch": "e1", "seq": 2 },
                  "summary": { "running": 1, "total": 1 },
                  "attention": [],
                  "order": ["claude:s1"],
                  "quotas": [
                    {
                      "agent": "claude",
                      "windows": [
                        { "label": "5h", "remaining_pct": 76, "resets_at_ms": ${nowMs + 7_200_000L} },
                        { "label": "7d", "remaining_pct": 58, "resets_at_ms": ${nowMs + 86_400_000L} }
                      ],
                      "updated_at_ms": $nowMs
                    },
                    {
                      "agent": "future_unknown_agent",
                      "windows": [{ "label": "5h", "remaining_pct": 50 }],
                      "updated_at_ms": $nowMs
                    }
                  ],
                  "sessions": {
                    "claude:s1": {
                      "session_key": "claude:s1",
                      "agent": "claude",
                      "project_name": "herdall",
                      "status": "running",
                      "usage": {
                        "context_tokens": 128000,
                        "context_window_tokens": 200000,
                        "context_used_pct": 64,
                        "cost_usd_micros": 1450000
                      }
                    }
                  }
                }
              }
            }
            """.trimIndent()
        )
        val st = store.missionState.value
        assertEquals(1, st.quotas.size)
        assertEquals(AgentKind.CLAUDE, st.quotas[0].agent)
        assertEquals(2, st.visibleQuotas(nowMs).first().windows.size)

        val u = st.sessions["claude:s1"]!!.usage!!
        assertEquals(64, u.contextUsedPctOrMinusOne)
        assertEquals("128k / 200k", u.formattedTokensSummary)
        assertEquals("$1.45", u.formattedCost)
        assertEquals("CTX 64%", u.compactHeaderBadge)

        store.applyRawJson(
            """
            {
              "version": "1.0",
              "updateDataModel": {
                "surfaceId": "mission_control",
                "path": "/quotas",
                "value": [
                  {
                    "agent": "codex",
                    "windows": [{ "label": "5h", "remaining_pct": 84, "resets_at_ms": ${nowMs + 3_600_000L} }],
                    "updated_at_ms": ${nowMs + 1000L}
                  }
                ]
              }
            }
            """.trimIndent()
        )
        assertEquals(listOf(AgentKind.CODEX), store.missionState.value.quotas.map { it.agent })
    }

    @Test
    fun subagentStatusCoercesUnknownEnumAndComputesHelpers() {
        val store = A2uiStore()
        val nowMs = 1_760_000_120_000L
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "mission_control",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "host": { "name": "Mac", "daemon_epoch": "ep-sub", "seq": 1 },
                  "order": ["antigravity:root"],
                  "sessions": {
                    "antigravity:root": {
                      "session_key": "antigravity:root",
                      "agent": "antigravity",
                      "project_name": "herdall",
                      "status": "running",
                      "last_event_at_ms": $nowMs,
                      "active_subagents": [
                        {
                          "id": "antigravity:c1",
                          "label": "EGM Design Critic",
                          "started_at_ms": ${nowMs - 48_000L},
                          "status": "done",
                          "activity": "Completed",
                          "updated_at_ms": ${nowMs - 3_000L}
                        },
                        {
                          "id": "antigravity:c2",
                          "label": "EGM Zoom-Out",
                          "started_at_ms": ${nowMs - 72_000L},
                          "status": "future_unknown_status",
                          "activity": "Reading engine.rs"
                        },
                        {
                          "label": "Legacy",
                          "started_at_ms": ${nowMs - 3_660_000L}
                        }
                      ]
                    }
                  }
                }
              }
            }
            """.trimIndent()
        )
        val session = store.missionState.value.sessions["antigravity:root"]!!
        assertEquals(3, session.activeSubagents.size)
        assertEquals(SubagentStatus.DONE, session.activeSubagents[0].status)
        assertEquals("45s", session.activeSubagents[0].formattedDuration(nowMs))
        assertEquals(SubagentStatus.RUNNING, session.activeSubagents[1].status)
        assertEquals("1m 12s", session.activeSubagents[1].formattedDuration(nowMs))
        assertEquals(SubagentStatus.RUNNING, session.activeSubagents[2].status)
        assertEquals("1h 1m", session.activeSubagents[2].formattedDuration(nowMs))
        assertEquals("idx-2-${nowMs - 3_660_000L}", session.activeSubagents[2].stableId(2))
        assertEquals(2, session.runningSubagentsCount)
        assertEquals(1, session.finishedSubagentsCount)
        assertEquals("1/3 SUB", session.subagentFlightPill)
        assertEquals("SUB · 2", session.instrumentCompactStat)
        assertFalse(session.instrumentTrail.any { it.tag == "SUB" })

        val failedSub = CanonicalEvent(
            sessionKey = "antigravity:root",
            agent = AgentKind.ANTIGRAVITY,
            kind = buildJsonObject {
                put("type", "subagent_finished")
                put("ok", false)
            },
        )
        assertTrue(failedSub.isError)
        assertEquals("Subagent failed", failedSub.summaryLine)
    }

    @Test
    fun phase1RunwayFlightLogRhythmAndMissionReceipt() {
        val store = A2uiStore()
        val nowMs = 1_800_000_000_000L
        val staleUpdatedMs = nowMs - (42L * 60_000L)
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "mission_control",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "host": { "name": "Mac", "daemon_epoch": "ep1", "seq": 10, "version": "0.1.0" },
                  "summary": { "running": 0, "waiting": 0, "error": 1, "idle": 1, "stale": 0, "ended": 0, "total": 2 },
                  "attention": [],
                  "quotas": [
                    {
                      "agent": "claude",
                      "windows": [
                        { "label": "5h", "remaining_pct": 76, "resets_at_ms": ${nowMs + 7_200_000L} },
                        { "label": "7d", "remaining_pct": 18, "resets_at_ms": ${nowMs + 86_400_000L} }
                      ],
                      "updated_at_ms": $staleUpdatedMs
                    }
                  ],
                  "flight_log": {
                    "today_missions": 5,
                    "today_active_ms": 8040000,
                    "today_edits": 18,
                    "today_commands": 42,
                    "today_repos": 3,
                    "last_7_days": [
                      { "day_label": "Mon", "missions": 2 },
                      { "day_label": "Tue", "missions": 0 },
                      { "day_label": "Wed", "missions": 4 },
                      { "day_label": "Thu", "missions": 1 },
                      { "day_label": "Fri", "missions": 3 },
                      { "day_label": "Sat", "missions": 0 },
                      { "day_label": "Sun", "missions": 5 }
                    ]
                  },
                  "sessions": {
                    "claude:s1": {
                      "session_key": "claude:s1",
                      "agent": "claude",
                      "project_name": "herdall",
                      "status": "idle",
                      "last_event_at_ms": $nowMs,
                      "last_turn_duration_ms": 258000,
                      "quota_observed": true,
                      "rhythm": ["ok", "ok", "warn", "ok"],
                      "active_ms": 258000,
                      "usage": { "context_used_pct": 64, "cost_usd_micros": 420000 },
                      "digest": {
                        "phase": "idle",
                        "headline": "Idle",
                        "stats": { "reads": 12, "edits": 4, "commands": 2, "files_edited": 3 }
                      }
                    },
                    "gemini:err": {
                      "session_key": "gemini:err",
                      "agent": "gemini",
                      "project_name": "payments",
                      "status": "error",
                      "last_event_at_ms": $nowMs,
                      "last_error": "HTTP 429 Too Many Requests",
                      "digest": {
                        "phase": "error",
                        "headline": "Quota / rate limit reached",
                        "stats": { "reads": 1, "edits": 0, "commands": 0, "files_edited": 0 }
                      }
                    }
                  },
                  "order": ["gemini:err", "claude:s1"]
                }
              }
            }
            """.trimIndent()
        )
        val st = store.missionState.value
        assertTrue(st.flightLog.hasHistory)
        assertEquals(5, st.flightLog.todayMissions)
        assertEquals(8_040_000L, st.flightLog.todayActiveMs)
        assertEquals(7, st.flightLog.last7Days.size)
        assertEquals("2h 14m", formatFlightDuration(st.flightLog.todayActiveMs))
        assertEquals("4m 18s", formatFlightDuration(258_000L))

        val quota = st.quotas.first()
        assertEquals("7d", quota.bindingWindow(nowMs)?.label)
        assertEquals(18, quota.bindingWindow(nowMs)?.remainingPct)
        assertTrue(quota.isStale(nowMs))
        assertEquals("42m ago", quota.staleAgeLabel(nowMs))

        val s1 = st.sessions["claude:s1"]!!
        assertTrue(s1.quotaObserved)
        assertEquals(listOf(PulseOutcome.OK, PulseOutcome.OK, PulseOutcome.WARN, PulseOutcome.OK), s1.effectiveRhythm)
        assertEquals(258_000L, s1.activeMs)
        assertEquals("Finished in 4m 18s · 12 reads · 4 edits · $0.42", s1.missionReceiptLine)
        assertEquals("Finished in 4m 18s · 12 reads · 4 edits · $0.42", s1.stageCaptionLine)

        val gErr = st.sessions["gemini:err"]!!
        assertFalse(gErr.quotaObserved)
        assertTrue(gErr.isQuotaLimitError)

        store.applyRawJson(
            """
            {
              "version": "1.0",
              "updateDataModel": {
                "surfaceId": "mission_control",
                "path": "/flight_log",
                "value": {
                  "today_missions": 6,
                  "today_active_ms": 8400000,
                  "today_edits": 20,
                  "today_commands": 45,
                  "today_repos": 3,
                  "last_7_days": [{ "day_label": "Sun", "missions": 6 }]
                }
              }
            }
            """.trimIndent()
        )
        assertEquals(6, store.missionState.value.flightLog.todayMissions)
        assertEquals(20, store.missionState.value.flightLog.todayEdits)
    }

    @Test
    fun decodesPendingGateInfoOnWaitingSession() {
        val store = A2uiStore()
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "mission_control",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "host": { "name": "MacBook Pro" },
                  "summary": { "running": 0, "waiting": 1, "error": 0, "idle": 0, "stale": 0, "ended": 0, "total": 1 },
                  "attention": [],
                  "sessions": {
                    "claude:g1": {
                      "session_key": "claude:g1",
                      "agent": "claude",
                      "project_name": "herdall",
                      "status": "waiting_input",
                      "last_event_at_ms": 1800000000000,
                      "waiting": {
                        "reason": "permission",
                        "tool_name": "Bash",
                        "since_ms": 1800000000000,
                        "gate": {
                          "gate_id": "g_kmp123",
                          "payload_digest": "cafebabe",
                          "tool_name": "Bash",
                          "command_preview": "cargo test --workspace",
                          "expires_at_ms": 1800000060000,
                          "remote_allowed": true
                        }
                      }
                    }
                  },
                  "order": ["claude:g1"]
                }
              }
            }
            """.trimIndent()
        )
        val sess = store.missionState.value.sessions["claude:g1"]!!
        val gate = sess.waiting?.gate
        assertNotNull(gate)
        assertEquals("g_kmp123", gate.gateId)
        assertEquals("cafebabe", gate.payloadDigest)
        assertEquals("Bash", gate.toolName)
        assertEquals("cargo test --workspace", gate.commandPreview)
        assertTrue(gate.remoteAllowed)
    }

    @Test
    fun demoModeIncludesInteractiveApprovalGateAndHandlesDecisions() {
        val ctrl = HerdallController(storage = InMemoryHostConfigStorage())
        ctrl.enterDemoMode()
        val initial = ctrl.missionState.value.sessions["demo:langgraph"]!!
        val gate = initial.waiting?.gate
        assertNotNull(gate)
        assertTrue(gate.remoteAllowed)

        ctrl.decideGate(gate.gateId, gate.payloadDigest, GateDecision.ALLOW)
        val afterAllow = ctrl.missionState.value.sessions["demo:langgraph"]!!
        assertEquals(SessionStatus.RUNNING, afterAllow.status)
        assertNull(afterAllow.waiting)

        ctrl.enterDemoMode()
        val g2 = ctrl.missionState.value.sessions["demo:langgraph"]!!.waiting!!.gate!!
        ctrl.decideGate(g2.gateId, g2.payloadDigest, GateDecision.DENY, "Run tests first")
        val afterSteer = ctrl.missionState.value.sessions["demo:langgraph"]!!
        assertEquals(SessionStatus.IDLE, afterSteer.status)
        assertTrue(afterSteer.digest?.headline?.contains("Run tests first") == true)

        ctrl.enterDemoMode()
        val g3 = ctrl.missionState.value.sessions["demo:langgraph"]!!.waiting!!.gate!!
        ctrl.decideGate(g3.gateId, g3.payloadDigest, GateDecision.DEFER_LOCAL)
        val afterDefer = ctrl.missionState.value.sessions["demo:langgraph"]!!
        assertEquals(SessionStatus.WAITING_INPUT, afterDefer.status)
        assertNull(afterDefer.waiting?.gate)
    }

    private fun phase2SessionJson(sessionExtras: String, gateExtras: String = ""): String =
        """
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
            "dataModel": {
              "host": { "name": "MacBook Pro" },
              "sessions": {
                "claude:p2": {
                  "session_key": "claude:p2",
                  "agent": "claude",
                  "project_name": "herdall",
                  "status": "waiting_input",
                  "last_event_at_ms": 1800000000000,
                  "waiting": {
                    "reason": "permission",
                    "since_ms": 1800000000000,
                    "gate": {
                      "gate_id": "g_p2",
                      "payload_digest": "d_p2",
                      "tool_name": "Bash",
                      "command_preview": "cargo test",
                      "expires_at_ms": 1800000180000,
                      "remote_allowed": true$gateExtras
                    }
                  }$sessionExtras
                }
              },
              "order": ["claude:p2"]
            }
          }
        }
        """.trimIndent()

    @Test
    fun decodesGateLeaseFallbackPostureAndAutoResume() {
        val store = A2uiStore()
        store.applyRawJson(
            phase2SessionJson(
                sessionExtras = """,
                  "last_gate_fallback": { "gate_id": "g_old", "reason": "answered_on_host", "at_ms": 1799999990000 },
                  "approval_posture": { "posture": "edits_auto", "label": "Edits auto-approved" },
                  "quota_auto_resume": { "state": "fired", "message": "Resumed", "at_ms": 1799999000000 }""",
                gateExtras = """,
                      "max_expires_at_ms": 1800000540000""",
            )
        )
        val sess = store.missionState.value.sessions["claude:p2"]!!
        val gate = sess.waiting!!.gate!!
        assertEquals(1800000540000L, gate.maxExpiresAtMs)
        assertTrue(gate.isExtendable)
        val fallback = sess.lastGateFallback!!
        assertEquals("g_old", fallback.gateId)
        assertEquals(dev.herdall.shared.model.GateFallbackReason.ANSWERED_ON_HOST, fallback.reasonKind)
        assertEquals(1799999990000L, fallback.atMs)
        assertEquals(dev.herdall.shared.model.ApprovalPostureKind.EDITS_AUTO, sess.approvalPosture!!.postureKind)
        assertEquals("Edits auto-approved", sess.approvalPosture!!.label)
        val resume = sess.quotaAutoResume!!
        assertEquals(dev.herdall.shared.model.QuotaAutoResumeState.FIRED, resume.stateKind)
        assertEquals("Resumed", resume.message)
        assertEquals(1799999000000L, resume.atMs)
    }

    @Test
    fun legacySessionWithoutPhase2FieldsDecodesWithNulls() {
        val store = A2uiStore()
        store.applyRawJson(phase2SessionJson(sessionExtras = ""))
        val sess = store.missionState.value.sessions["claude:p2"]
        assertNotNull(sess)
        val gate = sess.waiting!!.gate!!
        assertNull(gate.maxExpiresAtMs)
        assertFalse(gate.isExtendable)
        assertNull(sess.lastGateFallback)
        assertNull(sess.approvalPosture)
        assertNull(sess.quotaAutoResume)
    }

    @Test
    fun unknownFallbackReasonPostureAndAutoResumeStateKeepTheSession() {
        val extras = """,
                  "last_gate_fallback": { "gate_id": "g_old", "reason": "future_reason", "at_ms": 1799999990000 },
                  "approval_posture": { "posture": "future_posture", "label": "Future mode" },
                  "quota_auto_resume": { "state": "future_state", "at_ms": 1799999000000 }"""
        val store = A2uiStore()
        store.applyRawJson(phase2SessionJson(sessionExtras = extras))
        val sess = store.missionState.value.sessions["claude:p2"]
        assertNotNull(sess)
        assertEquals("future_reason", sess.lastGateFallback!!.reason)
        assertEquals(dev.herdall.shared.model.GateFallbackReason.UNKNOWN, sess.lastGateFallback!!.reasonKind)
        assertEquals(dev.herdall.shared.model.ApprovalPostureKind.UNKNOWN, sess.approvalPosture!!.postureKind)
        assertEquals("Future mode", sess.approvalPosture!!.label)
        assertEquals(dev.herdall.shared.model.QuotaAutoResumeState.UNKNOWN, sess.quotaAutoResume!!.stateKind)

        // The LAN and relay Json instances keep the raw strings too (no enum coercion).
        val fallbackJson = """{"gate_id":"g","reason":"future_reason","at_ms":1}"""
        val direct = HerdallClient().json
            .decodeFromString<dev.herdall.shared.model.GateFallbackInfo>(fallbackJson)
        assertEquals(dev.herdall.shared.model.GateFallbackReason.UNKNOWN, direct.reasonKind)
        val relay = dev.herdall.shared.relay.RelayStreamClient(stubCrypto()).json
            .decodeFromString<dev.herdall.shared.model.ApprovalPosture>("""{"posture":"future","label":"x"}""")
        assertEquals(dev.herdall.shared.model.ApprovalPostureKind.UNKNOWN, relay.postureKind)
    }

    @Test
    fun demoModeExtendGateMovesDeadlineByOneStepAndCapsAtMax() {
        val ctrl = HerdallController(storage = InMemoryHostConfigStorage())
        ctrl.enterDemoMode()
        val gate = ctrl.missionState.value.sessions["demo:langgraph"]!!.waiting!!.gate!!
        val cap = gate.maxExpiresAtMs!!
        assertTrue(gate.isExtendable)

        ctrl.extendGate(gate.gateId, gate.payloadDigest)
        val extended = ctrl.missionState.value.sessions["demo:langgraph"]!!.waiting!!.gate!!
        assertTrue(extended.expiresAtMs >= gate.expiresAtMs + 60_000L)
        assertTrue(extended.expiresAtMs <= cap)

        repeat(10) { ctrl.extendGate(gate.gateId, gate.payloadDigest) }
        val capped = ctrl.missionState.value.sessions["demo:langgraph"]!!.waiting!!.gate!!
        assertEquals(cap, capped.expiresAtMs)
        assertFalse(capped.isExtendable)
        assertTrue(ctrl.gateBusyIds.value.isEmpty())

        // The other demo fixtures for the approval flow are present.
        val gateway = ctrl.missionState.value.sessions["demo:gateway"]!!
        assertNull(gateway.waiting?.gate)
        assertEquals(dev.herdall.shared.model.GateFallbackReason.TIMEOUT, gateway.lastGateFallback!!.reasonKind)
        assertEquals(dev.herdall.shared.model.QuotaAutoResumeState.FIRED, gateway.quotaAutoResume!!.stateKind)
        assertTrue(ctrl.missionState.value.sessions["demo:ralph"]!!.isRemoteApprovalOff)
    }

    @Test
    fun extendGateOverRelayAppliesNewDeadlineAndUsesItsOwnBusySet() = kotlinx.coroutines.runBlocking {
        val relayCfg = PairedHostConfig(
            hostName = "Alexs-Mac",
            hosts = emptyList(),
            tlsPort = 0,
            fingerprintB64Url = encodeBase64UrlNoPad(ByteArray(32) { 0x11 }),
            deviceId = "dev-ext-1",
            deviceToken = "tok-ext-1",
            e2eeKeyB64Url = encodeBase64UrlNoPad(ByteArray(32) { 0x22 }),
            relayUrl = "https://relay.example.test",
            roomId = "room-ext-1",
            clientTicket = "ticket-ext-1",
        )
        val storage = InMemoryHostConfigStorage().apply { save(relayCfg) }
        val rpcLog = mutableListOf<String>()
        var failExtend = false
        val extendGateEntered = kotlinx.coroutines.CompletableDeferred<Unit>()
        val releaseExtend = kotlinx.coroutines.CompletableDeferred<Unit>()
        val fakeRelay = object : dev.herdall.shared.relay.RelayStreamClient(stubCrypto()) {
            override suspend fun streamOverRelay(
                config: PairedHostConfig,
                includeEnded: Boolean,
                getDetailSession: () -> String?,
                onHostOffline: () -> Unit,
                onSessionReady: (dev.herdall.shared.relay.RelaySessionHandle) -> Unit,
                onA2uiRawJson: (String) -> Unit,
                onCapabilities: (dev.herdall.shared.model.HostCapabilities) -> Unit,
            ) {
                onSessionReady(object : FakeRelayHandle() {
                    override suspend fun sendGateDecision(
                        gateId: String,
                        payloadDigest: String,
                        decision: GateDecision,
                        reason: String?,
                        answers: Map<String, String>?,
                        rememberForSession: Boolean,
                    ): Result<Unit> {
                        rpcLog.add("decide:$gateId:${decision.wireValue}")
                        return Result.success(Unit)
                    }

                    override suspend fun sendGateExtend(
                        gateId: String,
                        payloadDigest: String,
                    ): Result<dev.herdall.shared.model.GateExtendResponse> {
                        rpcLog.add("extend:$gateId:$payloadDigest")
                        if (!extendGateEntered.isCompleted) {
                            extendGateEntered.complete(Unit)
                            releaseExtend.await()
                        }
                        if (failExtend) return Result.failure(IllegalStateException("gate cannot be extended"))
                        return Result.success(
                            dev.herdall.shared.model.GateExtendResponse(
                                ok = true,
                                expiresAtMs = 1800000240000L,
                                maxExpiresAtMs = 1800000540000L,
                            )
                        )
                    }
                })
                onA2uiRawJson(
                    phase2SessionJson(
                        sessionExtras = "",
                        gateExtras = """,
                      "max_expires_at_ms": 1800000540000""",
                    )
                )
                kotlinx.coroutines.awaitCancellation()
            }
        }
        val controller = HerdallController(storage = storage, relayClient = fakeRelay)
        try {
            controller.start()
            kotlinx.coroutines.withTimeout(3_000L) {
                while (controller.missionState.value.sessions["claude:p2"] == null ||
                    controller.connectionState.value !is dev.herdall.shared.model.ConnectionState.Connected
                ) {
                    kotlinx.coroutines.delay(15L)
                }
            }

            controller.extendGate("g_p2", "d_p2")
            kotlinx.coroutines.withTimeout(3_000L) { extendGateEntered.await() }
            assertEquals(setOf("g_p2"), controller.gateExtendBusyIds.value)
            // A second tap while in flight is dropped; an Allow tap is NOT swallowed by the extend.
            controller.extendGate("g_p2", "d_p2")
            controller.decideGate("g_p2", "d_p2", GateDecision.ALLOW)
            kotlinx.coroutines.withTimeout(3_000L) {
                while ("decide:g_p2:allow" !in rpcLog) kotlinx.coroutines.delay(10L)
            }
            releaseExtend.complete(Unit)
            kotlinx.coroutines.withTimeout(3_000L) {
                while (controller.gateExtendBusyIds.value.isNotEmpty()) kotlinx.coroutines.delay(10L)
            }
            assertEquals(1, rpcLog.count { it.startsWith("extend:") })
            val gate = controller.missionState.value.sessions["claude:p2"]!!.waiting!!.gate!!
            assertEquals(1800000240000L, gate.expiresAtMs)
            assertEquals(1800000540000L, gate.maxExpiresAtMs)
            assertNull(controller.actionError.value)

            failExtend = true
            controller.extendGate("g_p2", "d_p2")
            kotlinx.coroutines.withTimeout(3_000L) {
                while (controller.actionError.value == null) kotlinx.coroutines.delay(10L)
            }
            assertEquals("gate cannot be extended", controller.actionError.value)
            kotlinx.coroutines.withTimeout(3_000L) {
                while (controller.gateExtendBusyIds.value.isNotEmpty()) kotlinx.coroutines.delay(10L)
            }
        } finally {
            controller.destroy()
        }
    }

    @Test
    fun gateExpiryPatchSurvivesLaterUnrelatedDataModelUpdates() {
        val store = A2uiStore()
        store.applyRawJson(
            phase2SessionJson(
                sessionExtras = "",
                gateExtras = """,
                      "max_expires_at_ms": 1800000540000""",
            )
        )
        store.setWatchedDetailSession("claude:p2")
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "session_detail:claude:p2",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "session": {
                    "session_key": "claude:p2",
                    "agent": "claude",
                    "project_name": "herdall",
                    "status": "waiting_input",
                    "last_event_at_ms": 1800000000000,
                    "waiting": {
                      "reason": "permission",
                      "since_ms": 1800000000000,
                      "gate": {
                        "gate_id": "g_p2",
                        "payload_digest": "d_p2",
                        "tool_name": "Bash",
                        "expires_at_ms": 1800000180000,
                        "max_expires_at_ms": 1800000540000,
                        "remote_allowed": true
                      }
                    }
                  },
                  "events": []
                }
              }
            }
            """.trimIndent()
        )

        // Another gate id or an earlier deadline changes nothing.
        assertFalse(store.applyGateExpiry("other", 1800000240000L, null))
        assertFalse(store.applyGateExpiry("g_p2", 1800000100000L, null))
        assertEquals(1800000180000L, store.missionState.value.sessions["claude:p2"]!!.waiting!!.gate!!.expiresAtMs)

        assertTrue(store.applyGateExpiry("g_p2", 1800000240000L, 1800000540000L))
        assertEquals(1800000240000L, store.missionState.value.sessions["claude:p2"]!!.waiting!!.gate!!.expiresAtMs)
        assertEquals(1800000240000L, store.detailState.value!!.session.waiting!!.gate!!.expiresAtMs)

        // An unrelated mission delta (another session) re-projects from the raw data model and
        // must keep the extended deadline rather than restoring the old one.
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "updateDataModel": {
                "surfaceId": "mission_control",
                "path": "/sessions/codex:other",
                "value": {
                  "session_key": "codex:other",
                  "agent": "codex",
                  "project_name": "other",
                  "status": "running",
                  "last_event_at_ms": 1800000001000
                }
              }
            }
            """.trimIndent()
        )
        val mission = store.missionState.value
        assertNotNull(mission.sessions["codex:other"])
        val gate = mission.sessions["claude:p2"]!!.waiting!!.gate!!
        assertEquals(1800000240000L, gate.expiresAtMs)
        assertEquals(1800000540000L, gate.maxExpiresAtMs)

        // Same for an unrelated detail delta.
        store.applyRawJson(
            """{"version":"1.0","updateDataModel":{"surfaceId":"session_detail:claude:p2","path":"/events","value":[]}}"""
        )
        assertEquals(1800000240000L, store.detailState.value!!.session.waiting!!.gate!!.expiresAtMs)

        // A stale reply never shortens the patched deadline.
        assertFalse(store.applyGateExpiry("g_p2", 1800000200000L, null))
        assertEquals(1800000240000L, store.missionState.value.sessions["claude:p2"]!!.waiting!!.gate!!.expiresAtMs)

        // The daemon's own data model stays authoritative once it lands.
        store.applyRawJson(
            """{"version":"1.0","updateDataModel":{"surfaceId":"mission_control","path":"/sessions/claude:p2/waiting/gate/expires_at_ms","value":1800000300000}}"""
        )
        assertEquals(1800000300000L, store.missionState.value.sessions["claude:p2"]!!.waiting!!.gate!!.expiresAtMs)
    }

    @Test
    fun relayHandleWithoutExtendSupportFailsInsteadOfHanging() = kotlinx.coroutines.runBlocking {
        val result = FakeRelayHandle().sendGateExtend("g", "d")
        assertTrue(result.isFailure)
    }

    @Test
    fun decodesPhase4ADiffPlanAdvisoriesFileDeltasAndHostPower() {
        val store = A2uiStore()
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "mission_control",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "host": {
                    "name": "Mac",
                    "daemon_epoch": "ep4a",
                    "seq": 3,
                    "version": "0.2.1",
                    "power": { "on_ac": true, "battery_pct": 88, "awake_guard_active": true, "updated_at_ms": 1800000000000 }
                  },
                  "summary": { "running": 0, "waiting": 1, "error": 0, "idle": 0, "stale": 0, "ended": 0, "total": 1 },
                  "attention": [],
                  "sessions": {
                    "claude:p4a": {
                      "session_key": "claude:p4a",
                      "agent": "claude",
                      "project_name": "herdall",
                      "status": "waiting_input",
                      "last_event_at_ms": 1800000000000,
                      "files_touched": ["src/gate.rs"],
                      "file_deltas": { "src/gate.rs": { "added": 21, "removed": 4 } },
                      "last_outcome_detail": "## Summary\n- Ready",
                      "advisories": [
                        {
                          "id": "file_collision:src/gate.rs",
                          "kind": "file_collision",
                          "severity": "critical",
                          "title": "File collision: src/gate.rs",
                          "detail": "Claude and Codex both edited src/gate.rs",
                          "related_sessions": ["codex:c1"],
                          "target_path": "src/gate.rs",
                          "since_ms": 1800000000000
                        }
                      ],
                      "waiting": {
                        "reason": "permission",
                        "tool_name": "Edit",
                        "since_ms": 1800000000000,
                        "gate": {
                          "gate_id": "g_4a",
                          "payload_digest": "deadbeef",
                          "tool_name": "Edit",
                          "command_preview": "Edit → src/gate.rs",
                          "expires_at_ms": 1800000060000,
                          "remote_allowed": true,
                          "kind": "file_edit",
                          "target_path": "src/gate.rs",
                          "diff_preview": "@@ -1,1 +1,2 @@\n-old\n+new",
                          "lines_added": 2,
                          "lines_removed": 1
                        }
                      }
                    }
                  },
                  "order": ["claude:p4a"]
                }
              }
            }
            """.trimIndent()
        )
        val state = store.missionState.value
        assertEquals(true, state.host.power?.awakeGuardActive)
        assertEquals(88, state.host.power?.batteryPct)

        val sess = state.sessions["claude:p4a"]!!
        assertEquals(21, sess.fileDeltas["src/gate.rs"]?.added)
        assertEquals(4, sess.fileDeltas["src/gate.rs"]?.removed)
        assertEquals("## Summary\n- Ready", sess.lastOutcomeDetail)
        assertEquals(1, sess.advisories.size)
        assertEquals(dev.herdall.shared.model.AdvisoryKind.FILE_COLLISION, sess.advisories[0].kind)

        val gate = sess.waiting?.gate!!
        assertEquals(dev.herdall.shared.model.GatePromptKind.FILE_EDIT, gate.kind)
        assertEquals("src/gate.rs", gate.targetPath)
        assertEquals(2, gate.linesAdded)
        assertTrue(gate.diffPreview?.contains("+new") == true)
        assertTrue(gate.contextualSteerChips.isNotEmpty())
    }

    @Test
    fun decodesPhase4BRiskQuestionsSessionRulesAndHealthAdvisories() {
        val store = A2uiStore()
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "mission_control",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "host": {"name": "Mac", "daemon_epoch": "ep4b", "seq": 1, "version": "0.2.1"},
                  "summary": {"running": 0, "waiting": 2, "error": 0, "idle": 0, "stale": 0, "ended": 0, "total": 2},
                  "attention": [],
                  "sessions": {
                    "claude:p4b": {
                      "session_key": "claude:p4b",
                      "agent": "claude",
                      "project_name": "herdall",
                      "status": "waiting_input",
                      "last_event_at_ms": 1800000000000,
                      "advisories": [
                        {
                          "id": "fix_loop:claude:p4b",
                          "kind": "fix_loop",
                          "severity": "critical",
                          "title": "Fix loop detected",
                          "detail": "Repeated failures",
                          "since_ms": 1800000000000
                        },
                        {
                          "id": "context_rot:claude:p4b",
                          "kind": "context_rot",
                          "severity": "warning",
                          "title": "Context rot risk",
                          "since_ms": 1800000000000
                        }
                      ],
                      "waiting": {
                        "reason": "question",
                        "tool_name": "AskUserQuestion",
                        "since_ms": 1800000000000,
                        "gate": {
                          "gate_id": "g_q4b",
                          "payload_digest": "cafebabe",
                          "tool_name": "AskUserQuestion",
                          "command_preview": "Pick database",
                          "expires_at_ms": 1800000060000,
                          "remote_allowed": true,
                          "kind": "question",
                          "risk_level": "high",
                          "risk_reasons": ["Destructive shell command"],
                          "session_rule_suggestion": "Bash:cargo test",
                          "questions": [
                            {
                              "header": "DB",
                              "question": "Which database?",
                              "multi_select": false,
                              "options": [
                                {"label": "SQLite", "description": "Embedded"},
                                {"label": "Postgres"}
                              ]
                            }
                          ]
                        }
                      }
                    },
                    "antigravity:ag4b": {
                      "session_key": "antigravity:ag4b",
                      "agent": "antigravity",
                      "project_name": "herdall",
                      "status": "waiting_input",
                      "last_event_at_ms": 1800000000000,
                      "waiting": {
                        "reason": "question",
                        "tool_name": "ask_question",
                        "since_ms": 1800000000000,
                        "questions": [
                          {
                            "header": "Target",
                            "question": "Choose environments",
                            "multi_select": true,
                            "options": [{"label": "Dev"}, {"label": "Staging"}]
                          }
                        ]
                      }
                    }
                  },
                  "order": ["claude:p4b", "antigravity:ag4b"]
                }
              }
            }
            """.trimIndent()
        )
        val state = store.missionState.value
        val sess = state.sessions["claude:p4b"]!!
        assertEquals(2, sess.advisories.size)
        assertEquals(dev.herdall.shared.model.AdvisoryKind.FIX_LOOP, sess.advisories[0].kind)
        assertEquals(dev.herdall.shared.model.AdvisoryKind.CONTEXT_ROT, sess.advisories[1].kind)

        val gate = sess.waiting?.gate!!
        assertEquals(dev.herdall.shared.model.GateRiskLevel.HIGH, gate.riskLevel)
        assertEquals(listOf("Destructive shell command"), gate.riskReasons)
        assertEquals("Bash:cargo test", gate.sessionRuleSuggestion)
        assertEquals(1, gate.questions.size)
        assertEquals(2, gate.questions[0].options.size)

        val passive = state.sessions["antigravity:ag4b"]!!
        assertEquals(null, passive.waiting?.gate)
        assertEquals(1, passive.waiting?.questions?.size)
        assertEquals(true, passive.waiting?.questions?.get(0)?.multiSelect)
    }

    @Test
    fun decodesPhase5SteeringWatchedAndSynthesizesCatchUpDigest() {
        val store = A2uiStore()
        store.applyRawJson(
            """
            {
              "version": "1.0",
              "createSurface": {
                "surfaceId": "mission_control",
                "catalogId": "https://herdall.dev/a2ui/v1_0/catalog.json",
                "dataModel": {
                  "host": {"name": "Mac", "daemon_epoch": "ep5", "seq": 1, "version": "0.2.1"},
                  "summary": {"running": 1, "waiting": 0, "error": 0, "idle": 1, "stale": 0, "ended": 0, "total": 2},
                  "attention": [],
                  "sessions": {
                    "claude:p5": {
                      "session_key": "claude:p5",
                      "agent": "claude",
                      "project_name": "herdall",
                      "status": "running",
                      "last_event_at_ms": 1800000000000,
                      "pending_steering_count": 2,
                      "brake_pending": true,
                      "last_steering_delivered_at_ms": 1799999990000,
                      "watched": true
                    },
                    "codex:p5-done": {
                      "session_key": "codex:p5-done",
                      "agent": "codex",
                      "project_name": "backend",
                      "status": "idle",
                      "last_event_at_ms": 1800000000000,
                      "last_turn_duration_ms": 95000,
                      "files_touched": ["src/a.rs", "src/b.rs"]
                    }
                  },
                  "order": ["claude:p5", "codex:p5-done"]
                }
              }
            }
            """.trimIndent()
        )
        val state = store.missionState.value
        val s1 = state.sessions["claude:p5"]!!
        assertEquals(2, s1.pendingSteeringCount)
        assertEquals(true, s1.brakePending)
        assertEquals(1799999990000L, s1.lastSteeringDeliveredAtMs)
        assertEquals(true, s1.watched)

        val digest = dev.herdall.shared.model.CatchUpDigest.synthesize(
            sessions = state.sessions.values,
            sinceMs = 1799999000000L,
            nowMs = 1800000050000L,
        )
        assertTrue(digest.hasNoteworthyActivity)
        assertEquals(1, digest.completedTurns)
        assertEquals(2, digest.filesTouchedCount)
    }

    @Test
    fun phase6AirDropChunkingStaysUnderRelayFrameCap() {
        val sample = ByteArray(350_000) { (it % 251).toByte() }
        val chunks = dev.herdall.shared.controller.HerdallController.chunkRawBytes(sample)
        assertEquals(25, chunks.size)
        val maxRelayClientFrameBytes = 32 * 1024
        for (chunk in chunks) {
            assertTrue(chunk.size <= dev.herdall.shared.controller.HerdallController.RELAY_INBOX_RAW_CHUNK_BYTES)
            // Verify double-base64url expansion (inner data_b64 + outer AES-GCM c2h envelope) stays < 32 KiB
            val innerDataB64Len = dev.herdall.shared.relay.Base64Url.encode(chunk).length
            val innerJsonMaxLen = innerDataB64Len + 700 // session_key + 500-char caption + metadata
            val outerCipherBytes = innerJsonMaxLen + 28 // 12B nonce + 16B GCM tag
            val outerB64Len = ((outerCipherBytes + 2) / 3) * 4
            val outerFrameLen = outerB64Len + 32 // {"t":"c2h","e":"..."}
            assertTrue(
                outerFrameLen < maxRelayClientFrameBytes,
                "Outer C2H frame ($outerFrameLen) must stay under 32 KiB Relay cap",
            )
        }
        // Full 2 MiB max image must fit within daemon MAX_INBOX_CHUNKS_PER_TRANSFER = 160
        val maxImageChunks = dev.herdall.shared.controller.HerdallController.chunkRawBytes(
            ByteArray(dev.herdall.shared.controller.HerdallController.MAX_MOBILE_INBOX_BYTES)
        )
        assertTrue(maxImageChunks.size <= 160, "2 MiB image produced ${maxImageChunks.size} chunks (> 160)")

        val reassembled = ByteArray(chunks.sumOf { it.size })
        var pos = 0
        for (c in chunks) {
            c.copyInto(reassembled, pos)
            pos += c.size
        }
        assertTrue(sample.contentEquals(reassembled))
    }

    @Test
    fun androidFcmAlertPayloadDecodesOptionalGateAndBrandFieldsAndCoercesInputValues() {
        val withGateAndBrand = dev.herdall.shared.relay.RelayEnvelopeCodec.fcmJson
            .decodeFromString<dev.herdall.shared.relay.AndroidFcmAlertPayload>(
                """{"title":"herdall · Approve","body":"Approve Bash","session_key":"grok:s1","status":"waiting_input","since_ms":1800000000000,"is_completion":false,"gate_id":"g_99","payload_digest":"dig_99","agent":"grok","surface":"ide","harness_name":"Cursor","subtitle":"Cursor"}"""
            )
        assertEquals("g_99", withGateAndBrand.gateId)
        assertEquals("dig_99", withGateAndBrand.payloadDigest)
        assertEquals("grok", withGateAndBrand.agent)
        assertEquals("ide", withGateAndBrand.surface)
        assertEquals("Cursor", withGateAndBrand.harnessName)
        assertEquals("Cursor", withGateAndBrand.subtitle)

        val legacyWithCoercedNull = dev.herdall.shared.relay.RelayEnvelopeCodec.fcmJson
            .decodeFromString<dev.herdall.shared.relay.AndroidFcmAlertPayload>(
                """{"title":"herdall · Done","body":"Turn finished","session_key":"claude:s1","status":"idle","since_ms":1800000000000,"is_completion":null}"""
            )
        assertEquals(false, legacyWithCoercedNull.isCompletion)
        assertEquals(null, legacyWithCoercedNull.gateId)
        assertEquals(null, legacyWithCoercedNull.payloadDigest)
        assertEquals(null, legacyWithCoercedNull.agent)
        assertEquals(null, legacyWithCoercedNull.surface)
        assertEquals(null, legacyWithCoercedNull.harnessName)
        assertEquals(null, legacyWithCoercedNull.subtitle)

        // Verify unknown enum coercion across HerdallClient and RelayStreamClient Json instances
        val unknownEnumAdvisoryJson = """{"id":"adv-future","kind":"future_advisory_kind","severity":"future_severity","title":"Future warning"}"""
        val directAdvisory = dev.herdall.shared.net.HerdallClient().json
            .decodeFromString<dev.herdall.shared.model.SessionAdvisory>(unknownEnumAdvisoryJson)
        assertEquals(dev.herdall.shared.model.AdvisoryKind.REPO_CONCURRENT_EDIT, directAdvisory.kind)
        assertEquals(dev.herdall.shared.model.AdvisorySeverity.WARNING, directAdvisory.severity)

        val stubCrypto = object : dev.herdall.shared.crypto.PlatformCrypto {
            override fun sha256(data: ByteArray): ByteArray = ByteArray(32)
            override fun hmacSha256(key: ByteArray, data: ByteArray): ByteArray = ByteArray(32)
            override fun hkdfSha256(ikm: ByteArray, salt: ByteArray, info: ByteArray, length: Int): ByteArray = ByteArray(length)
            override fun encryptAesGcm(key32: ByteArray, nonce12: ByteArray, plaintext: ByteArray, aad: ByteArray): ByteArray = ByteArray(0)
            override fun decryptAesGcm(key32: ByteArray, nonce12: ByteArray, ciphertextAndTag: ByteArray, aad: ByteArray): ByteArray? = null
            override fun generateP256KeyPair(): dev.herdall.shared.crypto.P256KeyPair =
                dev.herdall.shared.crypto.P256KeyPair(ByteArray(32), ByteArray(65))
            override fun ecdhP256(privateKeyBytes: ByteArray, peerPublicKey65: ByteArray): ByteArray? = null
            override fun randomBytes(count: Int): ByteArray = ByteArray(count)
        }
        val relayAdvisory = dev.herdall.shared.relay.RelayStreamClient(stubCrypto).json
            .decodeFromString<dev.herdall.shared.model.SessionAdvisory>(unknownEnumAdvisoryJson)
        assertEquals(dev.herdall.shared.model.AdvisoryKind.REPO_CONCURRENT_EDIT, relayAdvisory.kind)
        assertEquals(dev.herdall.shared.model.AdvisorySeverity.WARNING, relayAdvisory.severity)
    }

    @Test
    fun phase6RelayChunkPipelineBoundsConcurrencyReassemblesAndAbortsFastOnError() = kotlinx.coroutines.test.runTest {
        val sample = ByteArray(140_000) { ((it * 31) % 251).toByte() }
        val chunks = dev.herdall.shared.controller.HerdallController.chunkRawBytes(sample)
        assertEquals(10, chunks.size)

        val received = mutableMapOf<Int, ByteArray>()
        val captions = mutableMapOf<Int, String?>()
        var currentInFlight = 0
        var peakInFlight = 0
        val guard = kotlinx.coroutines.sync.Mutex()

        val err = dev.herdall.shared.controller.HerdallController.uploadRelayChunksPipelined(
            chunks = chunks,
            caption = "Red circle around nav bar",
            maxInFlight = 4,
        ) { idx, total, dataB64, chunkCaption ->
            assertEquals(10, total)
            guard.withLock {
                currentInFlight += 1
                if (currentInFlight > peakInFlight) peakInFlight = currentInFlight
            }
            kotlinx.coroutines.delay(10L)
            guard.withLock {
                received[idx] = dev.herdall.shared.relay.Base64Url.decode(dataB64)!!
                captions[idx] = chunkCaption
                currentInFlight -= 1
            }
            Result.success(Unit)
        }

        assertEquals(null, err)
        assertTrue(peakInFlight in 2..4, "Expected bounded pipelining 2..4, got $peakInFlight")
        assertEquals(10, received.size)
        assertEquals("Red circle around nav bar", captions[0])
        for (i in 1 until 10) assertEquals(null, captions[i])
        val rebuilt = ByteArray(sample.size)
        var offset = 0
        for (i in 0 until 10) {
            val part = received[i]!!
            part.copyInto(rebuilt, offset)
            offset += part.size
        }
        assertTrue(sample.contentEquals(rebuilt))

        // Failure on chunk 2 aborts remaining chunks promptly
        var startedCount = 0
        val failErr = dev.herdall.shared.controller.HerdallController.uploadRelayChunksPipelined(
            chunks = chunks,
            caption = null,
            maxInFlight = 4,
        ) { idx, _, _, _ ->
            guard.withLock { startedCount += 1 }
            if (idx == 2) {
                Result.failure(IllegalStateException("chunk_2_boom"))
            } else {
                kotlinx.coroutines.delay(500L)
                Result.success(Unit)
            }
        }
        assertEquals("chunk_2_boom", failErr?.message)
        assertTrue(startedCount <= 5, "Abort should stop scheduling remaining chunks (started=$startedCount)")
    }

    @Test
    fun backgroundMuteAndDeferSucceedInDemoModeAndRejectBlankInputs() = kotlinx.coroutines.test.runTest {
        val memStorage = object : dev.herdall.shared.storage.HostConfigStorage {
            private var cfg: dev.herdall.shared.model.PairedHostConfig? = null
            override fun load() = cfg
            override fun save(config: dev.herdall.shared.model.PairedHostConfig) { cfg = config }
            override fun clear() { cfg = null }
        }
        val controller = dev.herdall.shared.controller.HerdallController(storage = memStorage)
        try {
            assertEquals(false, controller.muteSessionBackground(""))
            assertEquals(false, controller.deferGateBackground("", "dig"))
            assertEquals(false, controller.deferGateBackground("g1", ""))
            // Unpaired returns false cleanly without throwing
            assertEquals(false, controller.muteSessionBackground("claude:s1"))

            controller.enterDemoMode()
            val firstSession = controller.missionState.value.stageSessions.first()
            assertEquals(true, controller.muteSessionBackground(firstSession.sessionKey, muted = true))
            assertEquals(true, controller.missionState.value.sessions[firstSession.sessionKey]?.muted)

            val gatedSession = controller.missionState.value.sessions.values.firstOrNull { it.waiting?.gate != null }
            if (gatedSession != null) {
                val gate = gatedSession.waiting!!.gate!!
                assertEquals(true, controller.deferGateBackground(gate.gateId, gate.payloadDigest))
                assertEquals(null, controller.missionState.value.sessions[gatedSession.sessionKey]?.waiting?.gate)
            }
        } finally {
            controller.destroy()
        }
    }

    private fun stubCrypto(): dev.herdall.shared.crypto.PlatformCrypto =
        object : dev.herdall.shared.crypto.PlatformCrypto {
            override fun encryptAesGcm(key: ByteArray, nonce: ByteArray, plaintext: ByteArray, aad: ByteArray) = ByteArray(16)
            override fun decryptAesGcm(key: ByteArray, nonce: ByteArray, ciphertextAndTag: ByteArray, aad: ByteArray) = ByteArray(0)
            override fun hmacSha256(key: ByteArray, data: ByteArray) = ByteArray(32)
            override fun hkdfSha256(ikm: ByteArray, salt: ByteArray, info: ByteArray, length: Int) = ByteArray(length)
            override fun sha256(data: ByteArray) = ByteArray(32)
            override fun randomBytes(length: Int) = ByteArray(length)
            override fun generateP256KeyPair() = dev.herdall.shared.crypto.P256KeyPair(ByteArray(32), ByteArray(65))
            override fun ecdhP256(privateKeyBytes: ByteArray, peerPublicKey65: ByteArray) = ByteArray(32)
        }

    private open class FakeRelayHandle : dev.herdall.shared.relay.RelaySessionHandle {
        override suspend fun sendDetailWatch(sessionKey: String?) = true
        override suspend fun sendAction(surfaceId: String?, function: String, sessionKey: String) = Result.success(Unit)
        override suspend fun sendPushTokens(request: dev.herdall.shared.net.PushTokensRequest) = Result.success(Unit)
        override suspend fun sendGateDecision(
            gateId: String,
            payloadDigest: String,
            decision: GateDecision,
            reason: String?,
            answers: Map<String, String>?,
            rememberForSession: Boolean,
        ) = Result.success(Unit)
        override suspend fun sendSteeringEnqueue(sessionKey: String, mode: dev.herdall.shared.model.SteeringMode, text: String) = Result.success(Unit)
        override suspend fun sendSteeringCancel(sessionKey: String, noteId: String?) = Result.success(Unit)
        override suspend fun sendSteeringBrake(sessionKey: String, reason: String?) = Result.success(Unit)
        override suspend fun sendInboxChunk(
            transferId: String,
            sessionKey: String,
            chunkIndex: Int,
            totalChunks: Int,
            dataB64: String,
            caption: String?,
        ) = Result.success(Unit)
        override suspend fun sendHandoffLaunch(sessionKey: String, targetAgent: AgentKind) = Result.success(Unit)
        override suspend fun fetchHandoff(sessionKey: String?, targetAgent: AgentKind?) =
            Result.failure<dev.herdall.shared.model.HandoffResponse>(IllegalStateException("unused"))
        override suspend fun fetchFilePreview(sessionKey: String, path: String, mode: String) =
            dev.herdall.shared.model.FilePreviewResponse(ok = false, path = path, errorCode = "unused")
    }

    @Test
    fun backgroundRpcExercisesOneShotRelayOfflineDropStaleFallbackAndRevocation() = kotlinx.coroutines.runBlocking {
        val relayCfg = PairedHostConfig(
            hostName = "Alexs-Mac",
            hosts = listOf("192.168.1.50"),
            tlsPort = 7338,
            fingerprintB64Url = encodeBase64UrlNoPad(ByteArray(32) { 0x11 }),
            deviceId = "dev-bg-1",
            deviceToken = "tok-bg-1",
            e2eeKeyB64Url = encodeBase64UrlNoPad(ByteArray(32) { 0x22 }),
            relayUrl = "https://relay.example.test",
            roomId = "room-bg-1",
            clientTicket = "ticket-bg-1",
        )
        val storage = InMemoryHostConfigStorage().apply { save(relayCfg) }

        val offlineLanClient = object : HerdallClient() {
            override suspend fun probeHealth(config: PairedHostConfig, host: String, timeoutMs: Long) =
                dev.herdall.shared.net.DirectProbeResult.Unreachable("5g_no_lan")
        }

        // 1. One-shot Relay delivers Mute & Defer cleanly and cancels stream without leaking coroutines
        val rpcLog = mutableListOf<String>()
        var cancelledCount = 0
        var mode = "ok"
        var callCount = 0
        val fakeRelay = object : dev.herdall.shared.relay.RelayStreamClient(stubCrypto()) {
            override suspend fun streamOverRelay(
                config: PairedHostConfig,
                includeEnded: Boolean,
                getDetailSession: () -> String?,
                onHostOffline: () -> Unit,
                onSessionReady: (dev.herdall.shared.relay.RelaySessionHandle) -> Unit,
                onA2uiRawJson: (String) -> Unit,
                onCapabilities: (dev.herdall.shared.model.HostCapabilities) -> Unit,
            ) {
                val thisCall = ++callCount
                try {
                    when (mode) {
                        "offline" -> {
                            onHostOffline()
                            kotlinx.coroutines.awaitCancellation()
                        }
                        "drop" -> {
                            throw IllegalStateException("ws_reset_mid_rpc")
                        }
                        "revoked" -> {
                            throw dev.herdall.shared.net.DeviceRevokedException("revoked_by_host")
                        }
                        "stale_then_ok" -> {
                            if (thisCall == 1) {
                                // Foreground stream gives a stale handle that always fails
                                onSessionReady(object : FakeRelayHandle() {
                                    override suspend fun sendGateDecision(
                                        gateId: String,
                                        payloadDigest: String,
                                        decision: GateDecision,
                                        reason: String?,
                                        answers: Map<String, String>?,
                                        rememberForSession: Boolean,
                                    ) = Result.failure<Unit>(IllegalStateException("frozen_bg_socket"))
                                })
                                kotlinx.coroutines.awaitCancellation()
                            } else {
                                onSessionReady(object : FakeRelayHandle() {
                                    override suspend fun sendGateDecision(
                                        gateId: String,
                                        payloadDigest: String,
                                        decision: GateDecision,
                                        reason: String?,
                                        answers: Map<String, String>?,
                                        rememberForSession: Boolean,
                                    ): Result<Unit> {
                                        rpcLog.add("fallback_defer:$gateId:${decision.wireValue}")
                                        return Result.success(Unit)
                                    }
                                })
                                kotlinx.coroutines.awaitCancellation()
                            }
                        }
                        else -> {
                            onSessionReady(object : FakeRelayHandle() {
                                override suspend fun sendAction(surfaceId: String?, function: String, sessionKey: String): Result<Unit> {
                                    rpcLog.add("action:$function:$sessionKey")
                                    return Result.success(Unit)
                                }
                                override suspend fun sendGateDecision(
                                    gateId: String,
                                    payloadDigest: String,
                                    decision: GateDecision,
                                    reason: String?,
                                    answers: Map<String, String>?,
                                    rememberForSession: Boolean,
                                ): Result<Unit> {
                                    rpcLog.add("gate:$gateId:$payloadDigest:${decision.wireValue}")
                                    return Result.success(Unit)
                                }
                            })
                            kotlinx.coroutines.awaitCancellation()
                        }
                    }
                } catch (ce: kotlinx.coroutines.CancellationException) {
                    cancelledCount += 1
                    throw ce
                }
            }
        }

        val controller = HerdallController(
            storage = storage,
            client = offlineLanClient,
            relayClient = fakeRelay,
        )
        try {
            assertTrue(controller.muteSessionBackground("claude:bg1", muted = true))
            assertTrue(controller.deferGateBackground("g-bg-1", "dig-bg-1"))
            assertEquals(listOf("action:mute_session:claude:bg1", "gate:g-bg-1:dig-bg-1:defer"), rpcLog)
            assertTrue(controller.gateBusyIds.value.isEmpty())

            // Wait briefly for cancelled jobs to run catch blocks
            kotlinx.coroutines.delay(50L)
            assertEquals(2, cancelledCount)

            // 2. Host offline fails fast cleanly without hanging or leaving gateBusyIds dirty
            mode = "offline"
            assertFalse(controller.deferGateBackground("g-off", "dig-off"))
            assertTrue(controller.gateBusyIds.value.isEmpty())

            // 3. Socket drop mid-RPC returns false cleanly and leaves gateBusyIds clear
            mode = "drop"
            assertFalse(controller.deferGateBackground("g-drop", "dig-drop"))
            assertTrue(controller.gateBusyIds.value.isEmpty())

            // 4. Stale/frozen live transport falls back to one-shot Relay and SUCCEEDS!
            mode = "stale_then_ok"
            callCount = 0
            controller.start()
            kotlinx.coroutines.withTimeout(3_000L) {
                while (controller.connectionState.value !is dev.herdall.shared.model.ConnectionState.Connected) {
                    kotlinx.coroutines.delay(15L)
                }
            }
            assertTrue(controller.deferGateBackground("g-stale", "dig-stale"))
            assertTrue("fallback_defer:g-stale:defer" in rpcLog)
            controller.stop()

            // 5. Cryptographic revocation transitions state to Revoked
            mode = "revoked"
            assertFalse(controller.muteSessionBackground("claude:rev", muted = true))
            assertTrue(controller.connectionState.value is dev.herdall.shared.model.ConnectionState.Revoked)
        } finally {
            controller.destroy()
        }
    }

    @Test
    fun coldStartInboxAwaitsRelayCapsCaptionHandlesMidFlightErrorAndRetriesFreshTransfer() = kotlinx.coroutines.runBlocking {
        val relayCfg = PairedHostConfig(
            hostName = "Alexs-Mac",
            hosts = emptyList(),
            tlsPort = 7338,
            fingerprintB64Url = encodeBase64UrlNoPad(ByteArray(32) { 0x33 }),
            deviceId = "dev-inbox-1",
            deviceToken = "tok-inbox-1",
            e2eeKeyB64Url = encodeBase64UrlNoPad(ByteArray(32) { 0x44 }),
            relayUrl = "https://relay.example.test",
            roomId = "room-inbox-1",
            clientTicket = "ticket-inbox-1",
        )
        val storage = InMemoryHostConfigStorage().apply { save(relayCfg) }
        val mu = kotlinx.coroutines.sync.Mutex()
        val seenTransfers = mutableMapOf<String, MutableSet<Int>>()
        var capturedChunk0Caption: String? = null
        var failChunk3OnTransfer: String? = null
        var shouldFailNextTransferChunk3 = false

        val fakeRelay = object : dev.herdall.shared.relay.RelayStreamClient(stubCrypto()) {
            override suspend fun streamOverRelay(
                config: PairedHostConfig,
                includeEnded: Boolean,
                getDetailSession: () -> String?,
                onHostOffline: () -> Unit,
                onSessionReady: (dev.herdall.shared.relay.RelaySessionHandle) -> Unit,
                onA2uiRawJson: (String) -> Unit,
                onCapabilities: (dev.herdall.shared.model.HostCapabilities) -> Unit,
            ) {
                // Simulate cold-start handshake latency
                kotlinx.coroutines.delay(120L)
                onCapabilities(dev.herdall.shared.model.HostCapabilities(inboxEnabled = true))
                onSessionReady(object : FakeRelayHandle() {
                    override suspend fun sendInboxChunk(
                        transferId: String,
                        sessionKey: String,
                        chunkIndex: Int,
                        totalChunks: Int,
                        dataB64: String,
                        caption: String?,
                    ): Result<Unit> {
                        val failThis = mu.withLock {
                            if (shouldFailNextTransferChunk3 && failChunk3OnTransfer == null) {
                                failChunk3OnTransfer = transferId
                            }
                            if (chunkIndex == 0 && caption != null) {
                                capturedChunk0Caption = caption
                            }
                            seenTransfers.getOrPut(transferId) { mutableSetOf() }.add(chunkIndex)
                            failChunk3OnTransfer == transferId && chunkIndex == 3
                        }
                        kotlinx.coroutines.delay(5L)
                        return if (failThis) {
                            Result.failure(IllegalStateException("relay_chunk_3_failed"))
                        } else {
                            Result.success(Unit)
                        }
                    }
                })
                kotlinx.coroutines.awaitCancellation()
            }
        }

        val controller = HerdallController(
            storage = storage,
            client = HerdallClient(),
            relayClient = fakeRelay,
        )
        try {
            // 1. Cold-start: start() is still connecting while uploadInboxImage fires immediately
            controller.start()
            val sample350k = ByteArray(350 * 1024) { (it % 251).toByte() }
            val oversizedCaption = "X".repeat(800)
            controller.uploadInboxImage("claude:s1", sample350k, oversizedCaption)

            kotlinx.coroutines.withTimeout(5_000L) {
                while (controller.inboxBusy.value || controller.inboxNotice.value == null) {
                    kotlinx.coroutines.delay(15L)
                }
            }
            assertNull(controller.actionError.value)
            assertEquals("Screenshot sent to computer", controller.inboxNotice.value)
            assertEquals(500, capturedChunk0Caption?.length)
            assertEquals(1, seenTransfers.size)
            assertEquals(25, seenTransfers.values.first().size)

            // 2. Mid-flight chunk 3 of 25 fails -> aborts, surfaces error once, resets inboxBusy=false
            shouldFailNextTransferChunk3 = true
            controller.clearInboxNotice()
            controller.uploadInboxImage("claude:s1", sample350k, "Retry test")
            kotlinx.coroutines.withTimeout(5_000L) {
                while (controller.inboxBusy.value || controller.actionError.value == null) {
                    kotlinx.coroutines.delay(15L)
                }
            }
            assertEquals("relay_chunk_3_failed", controller.actionError.value)
            assertTrue(controller.canRetryActionError.value)
            assertFalse(controller.inboxBusy.value)
            val failedTransferId = failChunk3OnTransfer
            assertNotNull(failedTransferId)

            // 3. Subsequent retry creates a FRESH transferId and completes all 25 chunks cleanly
            shouldFailNextTransferChunk3 = false
            controller.clearError()
            controller.uploadInboxImage("claude:s1", sample350k, "Retry succeeded")
            kotlinx.coroutines.withTimeout(5_000L) {
                while (controller.inboxBusy.value || controller.inboxNotice.value == null) {
                    kotlinx.coroutines.delay(15L)
                }
            }
            assertNull(controller.actionError.value)
            assertEquals("Screenshot sent to computer", controller.inboxNotice.value)
            assertEquals(3, seenTransfers.size)
            val retryTransferId = seenTransfers.keys.last()
            assertTrue(retryTransferId != failedTransferId)
            assertEquals(25, seenTransfers[retryTransferId]?.size)
        } finally {
            controller.destroy()
        }
    }

    @Test
    fun legacyLanOnlyPairingHydratesHostCapabilitiesFromHealthProbe() = kotlinx.coroutines.runBlocking {
        val lanOnlyCfg = PairedHostConfig(
            hostName = "LanMac",
            hosts = listOf("192.168.1.42"),
            tlsPort = 7338,
            fingerprintB64Url = encodeBase64UrlNoPad(ByteArray(32) { 0x55 }),
            deviceId = "dev-lan-1",
            deviceToken = "tok-lan-1",
            e2eeKeyB64Url = null,
            relayUrl = null,
            roomId = null,
            clientTicket = null,
        )
        val storage = InMemoryHostConfigStorage().apply { save(lanOnlyCfg) }
        val fakeDirectClient = object : HerdallClient() {
            override suspend fun probeHealth(config: PairedHostConfig, host: String, timeoutMs: Long) =
                dev.herdall.shared.net.DirectProbeResult.Reachable(
                    host = host,
                    capabilities = dev.herdall.shared.model.HostCapabilities(
                        gateEnabled = true,
                        canApprove = true,
                        steeringEnabled = true,
                        canSteer = true,
                        inboxEnabled = true,
                        remoteHandoffEnabled = true,
                    ),
                )

            override suspend fun streamA2ui(
                config: PairedHostConfig,
                host: String,
                includeEnded: Boolean,
                detailSession: String?,
                lastEventId: String?,
                connectWatchdogMs: Long,
                onConnected: () -> Unit,
                onFrame: suspend (dev.herdall.shared.net.SseFrame) -> Unit,
            ) {
                onConnected()
                kotlinx.coroutines.awaitCancellation()
            }
        }

        val controller = HerdallController(
            storage = storage,
            client = fakeDirectClient,
            relayClient = null,
        )
        try {
            assertFalse(controller.hostCapabilities.value.inboxEnabled)
            controller.start()
            kotlinx.coroutines.withTimeout(3_000L) {
                while (controller.connectionState.value !is dev.herdall.shared.model.ConnectionState.Connected) {
                    kotlinx.coroutines.delay(15L)
                }
            }
            assertTrue(controller.hostCapabilities.value.inboxEnabled)
            assertTrue(controller.hostCapabilities.value.canApprove)
            assertTrue(controller.hostCapabilities.value.canSteer)
            assertTrue(controller.hostCapabilities.value.remoteHandoffEnabled)
        } finally {
            controller.destroy()
        }
    }

    @Test
    fun phase2InboxIncludesErrorsPreservesStableOrderChecksInlineEligibilityAndSeenOutcomes() {
        val waitOldLow = dev.herdall.shared.model.SessionSnapshot(
            sessionKey = "wait:old-low",
            agent = dev.herdall.shared.model.AgentKind.CLAUDE,
            projectName = "herdall-mobile",
            status = dev.herdall.shared.model.SessionStatus.WAITING_INPUT,
            lastEventAtMs = 5_000L,
            waiting = dev.herdall.shared.model.WaitingState(
                reason = dev.herdall.shared.model.WaitReason.PERMISSION,
                sinceMs = 1_000L,
                gate = dev.herdall.shared.model.PendingGateInfo(
                    gateId = "g-low",
                    payloadDigest = "d-low",
                    toolName = "Edit",
                    commandPreview = "Edit README.md (+4 lines)",
                    remoteAllowed = true,
                    kind = dev.herdall.shared.model.GatePromptKind.FILE_EDIT,
                    riskLevel = dev.herdall.shared.model.GateRiskLevel.LOW,
                ),
            ),
        )
        val waitNewHigh = dev.herdall.shared.model.SessionSnapshot(
            sessionKey = "wait:new-high",
            agent = dev.herdall.shared.model.AgentKind.GEMINI,
            projectName = "infra",
            status = dev.herdall.shared.model.SessionStatus.WAITING_INPUT,
            lastEventAtMs = 6_000L,
            waiting = dev.herdall.shared.model.WaitingState(
                reason = dev.herdall.shared.model.WaitReason.PERMISSION,
                sinceMs = 2_000L,
                gate = dev.herdall.shared.model.PendingGateInfo(
                    gateId = "g-high",
                    payloadDigest = "d-high",
                    toolName = "Bash",
                    commandPreview = "rm -rf build/cache",
                    remoteAllowed = true,
                    kind = dev.herdall.shared.model.GatePromptKind.COMMAND,
                    riskLevel = dev.herdall.shared.model.GateRiskLevel.HIGH,
                ),
            ),
        )
        val waitMultilineLow = waitOldLow.copy(
            sessionKey = "wait:multiline",
            waiting = waitOldLow.waiting!!.copy(
                sinceMs = 3_000L,
                gate = waitOldLow.waiting!!.gate!!.copy(
                    gateId = "g-multi",
                    commandPreview = "line 1\nline 2",
                ),
            ),
        )
        val waitMutedLow = waitOldLow.copy(sessionKey = "wait:muted", muted = true)
        val waitQuestionLow = waitOldLow.copy(
            sessionKey = "wait:q",
            waiting = waitOldLow.waiting!!.copy(
                gate = waitOldLow.waiting!!.gate!!.copy(
                    questions = listOf(dev.herdall.shared.model.GateQuestionItem(question = "Pick?")),
                ),
            ),
        )
        val waitPlanLow = waitOldLow.copy(
            sessionKey = "wait:plan",
            waiting = waitOldLow.waiting!!.copy(
                gate = waitOldLow.waiting!!.gate!!.copy(kind = dev.herdall.shared.model.GatePromptKind.PLAN_APPROVAL),
            ),
        )
        val waitNoRemoteLow = waitOldLow.copy(
            sessionKey = "wait:noremote",
            waiting = waitOldLow.waiting!!.copy(
                gate = waitOldLow.waiting!!.gate!!.copy(remoteAllowed = false),
            ),
        )
        val errSess = dev.herdall.shared.model.SessionSnapshot(
            sessionKey = "err:429",
            agent = dev.herdall.shared.model.AgentKind.GROK,
            projectName = "search",
            status = dev.herdall.shared.model.SessionStatus.ERROR,
            lastError = "HTTP 429 rate limit",
            lastEventAtMs = 4_000L,
        )
        val runSess = dev.herdall.shared.model.SessionSnapshot(
            sessionKey = "run:live",
            agent = dev.herdall.shared.model.AgentKind.CODEX,
            projectName = "payments",
            status = dev.herdall.shared.model.SessionStatus.RUNNING,
            lastEventAtMs = 7_000L,
        )
        val doneSess = dev.herdall.shared.model.SessionSnapshot(
            sessionKey = "idle:done",
            agent = dev.herdall.shared.model.AgentKind.ANTIGRAVITY,
            projectName = "herdall",
            status = dev.herdall.shared.model.SessionStatus.IDLE,
            lastOutcomePreview = "All tests passed.",
            lastEventAtMs = 8_000L,
        )

        assertTrue(dev.herdall.shared.model.isLowRiskInlineEligible(waitOldLow))
        assertFalse(dev.herdall.shared.model.isLowRiskInlineEligible(waitNewHigh))
        assertFalse(dev.herdall.shared.model.isLowRiskInlineEligible(waitMultilineLow))
        assertFalse(dev.herdall.shared.model.isLowRiskInlineEligible(waitMutedLow))
        assertFalse(dev.herdall.shared.model.isLowRiskInlineEligible(waitQuestionLow))
        assertFalse(dev.herdall.shared.model.isLowRiskInlineEligible(waitPlanLow))
        assertFalse(dev.herdall.shared.model.isLowRiskInlineEligible(waitNoRemoteLow))

        val state = dev.herdall.shared.a2ui.MissionControlUiState(
            sessions = listOf(waitNewHigh, waitOldLow, errSess, runSess, doneSess).associateBy { it.sessionKey },
            order = listOf(runSess.sessionKey, doneSess.sessionKey, errSess.sessionKey, waitNewHigh.sessionKey, waitOldLow.sessionKey),
        )

        val inbox = state.inboxItems(seenOutcomes = emptyMap(), nowMs = 9_000L)
        assertEquals(
            listOf("wait:old-low", "wait:new-high", "err:429", "idle:done"),
            inbox.map { it.session.sessionKey },
        )
        assertEquals(dev.herdall.shared.model.InboxTier.WAITING_DECISION, inbox[0].tier)
        assertTrue(inbox[0].inlineLowRiskEligible)
        assertFalse(inbox[1].inlineLowRiskEligible)
        assertEquals(dev.herdall.shared.model.InboxTier.ERROR_OR_HANDOFF, inbox[2].tier)
        assertEquals(dev.herdall.shared.model.InboxTier.UNSEEN_OUTCOME, inbox[3].tier)
        assertEquals(listOf("run:live"), state.runningSessions.map { it.sessionKey })
        assertEquals(emptyList(), state.recentCompletedSessions(emptyMap()).map { it.sessionKey })

        val seen = mapOf("idle:done" to 8_000L)
        val inboxAfterSeen = state.inboxItems(seenOutcomes = seen, nowMs = 9_000L)
        assertEquals(listOf("wait:old-low", "wait:new-high", "err:429"), inboxAfterSeen.map { it.session.sessionKey })
        assertEquals(listOf("idle:done"), state.recentCompletedSessions(seen).map { it.sessionKey })

        val stateNewTurn = state.copy(
            sessions = state.sessions + ("idle:done" to doneSess.copy(lastEventAtMs = 9_500L)),
        )
        assertTrue(dev.herdall.shared.model.hasUnseenOutcome(stateNewTurn.sessions["idle:done"]!!, seen))

        val bigMap = (1..250).associate { "s$it" to it.toLong() }
        val pruned = dev.herdall.shared.model.pruneSeenOutcomes(bigMap, maxEntries = 200)
        assertEquals(200, pruned.size)
        assertTrue(pruned.containsKey("s250"))
        assertFalse(pruned.containsKey("s1"))
    }
}
