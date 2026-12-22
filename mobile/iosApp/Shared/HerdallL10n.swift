import Foundation

/// Type-safe localized string catalog shared across `Herdall` and `HerdallWidgetExtension`.
/// Never imports `HerdallShared` so `HerdallWidgetExtension` remains strictly isolated.
enum L10n {
    private static func tr(_ key: StaticString, defaultValue: String.LocalizationValue) -> String {
        String(localized: key, defaultValue: defaultValue, bundle: .main)
    }

    static var commonCancel: String { tr("common.cancel", defaultValue: "Cancel") }
    static var commonClose: String { tr("common.close", defaultValue: "Close") }
    static var commonDismiss: String { tr("common.dismiss", defaultValue: "Dismiss") }
    static var commonDone: String { tr("common.done", defaultValue: "Done") }
    static var commonRetry: String { tr("common.retry", defaultValue: "Retry") }

    static var detailActionRequiredOnComputer: String {
        tr("detail.action_required_computer", defaultValue: "Action required on your computer")
    }

    static var emptyUnpairedPhase: String { tr("empty.unpaired.phase", defaultValue: "READY TO PAIR") }
    static var emptyUnpairedTitle: String { tr("empty.unpaired.title", defaultValue: "Pair your computer") }
    static var emptyUnpairedSubtitle: String {
        tr(
            "empty.unpaired.subtitle",
            defaultValue: "Connect your Mac or Linux computer to monitor live coding agents and respond from your phone."
        )
    }
    static var emptyUnpairedSteps: [String] {
        [
            tr("empty.unpaired.step1", defaultValue: "Install Herdall on your Mac or Linux computer (herdall.dev)."),
            tr("empty.unpaired.step2", defaultValue: "Open the Herdall app or run herdall pair in a terminal."),
            tr("empty.unpaired.step3", defaultValue: "Scan the QR code below to connect."),
        ]
    }
    static func emptyUnpairedFoundWifi(_ host: String) -> String {
        String(format: tr("empty.unpaired.found_wifi", defaultValue: "Found %@ on Wi-Fi · Tap to pair"), host)
    }
    static var emptyUnpairedScanQr: String { tr("empty.unpaired.scan_qr", defaultValue: "Scan QR Code") }
    static var emptyUnpairedPreviewDemo: String { tr("empty.unpaired.preview_demo", defaultValue: "Preview Demo") }

    static var emptyRevokedPhase: String { tr("empty.revoked.phase", defaultValue: "REVOKED") }
    static var emptyRevokedTitle: String { tr("empty.revoked.title", defaultValue: "Access revoked") }
    static var emptyRevokedSubtitle: String {
        tr("empty.revoked.subtitle", defaultValue: "This device was revoked on your computer. Scan a fresh QR code to reconnect.")
    }
    static var emptyRevokedPairAgain: String { tr("empty.revoked.pair_again", defaultValue: "Pair Again") }
    static var emptyRevokedForget: String { tr("empty.revoked.forget", defaultValue: "Forget Computer") }

    static var emptyOfflinePhase: String { tr("empty.offline.phase", defaultValue: "OFFLINE") }
    static func emptyOfflineTitle(_ host: String) -> String {
        String(format: tr("empty.offline.title", defaultValue: "%@ is asleep or offline"), host)
    }
    static var emptyOfflineSubtitle: String {
        tr(
            "empty.offline.subtitle",
            defaultValue: "Herdall will reconnect automatically over encrypted Relay or Wi-Fi as soon as your computer wakes up."
        )
    }
    static var emptyOfflineRetry: String { tr("empty.offline.retry", defaultValue: "Retry Now") }

    static var emptyConnectedPhase: String { tr("empty.connected.phase", defaultValue: "CONNECTED") }
    static var emptyConnectedTitle: String { tr("empty.connected.title", defaultValue: "All quiet on your computer") }
    static var emptyConnectedSubtitle: String {
        tr(
            "empty.connected.subtitle",
            defaultValue: "Start a session in Claude Code, Codex, Gemini, Cursor, OpenCode, or another supported agent and it will appear here."
        )
    }
    static var emptyConnectedCodeHintTitle: String {
        tr("empty.connected.code_hint_title", defaultValue: "OPTIONAL · TRACK A SCRIPT OR LOOP")
    }

