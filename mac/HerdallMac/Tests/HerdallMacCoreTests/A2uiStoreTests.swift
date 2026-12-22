@testable import HerdallMacCore
import XCTest

final class A2uiStoreTests: XCTestCase {
    func testCreateSurfaceDeltaUpdateNullDeletionAndStageOrdering() {
        let store = A2uiStore()
        let createJson = """
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "dataModel": {
              "host": { "name": "Alexs-MacBook-Pro", "daemon_epoch": "ep1", "seq": 1, "version": "0.1.0" },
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
                  "files_touched": ["a.swift", "b.swift"],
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
        """

        XCTAssertTrue(store.applyRawJson(createJson))
        let st = store.missionState
        XCTAssertTrue(st.isInitialLoaded)
        XCTAssertEqual(st.stageSessions.map(\.sessionKey), ["wait:proj", "run:proj", "idle:proj"])
        XCTAssertEqual(st.alertSessions.map(\.sessionKey), ["wait:proj", "err:old"])
        XCTAssertEqual(st.dismissibleErrorSessions.map(\.sessionKey), ["err:old"])
        XCTAssertTrue(st.hasUnmutedWaitingAlert)

        let runSess = st.sessions["run:proj"]!
        XCTAssertEqual(runSess.stageStepIndex, 2)
        XCTAssertEqual(runSess.stagePhaseLabel, "BUILD")
        XCTAssertEqual(runSess.stageCaptionLine, "Running cargo test")
        XCTAssertEqual(runSess.instrumentCompactStat, "BUILD")
        XCTAssertEqual(runSess.instrumentFacts.count, 3)
        XCTAssertEqual(runSess.instrumentFacts[0].label, "Files")
        XCTAssertEqual(runSess.instrumentFacts[0].value, "4 edited")
        XCTAssertEqual(runSess.instrumentFacts[1].label, "Tools")
        XCTAssertEqual(runSess.instrumentFacts[1].value, "7 calls")
        // Short branch "main" is already shown in Hero subtitle, so Grid does not duplicate Branch
        XCTAssertFalse(runSess.instrumentFacts.contains(where: { $0.label == "Branch" }))
        XCTAssertEqual(runSess.instrumentFacts[2].label, "Harness")
        XCTAssertEqual(runSess.instrumentFacts[2].value, "Antigravity")
        XCTAssertEqual(runSess.instrumentStages.map(\.state), ["done", "done", "active", "pending"])
        XCTAssertFalse(runSess.instrumentTrail.isEmpty)

        let waitSess = st.sessions["wait:proj"]!
        XCTAssertEqual(waitSess.instrumentCompactStat, "WAIT")
        XCTAssertTrue(waitSess.instrumentTrail.first?.isAlert ?? false)
        XCTAssertEqual(waitSess.instrumentTrail.first?.tag, "WAIT")

        // Pointer update & explicit null deletion
        XCTAssertTrue(store.applyRawJson("""
        {"version":"1.0","updateDataModel":{"surfaceId":"mission_control","path":"/sessions/run:proj/pinned","value":true}}
        """))
        XCTAssertEqual(store.missionState.sessions["run:proj"]?.pinned, true)

        XCTAssertTrue(store.applyRawJson("""
        {"version":"1.0","updateDataModel":{"surfaceId":"mission_control","path":"/sessions/err:old","value":null}}
        """))
        XCTAssertNil(store.missionState.sessions["err:old"])
        XCTAssertEqual(store.missionState.dismissibleErrorSessions.count, 0)
    }

    func testSseFrameParserEmitsFramesImmediatelyOnBlankLines() {
        let raw = "event: createSurface\ndata: {\"version\":\"1.0\",\"a\":1}\n\n: keepalive\n\nevent: updateDataModel\r\ndata: {\"version\":\"1.0\",\"b\":2}\r\n\r\n"
        var parser = SseFrameParser()
        var frames: [String] = []
        for b in raw.utf8 {
            if let f = parser.append(b) {
                frames.append(f)
            }
        }
        if let trailing = parser.flush() {
            frames.append(trailing)
        }
        XCTAssertEqual(frames, [
            "{\"version\":\"1.0\",\"a\":1}",
            "{\"version\":\"1.0\",\"b\":2}",
        ])
    }

