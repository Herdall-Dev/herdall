#if DEBUG
import Foundation
import HerdallMacCore

/// Fictional sessions for the harness, one for every state. Built from the daemon's own JSON.
enum SampleData {
    typealias JSON = [String: Any]
    static let minute: Int64 = 60_000
    static let now = Int64(Date().timeIntervalSince1970 * 1000)

    static func decode<T: Decodable>(_ json: Any, as type: T.Type = T.self) -> T {
        do {
            return try JSONDecoder().decode(T.self, from: JSONSerialization.data(withJSONObject: json))
        } catch {
            fatalError("sample data: \(error)")
        }
    }

    private static func session(
        _ key: String, _ agent: String, _ repo: String, _ branch: String, _ title: String, _ status: String,
        minutesAgo: Int64, ask: String, _ more: JSON = [:]
    ) -> JSON {
        let root = "/Users/demo/code/\(repo)"
        let since = now - minutesAgo * minute
        return [
            "session_key": key, "agent": agent, "surface": "cli", "project_name": repo, "project_root": root,
            "repo_root": root, "git_branch": branch, "agent_title": title, "status": status,
            "initial_goal": ask, "last_prompt_preview": ask, "started_at_ms": since - 5 * minute,
            "status_changed_at_ms": since, "last_event_at_ms": since,
        ].merging(more) { _, new in new }
    }

    static var activityLog: String {
        let kinds: [JSON] = [
            ["type": "session_started"],
            ["type": "turn_started", "prompt_preview": "Move sync writes to a queue so the UI thread never waits on the network."],
            ["type": "tool_finished", "tool_name": "Edit", "target_summary": "core/sync/Queue.kt", "ok": true],
            ["type": "tool_finished", "tool_name": "Bash", "target_summary": "./gradlew test", "ok": false, "duration_ms": 74_000, "error_summary": "2 tests failed"],
            ["type": "tool_finished", "tool_name": "Edit", "target_summary": "core/sync/SyncService.kt", "ok": true],
            ["type": "tool_started", "tool_name": "Bash", "target_summary": "./gradlew integrationTest"],
        ]
        let events = kinds.enumerated().map { index, kind in
            ["id": index, "seq": index, "timestamp_ms": now - Int64(kinds.count - index) * 2 * minute, "kind": kind] as JSON
        }
        let surface: JSON = [
            "version": a2uiVersion,
            "createSurface": ["surfaceId": "\(sessionDetailSurfacePrefix)sync", "dataModel": ["session": sync(), "events": events]] as JSON,
        ]
        return String(decoding: try! JSONSerialization.data(withJSONObject: surface), as: UTF8.self)
    }

    static let diff = """
    @@ -12,5 +12,7 @@
    -const user = await signIn(req.body)
    +const hit = await limiter.take(req.ip)
    +if (!hit.ok) return tooMany(res, hit)
    +const user = await signIn(req.body)
    """

    static func login(minutesAgo: Int64 = 6, gate: JSON? = [:], waiting: JSON = [:]) -> JSON {
        var wait: JSON = [
            "reason": "permission", "tool_name": "Edit", "target_summary": "src/routes/login.ts",
            "since_ms": now - minutesAgo * minute,
        ]
        if let gate {
            wait["gate"] = [
                "gate_id": "g-login", "payload_digest": "d", "tool_name": "Edit",
                "command_preview": "Edit src/routes/login.ts", "expires_at_ms": now + 48_000,
                "remote_allowed": true, "kind": "file_edit", "target_path": "src/routes/login.ts",
                "diff_preview": diff, "risk_level": "medium", "session_rule_suggestion": "Edit src/routes/*",
            ].merging(gate) { _, new in new }
        }
        return session(
            "login", "claude", "api-gateway", "feat/rate-limit", "Rate-limit the login route", "waiting_input",
            minutesAgo: minutesAgo, ask: "Add rate limiting to the login route. Five tries a minute per IP.",
            ["waiting": wait.merging(waiting) { _, new in new }, "usage": ["context_used_pct": 38]]
        )
    }

    static func push() -> JSON {
        login(gate: [
            "gate_id": "g-push", "tool_name": "Bash", "kind": "command", "diff_preview": NSNull(),
            "command_preview": "git push --force origin feat/rate-limit", "risk_level": "high",
            "risk_reasons": ["Rewrites the history of a remote branch"], "session_rule_suggestion": NSNull(),
            "max_expires_at_ms": now + 9 * minute,
        ], waiting: ["tool_name": "Bash", "target_summary": "git push --force origin feat/rate-limit"])
    }