    static var emptySyncingPhase: String { tr("empty.syncing.phase", defaultValue: "SYNCING") }
    static var emptySyncingTitle: String { tr("empty.syncing.title", defaultValue: "Connecting to computer") }
    static func emptySyncingSubtitle(_ host: String) -> String {
        String(format: tr("empty.syncing.subtitle", defaultValue: "Syncing live sessions from %@…"), host)
    }

    static var gateRemoteOffNotice: String {
        tr(
            "gate.remote_off_notice",
            defaultValue: "Remote approvals are off — approve on your computer or enable this device in Herdall settings."
        )
    }

    static var steeringOffNotice: String {
        tr(
            "steering.off_notice",
            defaultValue: "Remote steering is off. Enable steering and authorize this device in Herdall settings on your computer."
        )
    }

    static var screenshotSendToComputer: String {
        tr("screenshot.send_to_computer", defaultValue: "Send screenshot to computer")
    }
    static var screenshotSendingToComputer: String {
        tr("screenshot.sending_to_computer", defaultValue: "Sending screenshot to computer…")
    }
    static var screenshotSendToAgent: String {
        tr("screenshot.send_to_agent", defaultValue: "Send screenshot to agent")
    }

    static var pairTitlePaired: String { tr("pair.title.paired", defaultValue: "Computer & Settings") }
    static var pairTitleUnpaired: String { tr("pair.title.unpaired", defaultValue: "Pair Computer") }
    static var pairUseCopiedLink: String { tr("pair.use_copied_link", defaultValue: "Use copied pairing link") }
    static var pairScannerHint: String {
        tr(
            "pair.scanner_hint",
            defaultValue: "Open Herdall on your Mac or run `herdall pair` on Mac or Linux, then point your camera at the QR code."
        )
    }
    static var pairCameraUnavailableHint: String {
        tr(
            "pair.camera_unavailable_hint",
            defaultValue: "Run `herdall pair` on your Mac or Linux computer and paste the `herdall://pair?...` link below."
        )
    }
    static var pairApprovalDemo: String { tr("pair.approval_status.demo", defaultValue: "Demo active") }
    static var pairApprovalAuthorized: String { tr("pair.approval_status.authorized", defaultValue: "Authorized on computer") }
    static var pairApprovalEnableOnComputer: String {
        tr("pair.approval_status.enable_on_computer", defaultValue: "Enable “Can approve” in Herdall settings on your computer")
    }
    static var pairApprovalOff: String { tr("pair.approval_status.off", defaultValue: "Off on computer") }

    static var lockDecideOnComputer: String { tr("lock.decide_on_computer", defaultValue: "Decide on computer") }
    static var lockMute: String { tr("lock.mute", defaultValue: "Mute") }
    static var lockOpenToApprove: String { tr("lock.open_to_approve", defaultValue: "Open Herdall to approve") }
    static var lockOpenToRefresh: String { tr("lock.open_to_refresh", defaultValue: "Open to refresh") }
    static var lockRefresh: String { tr("lock.refresh", defaultValue: "Refresh") }

    static var notifVerbError: String { tr("notif.verb.error", defaultValue: "Error") }
    static var notifVerbQuestion: String { tr("notif.verb.question", defaultValue: "Question") }
    static var notifVerbApprove: String { tr("notif.verb.approve", defaultValue: "Approve") }
    static var notifVerbAttention: String { tr("notif.verb.attention", defaultValue: "Needs attention") }

    // MARK: - Phase 2 Navigation, Inbox, Decision & F10 Plain-Language Copy

    static var tabInbox: String { tr("tab.inbox", defaultValue: "Inbox") }
    static var tabSessions: String { tr("tab.sessions", defaultValue: "Sessions") }
    static var tabActivity: String { tr("tab.activity", defaultValue: "Activity") }