    func testDecodesQuotasAndSessionUsageWithElementWiseFallbackAndDeltaUpdate() {
        let store = A2uiStore()
        let nowMs: Int64 = 1_800_000_000_000
        let createJson = """
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "dataModel": {
              "host": { "name": "Mac", "daemon_epoch": "ep1", "seq": 2, "version": "0.1.0" },
              "summary": { "running": 1, "waiting": 0, "error": 0, "idle": 0, "stale": 0, "ended": 0, "total": 1 },
              "attention": [],
              "quotas": [
                {
                  "agent": "claude",
                  "windows": [
                    { "label": "5h", "remaining_pct": 76, "resets_at_ms": \(nowMs + 7_200_000) },
                    { "label": "7d", "remaining_pct": 58, "resets_at_ms": \(nowMs + 86_400_000) }
                  ],
                  "updated_at_ms": \(nowMs)
                },
                {
                  "agent": "future_unknown_agent",
                  "windows": [{ "label": "5h", "remaining_pct": 50 }],
                  "updated_at_ms": \(nowMs)
                }
              ],
              "sessions": {
                "claude:s1": {
                  "session_key": "claude:s1",
                  "agent": "claude",
                  "project_name": "herdall",
                  "status": "running",
                  "last_event_at_ms": \(nowMs),
                  "usage": {
                    "context_tokens": 128000,
                    "context_window_tokens": 200000,
                    "context_used_pct": 64,
                    "cost_usd_micros": 1450000
                  }
                }
              },
              "order": ["claude:s1"]
            }
          }
        }
        """

        XCTAssertTrue(store.applyRawJson(createJson))
        let st = store.missionState
        XCTAssertEqual(st.quotas.count, 1)
        XCTAssertEqual(st.quotas[0].agent, .claude)
        XCTAssertEqual(st.visibleQuotas(nowMs: nowMs).first?.windows.count, 2)

        let usage = st.sessions["claude:s1"]?.usage
        XCTAssertEqual(usage?.contextUsedPct, 64)
        XCTAssertEqual(usage?.formattedTokensSummary, "128k / 200k")
        XCTAssertEqual(usage?.formattedCost, "$1.45")
        XCTAssertEqual(usage?.compactHeaderBadge, "CTX 64%")
        XCTAssertNil(formatUsdMicros(0))

        // Delta update replaces /quotas cleanly
        XCTAssertTrue(store.applyRawJson("""
        {
          "version": "1.0",
          "updateDataModel": {
            "surfaceId": "mission_control",
            "path": "/quotas",
            "value": [
              {
                "agent": "codex",
                "windows": [{ "label": "5h", "remaining_pct": 84, "resets_at_ms": \(nowMs + 3_600_000) }],
                "updated_at_ms": \(nowMs + 1000)
              }
            ]
          }
        }
        """))
        XCTAssertEqual(store.missionState.quotas.map(\.agent), [.codex])
        XCTAssertEqual(store.missionState.quotas[0].windows[0].remainingPct, 84)
    }

    func testSubagentLenientDecodingHelpersAndCompactStat() throws {
        let store = A2uiStore()
        let nowMs: Int64 = 1_760_000_120_000
        let json = """
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "catalogId": "https://herdall.dev/catalog/v1",
            "dataModel": {
              "host": { "name": "Mac", "epoch": "ep-sub", "seq": 1 },
              "sessions": {
                "antigravity:root": {
                  "session_key": "antigravity:root",
                  "agent": "antigravity",
                  "project_name": "herdall",
                  "status": "running",
                  "last_event_at_ms": \(nowMs),
                  "active_subagents": [
                    {
                      "id": "antigravity:c1",
                      "label": "EGM Design Critic",
                      "started_at_ms": \(nowMs - 48_000),
                      "status": "done",
                      "activity": "Completed",
                      "updated_at_ms": \(nowMs - 3_000)
                    },
                    {
                      "id": "antigravity:c2",
                      "label": "EGM Zoom-Out",
                      "started_at_ms": \(nowMs - 72_000),
                      "status": "future_unknown_status",
                      "activity": "Reading engine.rs"
                    },
                    {
                      "label": "Legacy",
                      "started_at_ms": \(nowMs - 3_660_000)
                    }
                  ]
                }
              },
              "order": ["antigravity:root"]
            }
          }
        }
        """

        XCTAssertTrue(store.applyRawJson(json))
        let session = try XCTUnwrap(store.missionState.sessions["antigravity:root"])
        XCTAssertEqual(session.activeSubagents.count, 3)
        XCTAssertEqual(session.activeSubagents[0].status, .done)
        XCTAssertEqual(session.activeSubagents[0].formattedDuration(nowMs: nowMs), "45s")
        XCTAssertEqual(session.activeSubagents[1].status, .running)
        XCTAssertEqual(session.activeSubagents[1].formattedDuration(nowMs: nowMs), "1m 12s")
        XCTAssertEqual(session.activeSubagents[2].status, .running)
        XCTAssertEqual(session.activeSubagents[2].formattedDuration(nowMs: nowMs), "1h 1m")
        XCTAssertEqual(session.activeSubagents[2].stableId(index: 2), "idx-2-\(nowMs - 3_660_000)")
        XCTAssertEqual(session.runningSubagentsCount, 2)
        XCTAssertEqual(session.finishedSubagentsCount, 1)
        XCTAssertEqual(session.subagentFlightPill, "1/3 SUB")
        XCTAssertEqual(session.instrumentCompactStat, "SUB · 2")
        XCTAssertFalse(session.instrumentTrail.contains(where: { $0.tag == "SUB" }))

        // Zero-started legacy guard
        let legacySub = ActiveSubagent(startedAtMs: 0)
        XCTAssertEqual(legacySub.formattedDuration(nowMs: nowMs), "")
        XCTAssertEqual(legacySub.displayLabel, "Subagent")

        // Failed subagent_finished event renders as error
        let evData = """
        {"id":9,"seq":9,"timestamp_ms":\(nowMs),"kind":{"type":"subagent_finished","ok":false}}
        """.data(using: .utf8)!
        let ev = try JSONDecoder().decode(CanonicalEvent.self, from: evData)
        XCTAssertTrue(ev.isError)
        XCTAssertEqual(ev.summaryLine, "Subagent failed")
    }