    static func question(_ questions: [JSON]? = nil) -> JSON {
        let questions = questions ?? [[
            "header": "Date format", "question": "Which date format should the export use?", "multi_select": false,
            "options": [
                ["label": "2026-12-23", "description": "ISO 8601"],
                ["label": "23.12.2026", "description": "Reader's locale"],
            ],
        ]]
        return session(
            "csv", "claude", "billing-web", "csv-export", "Export reports as CSV", "waiting_input", minutesAgo: 4,
            ask: "Let people download the monthly report as CSV.",
            [
                "waiting": [
                    "reason": "question", "tool_name": "AskUserQuestion", "since_ms": now - 4 * minute,
                    "message_preview": "Which date format should the export use?", "questions": questions,
                    "gate": [
                        "gate_id": "g-csv", "payload_digest": "d", "tool_name": "AskUserQuestion",
                        "command_preview": "Which date format should the export use?", "kind": "question",
                        "expires_at_ms": now + 5 * minute, "remote_allowed": true, "risk_level": "low",
                        "questions": questions,
                    ],
                ],
                "usage": ["context_used_pct": 41],
            ]
        )
    }

    static let landing = session(
        "landing", "antigravity", "landing-page", "main", "Shrink the landing page images", "waiting_input",
        minutesAgo: 1, ask: "The hero image is 4 MB. Get the page under 500 KB.",
        ["surface": "ide", "waiting": [
            "reason": "permission", "tool_name": "run_command", "target_summary": "npm run build",
            "since_ms": now - minute,
        ]]
    )

    static let failed = session(
        "import", "opencode", "importer", "fix-retry", "Fix the import job", "error", minutesAgo: 9,
        ask: "The nightly import stops after the first timeout. Make it retry.",
        [
            "last_error": "Usage limit reached for this account", "files_touched": ["src/retry.ts", "src/job.ts"],
            "file_deltas": ["src/retry.ts": ["added": 22, "removed": 4], "src/job.ts": ["added": 6, "removed": 11]],
        ]
    )

    /// Its limit resets soon, so waiting is the better advice.
    static let failedClaude = failed.merging(["agent": "claude"]) { _, new in new }

    /// Stuck in the same fix: a new session of the same agent comes first.
    static let looping = failed.merging([
        "agent": "claude", "status": "running", "last_error": NSNull(),
        "advisories": [[
            "id": "loop", "kind": "fix_loop", "severity": "warning", "title": "Trying the same fix again",
            "detail": "npm test failed 4 times", "related_sessions": [], "since_ms": now - minute,
        ]],
    ]) { _, new in new }

    static let docs = session(
        "docs", "gemini", "docs", "main", "Rewrite the install guide", "idle", minutesAgo: 12,
        ask: "Rewrite the install guide. Homebrew first, then Linux. Drop anything that no longer works.",
        [
            "last_outcome_detail": """
            The install guide now starts with **Homebrew** and has its own Linux section. I removed the Docker \
            steps because the image no longer exists.

            Two links on the old page still point to it:
            - `README.md`
            - `docs/faq.md`
            """,
            "last_turn_duration_ms": 18 * minute, "model": "gemini-3-pro",
            "files_touched": ["docs/docker.md", "docs/index.md", "docs/linux.md", "docs/install.md"],
            "file_deltas": [
                "docs/install.md": ["added": 104, "removed": 9], "docs/linux.md": ["added": 49, "removed": 0],
                "docs/index.md": ["added": 3, "removed": 2], "docs/docker.md": ["added": 0, "removed": 12],
            ],
            "line_totals": ["added": 156, "removed": 23],
            "pull_request": [
                "number": 128, "url": "https://github.com/example/docs/pull/128", "review_state": "pending",
            ],
        ]
    )

    /// Finished, with its window still open.
    static func open(_ route: String) -> JSON {
        docs.merging(["agent": "claude", "model": "claude-opus-4-5", "reply_route": route]) { _, new in new }
    }

    /// The same session on a cloud machine, as the daemon lists it.
    static func inCloud(_ session: JSON, url: String? = "https://claude.ai/code/session_sample") -> JSON {
        var waiting = session["waiting"] as? JSON
        waiting?["gate"] = nil
        return session.merging([
            "agent": "claude", "model": "claude-opus-4-5", "reply_route": "cloud",
            "cloud": url.map { ["url": $0] } ?? [:], "waiting": waiting ?? NSNull(),
            "approval_posture": ["posture": "ungated", "label": "Bypass"],
        ] as JSON) { _, new in new }
    }

    static let cloudOff: CloudStatus = decode(["on": false])