    static var inboxTierWaiting: String { tr("inbox.tier.waiting", defaultValue: "Needs your decision") }
    static var inboxTierErrors: String { tr("inbox.tier.errors", defaultValue: "Errors & handoff alerts") }
    static var inboxTierOutcomes: String { tr("inbox.tier.outcomes", defaultValue: "New completed outcomes") }
    static var inboxTierRunning: String { tr("inbox.tier.running", defaultValue: "Running now") }
    static var inboxTierRecent: String { tr("inbox.tier.recent", defaultValue: "Recent completed") }
    static var inboxClearTitle: String { tr("inbox.clear.title", defaultValue: "No pending decisions") }
    static var inboxClearSubtitle: String { tr("inbox.clear.subtitle", defaultValue: "Active agents are running normally.") }
    static var inboxClearCta: String { tr("inbox.clear.cta", defaultValue: "View running sessions") }
    static var inboxLowRiskInAppNote: String {
        tr("inbox.low_risk_in_app_note", defaultValue: "In-app only · Lock Screen never shows 1-tap Allow")
    }

    static func decisionNextRequest(_ count: Int) -> String {
        String(format: tr("decision.next_request", defaultValue: "Next request (%lld left)"), Int64(count))
    }

    static var actionAllow: String { tr("action.allow", defaultValue: "Allow") }
    static var actionDeny: String { tr("action.deny", defaultValue: "Deny") }
    static var actionSteer: String { tr("action.steer", defaultValue: "Steer") }
    static var actionReply: String { tr("action.reply", defaultValue: "Reply") }
    static var actionHandoff: String { tr("action.handoff", defaultValue: "Hand off") }
    static var actionLog: String { tr("action.log", defaultValue: "Log") }
    static var actionMore: String { tr("action.more", defaultValue: "More actions") }
    static var actionPin: String { tr("action.pin", defaultValue: "Pin session") }
    static var actionUnpin: String { tr("action.unpin", defaultValue: "Unpin session") }
    static var actionMute: String { tr("action.mute", defaultValue: "Mute alerts") }
    static var actionUnmute: String { tr("action.unmute", defaultValue: "Unmute alerts") }
    static var actionWatch: String { tr("action.watch", defaultValue: "Watch this turn") }
    static var actionUnwatch: String { tr("action.unwatch", defaultValue: "Stop watching turn") }
    static var actionClear: String { tr("action.clear", defaultValue: "Clear session") }
    static var actionClearAllErrors: String { tr("action.clear_all_errors", defaultValue: "Clear finished errors") }

    static var sessionsFilterAll: String { tr("sessions.filter.all", defaultValue: "All") }
    static var sessionsFilterWaiting: String { tr("sessions.filter.waiting", defaultValue: "Waiting") }
    static var sessionsFilterRunning: String { tr("sessions.filter.running", defaultValue: "Running") }
    static var sessionsFilterCompleted: String { tr("sessions.filter.completed", defaultValue: "Completed") }
    static var sessionsEmptyFilterTitle: String { tr("sessions.empty_filter.title", defaultValue: "No sessions match this filter") }
    static var sessionsEmptyFilterCta: String { tr("sessions.empty_filter.cta", defaultValue: "Clear filter") }

    static var detailTabNow: String { tr("detail.tab.now", defaultValue: "Now") }
    static var detailTabOutcome: String { tr("detail.tab.outcome", defaultValue: "Outcome") }
    static var detailTabLog: String { tr("detail.tab.log", defaultValue: "Log") }

    static var settingsSectionTitle: String { tr("settings.section.title", defaultValue: "FEATURES & CONTROLS") }
    static var settingsUsageLimitsTitle: String { tr("settings.usage_limits.title", defaultValue: "Usage limits") }
    static var settingsUsageLimitsSubtitle: String {
        tr("settings.usage_limits.subtitle", defaultValue: "Show context window and 5h / 7d account quota bars.")
    }
    static var settingsDailyActivityTitle: String { tr("settings.daily_activity.title", defaultValue: "Daily activity log") }
    static var settingsDailyActivitySubtitle: String {
        tr("settings.daily_activity.subtitle", defaultValue: "Show daily mission time, 7-day cadence, and quotas when agents are quiet.")
    }
    static var settingsHandoffTitle: String { tr("settings.handoff.title", defaultValue: "Hand off to another agent") }
    static var settingsHandoffSubtitle: String {
        tr("settings.handoff.subtitle", defaultValue: "Show handoff button and low-quota nudges to copy a redacted handoff brief.")
    }
    static var settingsRemoteApprovalsTitle: String { tr("settings.remote_approvals.title", defaultValue: "Remote approvals") }
    static var settingsRemoteApprovalsSubtitle: String {
        tr("settings.remote_approvals.subtitle", defaultValue: "Show Allow, Deny and Decide on computer cards when an agent asks for permission.")
    }
    static var settingsViewActivity: String { tr("settings.view_activity", defaultValue: "View activity") }