    func testPhase1RunwayFlightLogRhythmAndMissionReceipt() throws {
        let store = A2uiStore()
        let nowMs: Int64 = 1_800_000_000_000
        let staleUpdatedMs = nowMs - (42 * 60 * 1000)
        let createJson = """
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "dataModel": {
              "host": { "name": "Mac", "daemon_epoch": "ep1", "seq": 10, "version": "0.1.0" },
              "summary": { "running": 1, "waiting": 0, "error": 1, "idle": 1, "stale": 0, "ended": 0, "total": 3 },
              "attention": [],
              "quotas": [
                {
                  "agent": "claude",
                  "windows": [
                    { "label": "5h", "remaining_pct": 76, "resets_at_ms": \(nowMs + 7_200_000) },
                    { "label": "7d", "remaining_pct": 18, "resets_at_ms": \(nowMs + 86_400_000) }
                  ],
                  "updated_at_ms": \(staleUpdatedMs)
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
                  "last_event_at_ms": \(nowMs),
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
                  "last_event_at_ms": \(nowMs),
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
        """

        XCTAssertTrue(store.applyRawJson(createJson))
        let st = store.missionState
        XCTAssertTrue(st.flightLog.hasHistory)
        XCTAssertEqual(st.flightLog.todayMissions, 5)
        XCTAssertEqual(st.flightLog.todayActiveMs, 8_040_000)
        XCTAssertEqual(st.flightLog.last7Days.count, 7)
        XCTAssertEqual(formatFlightDuration(st.flightLog.todayActiveMs), "2h 14m")
        XCTAssertEqual(formatFlightDuration(258_000), "4m 18s")

        let quota = try XCTUnwrap(st.quotas.first)
        XCTAssertEqual(quota.bindingWindow(nowMs: nowMs)?.label, "7d")
        XCTAssertEqual(quota.bindingWindow(nowMs: nowMs)?.remainingPct, 18)
        XCTAssertTrue(quota.isStale(nowMs: nowMs))
        XCTAssertEqual(quota.staleAgeLabel(nowMs: nowMs), "42m ago")

        let s1 = try XCTUnwrap(st.sessions["claude:s1"])
        XCTAssertTrue(s1.quotaObserved)
        XCTAssertEqual(s1.effectiveRhythm, [.ok, .ok, .warn, .ok])
        XCTAssertEqual(s1.activeMs, 258_000)
        XCTAssertEqual(s1.missionReceiptLine, "Finished in 4m 18s · 12 reads · 4 edits · $0.42")
        XCTAssertEqual(s1.stageCaptionLine, "Finished in 4m 18s · 12 reads · 4 edits · $0.42")

        let gErr = try XCTUnwrap(st.sessions["gemini:err"])
        XCTAssertFalse(gErr.quotaObserved)
        XCTAssertTrue(gErr.isQuotaLimitError)

        // Delta update replaces /flight_log
        XCTAssertTrue(store.applyRawJson("""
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
              "last_7_days": [
                { "day_label": "Sun", "missions": 6 }
              ]
            }
          }
        }
        """))
        XCTAssertEqual(store.missionState.flightLog.todayMissions, 6)
        XCTAssertEqual(store.missionState.flightLog.todayEdits, 20)
    }