    static func cloud(_ place: String) -> CloudStatus {
        decode([
            "on": true, "show": place, "allowed_domain": "relay.example.com",
            "variable": "HERDALL_CLOUD_LINK=sample", "setup_script": "curl -fsSL https://example.com/install.sh | sh\n\"$HOME/.herdall/bin/herdall\" cloud install || true",
            "devin_plugin": "{\n  \"source\": \"git-subdir\",\n  \"url\": \"https://github.com/Herdall-Dev/herdall-releases.git\",\n  \"path\": \"plugins/devin\",\n  \"env\": { \"HERDALL_CLOUD_LINK\": \"secret:personal:HERDALL_CLOUD_LINK\" }\n}",
        ].merging(place == "computer" ? [:] : ["phone_link": "herdall://cloud?v=1&k=sample"]) { $1 })
    }

    static let openReply: OpenReplyStatus = decode([
        "enabled": true,
        "agents": [
            ["agent": "claude", "state": "ready"], ["agent": "opencode", "state": "restart"],
            ["agent": "cline", "state": "too_old", "detail": "3.40"], ["agent": "codex", "state": "failed"],
            ["agent": "gemini", "state": "terminal"], ["agent": "antigravity", "state": "not_installed"],
        ],
    ])

    static func sync(_ more: JSON = [:]) -> JSON {
        session(
            "sync", "codex", "mobile-core", "sync-queue", "Move sync to a queue", "running", minutesAgo: 22,
            ask: "Move sync writes to a queue so the UI thread never waits on the network.",
            [
                "plan_steps": [
                    ["id": "1", "label": "Read the sync service", "state": "done"],
                    ["id": "2", "label": "Add the queue table", "state": "done"],
                    ["id": "3", "label": "Move writes to the queue", "state": "done"],
                    ["id": "4", "label": "Running the integration tests", "state": "active"],
                    ["id": "5", "label": "Remove the old lock", "state": "pending"],
                ],
                "files_touched": ["core/db/Schema.sq", "core/sync/SyncService.kt", "core/sync/Queue.kt"],
                "file_deltas": [
                    "core/sync/Queue.kt": ["added": 88, "removed": 0], "core/sync/SyncService.kt": ["added": 31, "removed": 46],
                    "core/db/Schema.sq": ["added": 9, "removed": 0],
                ],
                "usage": ["context_used_pct": 57, "context_tokens": 228_000, "context_window_tokens": 400_000],
                "model": "gpt-5.2-codex", "active_ms": 48 * minute,
            ].merging(more) { _, new in new }
        )
    }

    static let evals = session(
        "evals", "claude", "evals", "main", "Nightly evals", "running", minutesAgo: 41,
        ask: "Run the nightly evals and write the report.",
        ["active_subagents": [
            ["id": "a", "label": "Search quality", "started_at_ms": now - 21 * minute, "status": "running", "activity": "Case 41 of 60"],
            ["id": "b", "label": "Summaries", "started_at_ms": now - 21 * minute, "status": "running", "activity": "Case 18 of 40"],
            ["id": "c", "label": "Latency", "started_at_ms": now - 20 * minute, "status": "running", "activity": "Warming up"],
        ]]
    )

    static let noisySync = sync([
        "advisories": [[
            "id": "x", "kind": "file_collision", "severity": "warning", "title": "Another session edits the same file",
            "detail": "core/sync/Queue.kt", "related_sessions": ["evals"], "since_ms": now - minute,
        ]],
        "pending_steering_count": 1,
        "active_allow_rules": [["tool_kind": "edit", "pattern": "Edit core/sync/*", "expires_at_ms": now + 18 * minute]],
        "pinned": true,
    ])

    static let allSessions = [login(), question(), landing, failed, docs, sync(), evals]

    static func state(_ sessions: [JSON], limits: Bool = true, claudeLeft: Int = 24) -> MissionControlState {
        var state = MissionControlState()
        let decoded = sessions.map { decode($0, as: SessionSnapshot.self) }
        state.sessions = Dictionary(uniqueKeysWithValues: decoded.map { ($0.sessionKey, $0) })
        state.order = decoded.map(\.sessionKey)
        state.summary = MissionSummary(running: decoded.filter { $0.status == .running }.count)
        state.host = decode([
            "name": "studio-mac", "daemon_epoch": "e", "seq": 1, "version": "0.8.2",
        ])
        state.isInitialLoaded = true
        guard limits else { return state }
        state.quotas = [
            AgentQuota(agent: .claude, windows: [
                QuotaWindow(label: "5h", remainingPct: claudeLeft, resetsAtMs: now + 134 * minute),
                QuotaWindow(label: "7d", remainingPct: 61, resetsAtMs: now + 3 * 1440 * minute),
            ], updatedAtMs: now - minute),
            AgentQuota(agent: .codex, windows: [
                QuotaWindow(label: "5h", remainingPct: 82, resetsAtMs: now + 201 * minute),
                QuotaWindow(label: "7d", remainingPct: 74, resetsAtMs: now + 5 * 1440 * minute),
            ], updatedAtMs: now - minute),
        ]
        state.flightLog = decode([
            "today_missions": 5, "today_active_ms": 131 * minute, "today_edits": 42, "today_commands": 31, "today_repos": 3,
            "last_7_days": zip(["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"], [4, 7, 0, 1, 6, 8, 5])
                .map { ["day_label": $0.0, "missions": $0.1] },
        ])
        return state
    }