    // MARK: - Phase 3 Unified Steer, Guided Handoff & Detail Inspector

    static var steerTitle: String { tr("steer.title", defaultValue: "Steer session") }
    static var steerModeNow: String { tr("steer.mode.now", defaultValue: "Now") }
    static var steerModeAfterStep: String { tr("steer.mode.after_step", defaultValue: "After step") }
    static var steerModePause: String { tr("steer.mode.pause", defaultValue: "Pause") }
    static var steerModeHandoff: String { tr("steer.mode.handoff", defaultValue: "Hand off") }
    static var steerPlaceholderNow: String {
        tr("steer.placeholder.now", defaultValue: "Send a redirect for the next tool step…")
    }
    static var steerPlaceholderAfterStep: String {
        tr("steer.placeholder.after_step", defaultValue: "Queue a follow-up for after this turn…")
    }
    static var steerPlaceholderPauseReason: String {
        tr("steer.placeholder.pause_reason", defaultValue: "Optional reason for pausing…")
    }
    static var steerSendNow: String { tr("steer.send_now", defaultValue: "Send note now") }
    static var steerQueueAfterStep: String { tr("steer.queue_after_step", defaultValue: "Queue for next step") }
    static var steerPauseTurn: String { tr("steer.pause_turn", defaultValue: "Pause turn safely") }
    static var steerPauseExplain: String {
        tr(
            "steer.pause_explain",
            defaultValue: "Requests a clean pause before the agent's next tool step so you can inspect or hand off safely."
        )
    }
    static var steerPausePendingBanner: String {
        tr("steer.pause_pending_banner", defaultValue: "Clean pause pending at next tool step")
    }
    static func steerQueuedNotesCount(_ count: Int) -> String {
        String(format: tr("steer.queued_notes_count", defaultValue: "%lld note(s) queued"), Int64(count))
    }
    static var steerClearQueued: String { tr("steer.clear_queued", defaultValue: "Clear") }
    static var steerIdleNoteHint: String {
        tr(
            "steer.idle_note_hint",
            defaultValue: "Notes are delivered when this agent starts its next step on your computer. To continue immediately with another agent, switch to Hand off."
        )
    }
    static var steerQuickChips: [String] {
        [
            tr("steer.chip.minimal_diff", defaultValue: "Keep diff minimal"),
            tr("steer.chip.run_tests", defaultValue: "Run tests next"),
            tr("steer.chip.no_unrelated", defaultValue: "Don't touch unrelated files"),
            tr("steer.chip.summarize", defaultValue: "Summarize progress"),
        ]
    }
    static var steerVoiceStart: String { tr("steer.voice_start", defaultValue: "Dictate note") }
    static var steerVoiceStop: String { tr("steer.voice_stop", defaultValue: "Stop dictating") }
    static var steerDenyPlaceholder: String {
        tr("steer.deny_placeholder", defaultValue: "Optional reason to guide the agent…")
    }
    static var steerDenyNow: String { tr("steer.deny_now", defaultValue: "Deny now") }
    static var steerDenyAndSteer: String { tr("steer.deny_and_steer", defaultValue: "Deny & steer") }