    func testDecodesPhase2HandoffResponseAndCandidates() throws {
        let raw = """
        {
          "ok": true,
          "session_key": "claude:s1",
          "source_agent": "claude",
          "source_still_running": true,
          "recommended_target": "codex",
          "brief_markdown": "# Task Handoff — herdall",
          "candidates": [
            {
              "agent": "codex",
              "display_name": "Codex",
              "binding_window_label": "5h",
              "binding_remaining_pct": 84,
              "quota_updated_at_ms": 1800000000000,
              "exhausted": false,
              "supports_gui_focus": true,
              "bundle_ids": ["com.openai.codex"]
            },
            {
              "agent": "gemini",
              "display_name": "Gemini CLI",
              "exhausted": false,
              "supports_gui_focus": false,
              "bundle_ids": []
            }
          ]
        }
        """.data(using: .utf8)!
        let resp = try JSONDecoder().decode(HandoffResponse.self, from: raw)
        XCTAssertTrue(resp.ok)
        XCTAssertTrue(resp.sourceStillRunning)
        XCTAssertEqual(resp.recommendedTarget, .codex)
        XCTAssertEqual(resp.candidates.count, 2)
        XCTAssertEqual(resp.candidates[0].bindingRemainingPct, 84)
        XCTAssertTrue(resp.candidates[0].supportsGuiFocus)
        XCTAssertFalse(resp.candidates[1].supportsGuiFocus)
    }

    func testDecodesPhase3PendingGateAndGateConfig() throws {
        let store = A2uiStore()
        let json = """
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "dataModel": {
              "host": { "name": "Mac", "daemon_epoch": "ep1", "seq": 1, "version": "0.1.0" },
              "summary": { "running": 0, "waiting": 1, "error": 0, "idle": 0, "stale": 0, "ended": 0, "total": 1 },
              "attention": [],
              "sessions": {
                "claude:s-gate": {
                  "session_key": "claude:s-gate",
                  "agent": "claude",
                  "project_name": "herdall",
                  "status": "waiting_input",
                  "last_event_at_ms": 1800000000000,
                  "waiting": {
                    "reason": "permission",
                    "tool_name": "Bash",
                    "since_ms": 1800000000000,
                    "gate": {
                      "gate_id": "g_abc123",
                      "payload_digest": "deadbeef",
                      "tool_name": "Bash",
                      "command_preview": "cargo test --workspace",
                      "expires_at_ms": 1800000060000,
                      "remote_allowed": true
                    }
                  }
                }
              },
              "order": ["claude:s-gate"]
            }
          }
        }
        """
        XCTAssertTrue(store.applyRawJson(json))
        let sess = try XCTUnwrap(store.missionState.sessions["claude:s-gate"])
        let gate = try XCTUnwrap(sess.waiting?.gate)
        XCTAssertEqual(gate.gateId, "g_abc123")
        XCTAssertEqual(gate.payloadDigest, "deadbeef")
        XCTAssertEqual(gate.toolName, "Bash")
        XCTAssertEqual(gate.commandPreview, "cargo test --workspace")
        XCTAssertTrue(gate.remoteAllowed)

        let cfgRaw = """
        {"enabled":true,"allow_local_mac":true,"allow_remote_lan":true,"allow_remote_relay":false,"timeout_sec":90,"approved_device_ids":["dev-1"]}
        """.data(using: .utf8)!
        let cfg = try JSONDecoder().decode(GateConfig.self, from: cfgRaw)
        XCTAssertTrue(cfg.enabled)
        XCTAssertTrue(cfg.allowLocalMac)
        XCTAssertTrue(cfg.allowRemoteLan)
        XCTAssertFalse(cfg.allowRemoteRelay)
        XCTAssertEqual(cfg.timeoutSec, 90)
        XCTAssertEqual(cfg.approvedDeviceIds, ["dev-1"])
    }