    static let handoff: HandoffResponse = decode([
        "ok": true, "session_key": "import", "source_agent": "opencode", "source_still_running": false,
        "recommended_target": "codex",
        "brief_markdown": "# Fix the import job\n\nThe nightly import stops after the first timeout. Make it retry.\n\n## Changed so far\n- src/retry.ts\n- src/job.ts\n",
        "candidates": [
            ["agent": "codex", "display_name": "Codex", "binding_remaining_pct": 82, "supports_gui_focus": true],
            ["agent": "claude", "display_name": "Claude", "binding_remaining_pct": 24, "supports_gui_focus": true],
            ["agent": "gemini", "display_name": "Gemini CLI", "supports_gui_focus": false],
        ],
    ])

    static let handoffFromClaude: HandoffResponse = decode([
        "ok": true, "session_key": "import", "source_agent": "claude", "source_still_running": false,
        "recommended_target": "codex", "brief_markdown": handoff.briefMarkdown,
        "candidates": [
            ["agent": "codex", "display_name": "Codex", "binding_remaining_pct": 82, "supports_gui_focus": true],
            ["agent": "gemini", "display_name": "Gemini CLI", "supports_gui_focus": false],
        ],
    ])

    static let handoffToNewSession: HandoffResponse = decode([
        "ok": true, "session_key": "import", "source_agent": "claude", "source_still_running": true,
        "recommended_target": "claude", "brief_markdown": handoff.briefMarkdown,
        "candidates": [
            ["agent": "claude", "display_name": "Claude", "binding_remaining_pct": 61, "supports_gui_focus": true],
            ["agent": "codex", "display_name": "Codex", "binding_remaining_pct": 82, "supports_gui_focus": true],
        ],
    ])

    static func setup(fresh: Bool = false) -> SetupStatusResponse {
        let agents: [(String, String, Bool, Bool)] = [
            ("antigravity", "Antigravity", !fresh, !fresh), ("claude", "Claude", true, true),
            ("grok", "Cursor / Grok Build", !fresh, !fresh), ("codex", "Codex", true, true),
            ("gemini", "Gemini CLI", true, true), ("opencode", "OpenCode", !fresh, !fresh),
            ("windsurf", "Windsurf", false, false), ("cline", "Cline", false, false),
        ]
        return decode([
            "version": "0.8.2", "daemon_epoch": "e", "uptime_sec": 86_400, "binary_installed": true,
            "binary_path": NSHomeDirectory() + "/.herdall/bin/herdall", "uds_ok": true, "service_installed": true,
            "service_running": true,
            "agents": agents.map { [
                "agent": $0.0, "display_name": $0.1, "detected": $0.2, "hooks_installed": $0.3,
                "config_paths": [], "bundle_ids": [], "has_gui_app": false,
            ] as JSON },
            "bridge": [
                "enabled": true, "listening": true, "bind_addr": "0.0.0.0", "tls_port": 7338, "advertise_mdns": true,
                "fingerprint_b64url": "q8Zt3mUe0Yk1sample", "hostname": "studio-mac", "lan_ips": ["192.0.2.10"],
                "tailscale_ips": [], "has_tailscale": false,
            ],
            "active_devices_count": 1, "active_sessions_count": 7,
            "ingest_diagnostics": ["claude": ["accepted_count": 1842, "dropped_count": 0]],
        ])
    }

    static let phones: [PairedDeviceInfo] = [
        decode(["device_id": "p1", "device_name": "My iPhone", "platform": "ios", "created_at_ms": now, "last_seen_ms": now]),
        decode(["device_id": "p2", "device_name": "Test Android", "platform": "android", "created_at_ms": now, "last_seen_ms": now - 90 * minute]),
    ]

    static let relay: RelayStatusResponse = decode([
        "enabled": true, "url": "wss://relay.example.com", "connected": true, "remote_clients": 1,
        "push_privacy_mode": false, "using_custom_url": false, "room_id": "sample-room",
    ])

    static let pairing: PairStartResponse = decode([
        "code": "SAMPLE", "expires_at_ms": now + 5 * minute, "tls_port": 7338, "fingerprint_b64url": "sample",
        "hosts": ["192.0.2.10"], "hostname": "studio-mac", "pairing_uri": "herdall://pair?code=SAMPLE&host=192.0.2.10",
    ])
}
#endif