    static var handoffTitle: String { tr("handoff.title", defaultValue: "Hand off to another agent") }
    static var handoffPreparing: String {
        tr("handoff.preparing", defaultValue: "Preparing redacted handoff brief…")
    }
    static var handoffStep1Title: String { tr("handoff.step1.title", defaultValue: "1. Pause current agent") }
    static func handoffStep1Warning(_ agent: String) -> String {
        String(
            format: tr("handoff.step1.warning", defaultValue: "Pause %@ before letting a backup agent edit the same files."),
            agent
        )
    }
    static func handoffStep1PauseCta(_ agent: String) -> String {
        String(format: tr("handoff.step1.pause_cta", defaultValue: "Pause %@ now"), agent)
    }
    static var handoffStep1PausedPending: String {
        tr("handoff.step1.paused_pending", defaultValue: "Pause requested — will stop cleanly before the next tool step.")
    }
    static var handoffStep1ReadonlyNote: String {
        tr("handoff.step1.readonly_note", defaultValue: "Copying the brief is read-only and always safe.")
    }
    static var handoffStep2Title: String { tr("handoff.step2.title", defaultValue: "2. Choose backup agent") }
    static var handoffStep2Ready: String { tr("handoff.step2.ready", defaultValue: "Ready") }
    static var handoffStep2Exhausted: String { tr("handoff.step2.exhausted", defaultValue: "0% · Exhausted") }
    static var handoffStep3Title: String { tr("handoff.step3.title", defaultValue: "3. Review handoff brief") }
    static var handoffCopyBrief: String { tr("handoff.copy_brief", defaultValue: "Copy brief") }
    static var handoffCopiedBrief: String {
        tr("handoff.copied_brief", defaultValue: "Copied — paste on your computer")
    }
    static var handoffShareBrief: String { tr("handoff.share_brief", defaultValue: "Share handoff brief") }
    static var handoffStep4Title: String { tr("handoff.step4.title", defaultValue: "4. Start on your computer") }
    static func handoffLaunchPlanCta(_ agent: String) -> String {
        String(format: tr("handoff.launch_plan_cta", defaultValue: "Start %@ in read-only Plan Mode"), agent)
    }
    static var handoffLaunchPlanHint: String {
        tr(
            "handoff.launch_plan_hint",
            defaultValue: "Starts on your computer in read-only Plan Mode. No files are modified until you approve."
        )
    }

    static var detailLoadingActivity: String { tr("detail.loading_activity", defaultValue: "Loading activity…") }
    static var detailSubtabSteps: String { tr("detail.subtab.steps", defaultValue: "Steps") }
    static var detailSubtabEvents: String { tr("detail.subtab.events", defaultValue: "Events") }
    static var detailSubtabFiles: String { tr("detail.subtab.files", defaultValue: "Files") }
    static var detailErrorsOnly: String { tr("detail.errors_only", defaultValue: "Errors only") }

    // MARK: - Phase 4 Ambient Backbone, Direct Decision Deep Link & Rule Audit/Revoke

    static func lockAgentsRunningCount(_ count: Int) -> String {
        String(format: tr("lock.agents_running_count", defaultValue: "%lld running"), Int64(count))
    }
    static func lockRequestsWaitingCount(_ count: Int) -> String {
        String(format: tr("lock.requests_waiting_count", defaultValue: "%lld waiting"), Int64(count))
    }
    static var decisionAlreadyHandled: String {
        tr(
            "decision.already_handled",
            defaultValue: "This approval request was already answered or moved back to your computer."
        )
    }
    static var rulesSectionTitle: String { tr("rules.section_title", defaultValue: "Active session rules") }
    static var rulesSectionSubtitle: String {
        tr(
            "rules.section_subtitle",
            defaultValue: "Auto-allows matching low-risk calls for this session only (RAM-only)."
        )
    }
    static var rulesRevoke: String { tr("rules.revoke", defaultValue: "Revoke") }
    static var rulesRevokeAll: String { tr("rules.revoke_all", defaultValue: "Revoke all") }
    static func rulesExpiresMin(_ minutes: Int) -> String {
        String(format: tr("rules.expires_min", defaultValue: "%lldm left"), Int64(minutes))
    }
    static var rulesGateScopeHint: String {
        tr(
            "rules.gate_scope_hint",
            defaultValue: "Auto-allows matching calls in this session for 30 min · Revoke anytime"
        )
    }