    func testDecodesPhase4ADiffPlanAdvisoriesFileDeltasAndHostPowerDelta() throws {
        let store = A2uiStore()
        let json = """
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "dataModel": {
              "host": {
                "name": "Mac",
                "daemon_epoch": "ep4a",
                "seq": 2,
                "version": "0.2.1",
                "power": { "on_ac": true, "battery_pct": 85, "awake_guard_active": true, "updated_at_ms": 1800000000000 }
              },
              "summary": { "running": 0, "waiting": 1, "error": 0, "idle": 0, "stale": 0, "ended": 0, "total": 1 },
              "attention": [],
              "sessions": {
                "claude:s-4a": {
                  "session_key": "claude:s-4a",
                  "agent": "claude",
                  "project_name": "herdall",
                  "status": "waiting_input",
                  "last_event_at_ms": 1800000000000,
                  "files_touched": ["src/auth.rs"],
                  "file_deltas": { "src/auth.rs": { "added": 14, "removed": 3 } },
                  "last_outcome_detail": "## Done\\n- Updated auth middleware",
                  "advisories": [
                    {
                      "id": "file_collision:src/auth.rs",
                      "kind": "file_collision",
                      "severity": "critical",
                      "title": "File collision: src/auth.rs",
                      "detail": "Claude and Codex both edited src/auth.rs",
                      "related_sessions": ["codex:cx-1"],
                      "target_path": "src/auth.rs",
                      "since_ms": 1800000000000
                    }
                  ],
                  "waiting": {
                    "reason": "permission",
                    "tool_name": "Edit",
                    "since_ms": 1800000000000,
                    "gate": {
                      "gate_id": "g_diff",
                      "payload_digest": "cafebabe",
                      "tool_name": "Edit",
                      "command_preview": "Edit → src/auth.rs",
                      "expires_at_ms": 1800000060000,
                      "remote_allowed": true,
                      "kind": "file_edit",
                      "target_path": "src/auth.rs",
                      "diff_preview": "@@ -1,1 +1,2 @@\\n-let a = 1;\\n+let a = 2;",
                      "lines_added": 2,
                      "lines_removed": 1
                    }
                  }
                }
              },
              "order": ["claude:s-4a"]
            }
          }
        }
        """
        XCTAssertTrue(store.applyRawJson(json))
        XCTAssertEqual(store.missionState.host.power?.awakeGuardActive, true)
        XCTAssertEqual(store.missionState.host.power?.batteryPct, 85)

        let sess = try XCTUnwrap(store.missionState.sessions["claude:s-4a"])
        XCTAssertEqual(sess.fileDeltas["src/auth.rs"]?.added, 14)
        XCTAssertEqual(sess.fileDeltas["src/auth.rs"]?.removed, 3)
        XCTAssertEqual(sess.lastOutcomeDetail, "## Done\n- Updated auth middleware")
        XCTAssertEqual(sess.advisories.count, 1)
        XCTAssertEqual(sess.advisories[0].kind, .fileCollision)
        XCTAssertEqual(sess.advisories[0].severity, .critical)

        let gate = try XCTUnwrap(sess.waiting?.gate)
        XCTAssertEqual(gate.kind, .fileEdit)
        XCTAssertEqual(gate.targetPath, "src/auth.rs")
        XCTAssertEqual(gate.linesAdded, 2)
        XCTAssertEqual(gate.linesRemoved, 1)
        XCTAssertTrue(gate.diffPreview?.contains("+let a = 2;") ?? false)
        XCTAssertFalse(gate.contextualSteerChips.isEmpty)

        // Verify /host/power minimal delta update
        let delta = """
        {"version":"1.0","updateDataModel":{"surfaceId":"mission_control","path":"/host/power","value":{"on_ac":false,"battery_pct":41,"awake_guard_active":false,"updated_at_ms":1800000010000}}}
        """
        XCTAssertTrue(store.applyRawJson(delta))
        XCTAssertEqual(store.missionState.host.power?.onAc, false)
        XCTAssertEqual(store.missionState.host.power?.batteryPct, 41)
        XCTAssertEqual(store.missionState.host.power?.awakeGuardActive, false)
    }

    func testPhase4BRiskQuestionsSessionRulesAndHealthAdvisoriesDecode() throws {
        let store = A2uiStore()
        let json = """
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "dataModel": {
              "host": {"name": "Mac", "daemon_epoch": "ep4b", "seq": 1, "version": "0.2.1"},
              "summary": {"running": 0, "waiting": 2, "error": 0, "idle": 0, "stale": 0, "ended": 0, "total": 2},
              "attention": [],
              "sessions": {
                "claude:s-4b": {
                  "session_key": "claude:s-4b",
                  "agent": "claude",
                  "project_name": "herdall",
                  "status": "waiting_input",
                  "phase": "waiting_approval",
                  "last_event_at_ms": 1800000000000,
                  "advisories": [
                    {
                      "id": "fix_loop:claude:s-4b",
                      "kind": "fix_loop",
                      "severity": "critical",
                      "title": "Fix loop detected",
                      "detail": "3 consecutive failures on Bash",
                      "related_sessions": [],
                      "since_ms": 1800000000000
                    },
                    {
                      "id": "context_rot:claude:s-4b",
                      "kind": "context_rot",
                      "severity": "warning",
                      "title": "Context rot risk (85% full)",
                      "detail": "Consider Baton Pass",
                      "related_sessions": [],
                      "since_ms": 1800000000000
                    }
                  ],
                  "waiting": {
                    "reason": "question",
                    "tool_name": "AskUserQuestion",
                    "since_ms": 1800000000000,
                    "gate": {
                      "gate_id": "g_q4b",
                      "payload_digest": "deadbeef",
                      "tool_name": "AskUserQuestion",
                      "command_preview": "Which auth flow?",
                      "expires_at_ms": 1800000060000,
                      "remote_allowed": true,
                      "kind": "question",
                      "risk_level": "high",
                      "risk_reasons": ["Destructive shell command"],
                      "session_rule_suggestion": "Bash:cargo test",
                      "questions": [
                        {
                          "header": "Auth",
                          "question": "Which auth flow?",
                          "multi_select": false,
                          "options": [
                            {"label": "JWT", "description": "Stateless bearer"},
                            {"label": "Session", "description": "HTTP-only cookie"}
                          ]
                        }
                      ]
                    }
                  }
                },
                "antigravity:ag-q": {
                  "session_key": "antigravity:ag-q",
                  "agent": "antigravity",
                  "status": "waiting_input",
                  "phase": "waiting_answer",
                  "waiting": {
                    "reason": "question",
                    "tool_name": "ask_question",
                    "since_ms": 1800000000000,
                    "questions": [
                      {
                        "header": "Deploy",
                        "question": "Ship to staging?",
                        "multi_select": true,
                        "options": [
                          {"label": "Staging"},
                          {"label": "Canary"}
                        ]
                      }
                    ]
                  }
                }
              },
              "order": ["claude:s-4b", "antigravity:ag-q"]
            }
          }
        }
        """
        XCTAssertTrue(store.applyRawJson(json))
        let sess = try XCTUnwrap(store.missionState.sessions["claude:s-4b"])
        XCTAssertEqual(sess.advisories.count, 2)
        XCTAssertEqual(sess.advisories[0].kind, .fixLoop)
        XCTAssertEqual(sess.advisories[1].kind, .contextRot)

        let gate = try XCTUnwrap(sess.waiting?.gate)
        XCTAssertEqual(gate.riskLevel, .high)
        XCTAssertEqual(gate.riskReasons, ["Destructive shell command"])
        XCTAssertEqual(gate.sessionRuleSuggestion, "Bash:cargo test")
        XCTAssertEqual(gate.questions.count, 1)
        XCTAssertEqual(gate.questions[0].options.count, 2)
        XCTAssertEqual(gate.questions[0].options[0].label, "JWT")

        let passiveSess = try XCTUnwrap(store.missionState.sessions["antigravity:ag-q"])
        XCTAssertNil(passiveSess.waiting?.gate)
        XCTAssertEqual(passiveSess.waiting?.questions.count, 1)
        XCTAssertEqual(passiveSess.waiting?.questions[0].multiSelect, true)

        let gateCfgJson = """
        {"enabled":true,"allow_local_mac":true,"enabled_agents":["claude","codex","opencode"]}
        """
        let decodedCfg = try JSONDecoder().decode(GateConfig.self, from: Data(gateCfgJson.utf8))
        XCTAssertEqual(decodedCfg.enabledAgents, [.claude, .codex, .opencode])
    }