    // D1 Idle CLI Reply
    static var steerModeReplyIdle: String { tr("steer.mode.reply_idle", defaultValue: "Reply") }
    static func steerReplyIdleExplain(_ agentName: String) -> String {
        String(
            format: tr(
                "steer.reply_idle_explain",
                defaultValue: "Resumes this %@ CLI session on your computer (zero-TCC). Remote approvals stay active for write actions."
            ),
            agentName
        )
    }
    static var steerReplyIdleOffNotice: String {
        tr(
            "steer.reply_idle_off_notice",
            defaultValue: "Idle CLI replies are off on your Mac. Enable them in Herdall Settings → Baton Pass 2.0 & Protocol Bridges, or use Hand off."
        )
    }
    static var steerPlaceholderReplyIdle: String {
        tr("steer.placeholder.reply_idle", defaultValue: "Reply to continue this session…")
    }
    static var steerSendReply: String { tr("steer.send_reply", defaultValue: "Send reply") }

    // Home Screen / StandBy Widget
    static var widgetHomeTitle: String { tr("widget.home.title", defaultValue: "Herdall Mission") }
    static var widgetHomeDescription: String {
        tr("widget.home.description", defaultValue: "See sessions waiting on you and jump straight into any decision.")
    }
    static var widgetHomeAllQuiet: String { tr("widget.home.all_quiet", defaultValue: "All quiet") }
    static var widgetHomeOpenApp: String { tr("widget.home.open_app", defaultValue: "Open Herdall") }
    static func widgetHomeSummaryWaiting(_ count: Int) -> String {
        String(format: tr("widget.home.summary_waiting", defaultValue: "%lld waiting"), Int64(count))
    }
    static func widgetHomeSummaryRunning(_ count: Int) -> String {
        String(format: tr("widget.home.summary_running", defaultValue: "%lld running"), Int64(count))
    }
    static func widgetHomeSummaryError(_ count: Int) -> String {
        String(format: tr("widget.home.summary_error", defaultValue: "%lld error"), Int64(count))
    }

    // Final UX Glossary & Workspace i18n
    static var quotaLimitReached: String { tr("quota.limit_reached", defaultValue: "Usage limit reached") }
    static var advisoryInspectOther: String { tr("advisory.inspect_other", defaultValue: "Inspect other") }
    static var advisoryPauseTurn: String { tr("advisory.pause_turn", defaultValue: "Pause turn") }
    static func activityActiveBadge(_ count: Int) -> String {
        String(format: tr("activity.active_badge", defaultValue: "ACTIVITY · %lld ACTIVE"), Int64(count))
    }
    static var activityAllQuiet: String { tr("activity.all_quiet", defaultValue: "CONNECTED · ALL QUIET") }
    static var activityLast7Days: String { tr("activity.last_7_days", defaultValue: "LAST 7 DAYS") }
    static var activityUsagePerAgent: String { tr("activity.usage_per_agent", defaultValue: "USAGE PER AGENT") }
    static var workspaceSessionGoal: String { tr("workspace.session_goal", defaultValue: "SESSION GOAL") }
    static var workspaceLatest: String { tr("workspace.latest", defaultValue: "LATEST") }
    static var workspaceRecentActivity: String { tr("workspace.recent_activity", defaultValue: "RECENT ACTIVITY") }
    static func workspaceStatEdits(_ count: Int) -> String {
        String(format: tr("workspace.stat_edits", defaultValue: "%lld edits"), Int64(count))
    }
    static func workspaceStatReads(_ count: Int) -> String {
        String(format: tr("workspace.stat_reads", defaultValue: "%lld reads"), Int64(count))
    }
    static func workspaceStatCmds(_ count: Int) -> String {
        String(format: tr("workspace.stat_cmds", defaultValue: "%lld cmds"), Int64(count))
    }
    static var screenshotSendTitle: String { tr("screenshot.send_title", defaultValue: "SEND SCREENSHOT") }
    static func inboxSwitchHostA11y(_ hostName: String) -> String {
        String(format: tr("inbox.switch_host_a11y", defaultValue: "Switch to %@"), hostName)
    }
}