    func testPhase5SteeringBadgesWatchedTurnAndCatchUpDigestDecode() throws {
        let store = A2uiStore()
        let json = """
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
            "dataModel": {
              "host": {"name": "Mac", "daemon_epoch": "ep5", "seq": 1, "version": "0.2.1"},
              "summary": {"running": 1, "waiting": 0, "error": 0, "idle": 0, "stale": 0, "ended": 0, "total": 1},
              "attention": [],
              "sessions": {
                "claude:s-5": {
                  "session_key": "claude:s-5",
                  "agent": "claude",
                  "project_name": "herdall",
                  "status": "running",
                  "last_event_at_ms": 1800000000000,
                  "pending_steering_count": 2,
                  "brake_pending": true,
                  "last_steering_delivered_at_ms": 1799999990000,
                  "watched": true
                }
              },
              "order": ["claude:s-5"]
            }
          }
        }
        """
        XCTAssertTrue(store.applyRawJson(json))
        let sess = try XCTUnwrap(store.missionState.sessions["claude:s-5"])
        XCTAssertEqual(sess.pendingSteeringCount, 2)
        XCTAssertTrue(sess.brakePending)
        XCTAssertEqual(sess.lastSteeringDeliveredAtMs, 1799999990000)
        XCTAssertTrue(sess.watched)

        let digestJson = """
        {"since_ms":1000,"generated_at_ms":2000,"completed_turns":2,"files_touched_count":5,"waiting_count":1,"error_count":0,"quota_exhausted_count":0,"highlights":["herdall finished a turn"]}
        """
        let digest = try JSONDecoder().decode(CatchUpDigest.self, from: Data(digestJson.utf8))
        XCTAssertTrue(digest.hasNoteworthyActivity)
        XCTAssertEqual(digest.completedTurns, 2)
        XCTAssertEqual(digest.highlights, ["herdall finished a turn"])
    }

    func testPhase6HandoffConfigAndLaunchResponseDecode() throws {
        let cfgJson = """
        {"allow_remote_plan_handoff":true,"approved_device_ids":["dev-1"],"allowed_repo_roots":["/Users/dev/herdall"]}
        """
        let cfg = try JSONDecoder().decode(HandoffConfig.self, from: Data(cfgJson.utf8))
        XCTAssertTrue(cfg.allowRemotePlanHandoff)
        XCTAssertEqual(cfg.approvedDeviceIds, ["dev-1"])
        XCTAssertEqual(cfg.allowedRepoRoots, ["/Users/dev/herdall"])

        let respJson = """
        {"ok":true,"target_agent":"claude","launched":"claude --permission-mode plan","brief_path":"/Users/dev/.herdall/handoff/brief-1.md"}
        """
        let resp = try JSONDecoder().decode(HandoffLaunchResponse.self, from: Data(respJson.utf8))
        XCTAssertTrue(resp.ok)
        XCTAssertEqual(resp.targetAgent, .claude)
        XCTAssertEqual(resp.launched, "claude --permission-mode plan")
        XCTAssertEqual(resp.briefPath, "/Users/dev/.herdall/handoff/brief-1.md")
    }

    // MARK: - Phase 2 approval flow (mirrors KMP A2uiStoreTest)

    private func phase2SessionJson(sessionExtras: String, gateExtras: String = "") -> String {
        """
        {
          "version": "1.0",
          "createSurface": {
            "surfaceId": "mission_control",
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
                      "remote_allowed": true\(gateExtras)
                    }
                  }\(sessionExtras)
                }
              },
              "order": ["claude:p2"]
            }
          }
        }
        """
    }

    func testDecodesGateLeaseFallbackPostureAndAutoResume() throws {
        let store = A2uiStore()
        XCTAssertTrue(store.applyRawJson(phase2SessionJson(
            sessionExtras: """
            ,
            "last_gate_fallback": { "gate_id": "g_old", "reason": "answered_on_host", "at_ms": 1799999990000 },
            "approval_posture": { "posture": "edits_auto", "label": "Edits auto-approved" },
            "quota_auto_resume": { "state": "fired", "message": "Resumed", "at_ms": 1799999000000 }
            """,
            gateExtras: """
            ,
            "max_expires_at_ms": 1800000540000
            """
        )))
        let sess = try XCTUnwrap(store.missionState.sessions["claude:p2"])
        let gate = try XCTUnwrap(sess.waiting?.gate)
        XCTAssertEqual(gate.maxExpiresAtMs, 1800000540000)
        XCTAssertTrue(gate.isExtendable)
        let fallback = try XCTUnwrap(sess.lastGateFallback)
        XCTAssertEqual(fallback.gateId, "g_old")
        XCTAssertEqual(fallback.reason, .answeredOnHost)
        XCTAssertEqual(fallback.atMs, 1799999990000)
        XCTAssertEqual(sess.approvalPosture?.posture, .editsAuto)
        XCTAssertEqual(sess.approvalPosture?.label, "Edits auto-approved")
        let resume = try XCTUnwrap(sess.quotaAutoResume)
        XCTAssertEqual(resume.state, .fired)
        XCTAssertEqual(resume.message, "Resumed")
        XCTAssertEqual(resume.atMs, 1799999000000)
    }

    func testLegacySessionWithoutPhase2FieldsDecodesWithNils() throws {
        let store = A2uiStore()
        store.applyRawJson(phase2SessionJson(sessionExtras: ""))
        let sess = try XCTUnwrap(store.missionState.sessions["claude:p2"])
        let gate = try XCTUnwrap(sess.waiting?.gate)
        XCTAssertNil(gate.maxExpiresAtMs)
        XCTAssertFalse(gate.isExtendable)
        XCTAssertNil(sess.lastGateFallback)
        XCTAssertNil(sess.approvalPosture)
        XCTAssertNil(sess.quotaAutoResume)
    }

    func testUnknownFallbackReasonPostureAndAutoResumeStateKeepTheSession() throws {
        let store = A2uiStore()
        store.applyRawJson(phase2SessionJson(sessionExtras: """
            ,
            "last_gate_fallback": { "gate_id": "g_old", "reason": "future_reason", "at_ms": 1799999990000 },
            "approval_posture": { "posture": "future_posture", "label": "Future mode" },
            "quota_auto_resume": { "state": "future_state", "at_ms": 1799999000000 }
            """))
        let sess = try XCTUnwrap(store.missionState.sessions["claude:p2"], "an unknown value must not drop the session")
        XCTAssertEqual(sess.lastGateFallback?.reason, .unknown)
        XCTAssertEqual(sess.lastGateFallback?.gateId, "g_old")
        XCTAssertEqual(sess.approvalPosture?.posture, .unknown)
        XCTAssertEqual(sess.approvalPosture?.label, "Future mode")
        XCTAssertEqual(sess.quotaAutoResume?.state, .unknown)

        // Wrong JSON types are tolerated too: the field goes nil and the session stays.
        let malformed = A2uiStore()
        malformed.applyRawJson(phase2SessionJson(
            sessionExtras: """
            ,
            "last_gate_fallback": "oops",
            "approval_posture": { "posture": 7, "label": 3 },
            "quota_auto_resume": []
            """,
            gateExtras: """
            ,
            "max_expires_at_ms": "soon"
            """
        ))
        let kept = try XCTUnwrap(malformed.missionState.sessions["claude:p2"])
        XCTAssertNil(kept.lastGateFallback)
        XCTAssertEqual(kept.approvalPosture?.posture, .unknown)
        XCTAssertEqual(kept.approvalPosture?.label, "")
        XCTAssertNil(kept.quotaAutoResume)
        XCTAssertNil(kept.waiting?.gate?.maxExpiresAtMs)
    }

    func testGateExtendResponseDecodeAndLocalExpiryPatch() throws {
        let resp = try JSONDecoder().decode(
            GateExtendResponse.self,
            from: Data(#"{"ok":true,"expires_at_ms":1800000240000,"max_expires_at_ms":1800000540000}"#.utf8)
        )
        XCTAssertTrue(resp.ok)
        XCTAssertEqual(resp.expiresAtMs, 1800000240000)
        XCTAssertEqual(resp.maxExpiresAtMs, 1800000540000)

        let store = A2uiStore()
        store.applyRawJson(phase2SessionJson(sessionExtras: "", gateExtras: """
            ,
            "max_expires_at_ms": 1800000540000
            """))
        // Unknown gate and an earlier deadline are ignored.
        XCTAssertFalse(store.applyGateExpiry(gateId: "other", expiresAtMs: 1800000240000, maxExpiresAtMs: nil))
        XCTAssertFalse(store.applyGateExpiry(gateId: "g_p2", expiresAtMs: 1800000100000, maxExpiresAtMs: nil))
        XCTAssertEqual(store.missionState.sessions["claude:p2"]?.waiting?.gate?.expiresAtMs, 1800000180000)

        XCTAssertTrue(store.applyGateExpiry(gateId: "g_p2", expiresAtMs: 1800000240000, maxExpiresAtMs: 1800000540000))
        let gate = try XCTUnwrap(store.missionState.sessions["claude:p2"]?.waiting?.gate)
        XCTAssertEqual(gate.expiresAtMs, 1800000240000)
        XCTAssertEqual(gate.maxExpiresAtMs, 1800000540000)
        XCTAssertTrue(gate.isExtendable)
    }
}
