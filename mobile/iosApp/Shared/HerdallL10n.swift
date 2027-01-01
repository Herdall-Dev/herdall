import Foundation

/// Type-safe localized string catalog shared across `Herdall` and `HerdallWidgetExtension`.
/// Never imports `HerdallShared` so `HerdallWidgetExtension` remains strictly isolated.
enum L10n {
    private static func tr(_ key: StaticString, defaultValue: String.LocalizationValue) -> String {
        String(localized: key, defaultValue: defaultValue, bundle: .main)
    }

    static var commonCancel: String { tr("common.cancel", defaultValue: "Cancel") }
    static var commonDismiss: String { tr("common.dismiss", defaultValue: "Dismiss") }
    static var commonRetry: String { tr("common.retry", defaultValue: "Retry") }

    static var commonDiscard: String { tr("common.discard", defaultValue: "Discard") }

    static var actionAllow: String { tr("action.allow", defaultValue: "Allow") }
    static var actionDeny: String { tr("action.deny", defaultValue: "Deny") }

    // BEGIN app screens
    // MARK: - Agents list

    static var agentsTitle: String { tr("agents.title", defaultValue: "Agents") }
    static var agentsNothingNeedsYou: String { tr("agents.nothing_needs_you", defaultValue: "Nothing needs you.") }
    static var agentsSearch: String { tr("agents.search", defaultValue: "Search agents") }
    static var agentsClearFailed: String { tr("agents.clear_failed", defaultValue: "Clear all") }
    static var agentsMarkSeen: String { tr("agents.mark_seen", defaultValue: "Mark as seen") }
    static var agentsSettings: String { tr("agents.settings", defaultValue: "Settings") }
    static var historyTitle: String { tr("history.title", defaultValue: "History") }
    static var historyFooter: String {
        tr("history.footer", defaultValue: "Sessions of the last 30 days that were closed or that you removed from the list. After 7 days only the summary is left.")
    }
    static var historyEmpty: String { tr("history.empty", defaultValue: "Nothing here yet.") }
    static var historyOlder: String { tr("history.older", defaultValue: "Show older sessions") }
    static var historyLoading: String { tr("history.loading", defaultValue: "Loading the history") }
    static func historyUpdate(_ value: String) -> String {
        String(format: tr("history.update", defaultValue: "Update Herdall on %@ to see older sessions here."), value)
    }
    static var agentsComputers: String { tr("agents.computers", defaultValue: "Computers") }
    static var agentsSwitchComputer: String { tr("agents.switch_computer", defaultValue: "Switch computer") }
    static var agentsManageComputers: String { tr("agents.manage_computers", defaultValue: "Manage computers") }
    static func agentsOnBattery(_ value: String) -> String {
        String(format: tr("agents.on_battery", defaultValue: "%@ is on battery and may go to sleep."), value)
    }
    static var agentsDemoLine: String { tr("agents.demo_line", defaultValue: "This is sample data.") }
    static var agentsDemoPair: String { tr("agents.demo_pair", defaultValue: "Pair your computer") }
    static func agentsConnecting(_ value: String) -> String {
        String(format: tr("agents.connecting", defaultValue: "Connecting to %@"), value)
    }
    static func agentsOffline(_ value: String) -> String {
        String(format: tr("agents.offline", defaultValue: "%@ is offline."), value)
    }
    static func agentsLastSeen(_ value: String) -> String {
        String(format: tr("agents.last_seen", defaultValue: "Last seen %@."), value)
    }
    static func agentsAwayLine(_ value: String) -> String {
        String(format: tr("agents.away_line", defaultValue: "While you were away: %@."), value)
    }
    static func agentsAwayDone(_ value: Int) -> String {
        String(format: tr("agents.away_done", defaultValue: "%lld finished"), Int64(value))
    }
    static func agentsAwayFailed(_ value: Int) -> String {
        String(format: tr("agents.away_failed", defaultValue: "%lld failed"), Int64(value))
    }
    static func agentsAwayWaiting(_ value: Int) -> String {
        String(format: tr("agents.away_waiting", defaultValue: "%lld waiting for you"), Int64(value))
    }
    static func agentsAwayFiles(_ value: Int) -> String {
        String(format: tr("agents.away_files", defaultValue: "%lld files changed"), Int64(value))
    }
    static var agentsEmptyTitle: String { tr("agents.empty.title", defaultValue: "No agents running") }
    static func agentsEmptyText(_ value: String) -> String {
        String(format: tr("agents.empty.text", defaultValue: "Start Claude, Codex or another agent on %@ and it shows up here."), value)
    }
    static var agentsOfflineText: String {
        tr(
            "agents.offline_text",
            defaultValue: "Herdall reconnects on its own when the computer is awake."
        )
    }
    static var agentsUnpairedTitle: String { tr("agents.unpaired.title", defaultValue: "Pair your computer") }
    static var agentsUnpairedText: String {
        tr(
            "agents.unpaired.text",
            defaultValue: "See what your coding agents are doing and answer them from here. Install Herdall on your Mac or Linux computer from herdall.dev, then show its pairing code."
        )
    }
    static func agentsUnpairedFound(_ value: String) -> String {
        String(format: tr("agents.unpaired.found", defaultValue: "Found %@ on this network."), value)
    }
    static var agentsUnpairedScan: String { tr("agents.unpaired.scan", defaultValue: "Scan the code") }
    static var agentsUnpairedDemo: String { tr("agents.unpaired.demo", defaultValue: "Try it with sample data") }
    static var agentsRevokedTitle: String { tr("agents.revoked.title", defaultValue: "This phone was removed") }
    static var agentsRevokedText: String {
        tr(
            "agents.revoked.text",
            defaultValue: "Someone removed it in Herdall on your computer. Pair it again to keep using it."
        )
    }
    static var agentsRevokedPair: String { tr("agents.revoked.pair", defaultValue: "Pair again") }
    static var agentsRevokedForget: String { tr("agents.revoked.forget", defaultValue: "Forget this computer") }
    static var agentsSpokenShowsLimits: String { tr("agents.a11y.shows_limits", defaultValue: "Shows limits") }

    // MARK: - Session actions

    static var menuMore: String { tr("menu.more", defaultValue: "More") }
    static var menuPin: String { tr("menu.pin", defaultValue: "Pin") }
    static var menuUnpin: String { tr("menu.unpin", defaultValue: "Unpin") }
    static var menuMute: String { tr("menu.mute", defaultValue: "Mute") }
    static var menuUnmute: String { tr("menu.unmute", defaultValue: "Unmute") }
    static var menuNotifyDone: String { tr("menu.notify_done", defaultValue: "Notify me when it is done") }
    static var menuPause: String { tr("menu.pause", defaultValue: "Pause at the next step") }
    static var menuHandoff: String { tr("menu.handoff", defaultValue: "Hand off to another agent") }
    static var menuScreenshot: String { tr("menu.screenshot", defaultValue: "Send a screenshot") }
    static var menuNote: String { tr("menu.note", defaultValue: "Leave a note") }
    static var menuActivity: String { tr("menu.activity", defaultValue: "Activity log") }
    static var menuDismiss: String { tr("menu.dismiss", defaultValue: "Remove from the list") }
    static var menuCopyPath: String { tr("menu.copy_path", defaultValue: "Copy path") }

    // MARK: - Requests and answers

    static var requestWantsToRun: String { tr("request.wants_to_run", defaultValue: "Wants to run") }
    static var requestHighRisk: String { tr("request.high_risk", defaultValue: "High risk.") }
    static var requestHoldToAllow: String { tr("request.hold_to_allow", defaultValue: "Hold to allow") }
    static var requestHoldHint: String { tr("request.hold_hint", defaultValue: "High risk. Asks you to confirm.") }
    static var requestConfirmTitle: String {
        tr(
            "request.confirm_title",
            defaultValue: "Allow this high risk action?"
        )
    }
    static var requestApprovePlan: String { tr("request.approve_plan", defaultValue: "Approve") }
    static var requestChangePlan: String { tr("request.change_plan", defaultValue: "Ask for changes") }
    static var requestMoreTime: String { tr("request.more_time", defaultValue: "More time") }
    static var requestMoreTimeHint: String { tr("request.more_time_hint", defaultValue: "Adds up to a minute.") }
    static func requestAnswerOn(_ value: String) -> String {
        String(format: tr("request.answer_on", defaultValue: "Answer on %@"), value)
    }
    static var requestAnswerOnDefault: String {
        tr(
            "request.answer_on_default",
            defaultValue: "Answer on your computer"
        )
    }
    static var requestAnswerOnShort: String { tr("request.answer_on_short", defaultValue: "Answer on computer") }
    static func requestRuleFolder(_ value: String) -> String {
        String(format: tr("request.rule.folder", defaultValue: "Allow edits in %@ for 30 min"), value)
    }
    static func requestRuleFile(_ value: String) -> String {
        String(format: tr("request.rule.file", defaultValue: "Allow edits to %@ for 30 min"), value)
    }
    static func requestRuleCommand(_ value: String) -> String {
        String(format: tr("request.rule.command", defaultValue: "Allow commands that start with “%@” for 30 min"), value)
    }
    static func requestDenyTitle(_ value: String) -> String {
        String(format: tr("request.deny_title", defaultValue: "What should %@ do instead?"), value)
    }
    static var requestDenyPlanTitle: String {
        tr(
            "request.deny_plan_title",
            defaultValue: "What should change in the plan?"
        )
    }
    static var requestOptional: String { tr("request.optional", defaultValue: "Optional") }
    static var requestBack: String { tr("request.back", defaultValue: "Back") }
    static var requestSuggestions: String { tr("request.suggestions", defaultValue: "Suggestions") }
    static var requestChooseSome: String { tr("request.choose_some", defaultValue: "Choose one or more.") }
    static var requestAnotherAnswer: String { tr("request.another_answer", defaultValue: "Another answer") }
    static var requestYourAnswer: String { tr("request.your_answer", defaultValue: "Your answer") }
    static var requestSendAnswers: String { tr("request.send_answers", defaultValue: "Send answers") }
    static var requestSend: String { tr("request.send", defaultValue: "Send") }
    static var requestSending: String { tr("request.sending", defaultValue: "Sending") }
    static func requestNext(_ value: String) -> String {
        String(format: tr("request.next", defaultValue: "Next: %@"), value)
    }
    static var requestGone: String { tr("request.gone", defaultValue: "This session is no longer listed.") }
    static func requestLinesChanged(_ a: Int, _ b: Int) -> String {
        String(format: tr("request.lines_changed", defaultValue: "%lld lines added, %lld removed"), Int64(a), Int64(b))
    }
    static var suggestReadOnly: String { tr("suggest.read_only", defaultValue: "Do a read-only check first") }
    static var suggestTests: String { tr("suggest.tests", defaultValue: "Run the tests first") }
    static var suggestNoPush: String { tr("suggest.no_push", defaultValue: "Do not push") }
    static var suggestExplain: String { tr("suggest.explain", defaultValue: "Explain it first") }
    static var suggestSmall: String { tr("suggest.small", defaultValue: "Keep the change small") }
    static var suggestUnrelated: String { tr("suggest.unrelated", defaultValue: "Leave other files alone") }
    static var suggestAddTests: String { tr("suggest.add_tests", defaultValue: "Add tests as well") }
    static var suggestSimplify: String { tr("suggest.simplify", defaultValue: "Make the plan simpler") }
    static var suggestSplit: String { tr("suggest.split", defaultValue: "Split it into smaller steps") }
    static var suggestKeepApi: String { tr("suggest.keep_api", defaultValue: "Do not break the API") }
    static var suggestSafest: String { tr("suggest.safest", defaultValue: "Take the safest way") }
    static var suggestSummarize: String { tr("suggest.summarize", defaultValue: "Stop and sum up") }

    // MARK: - Session detail

    static var detailContinueWith: String { tr("detail.continue_with", defaultValue: "Continue with") }
    static var detailBriefFooter: String {
        tr(
            "detail.brief_footer",
            defaultValue: "The brief has your messages, the last answers, the branch and the changed files."
        )
    }
    static func detailCopyBriefFor(_ value: String) -> String {
        String(format: tr("detail.copy_brief_for", defaultValue: "Copy brief for %@"), value)
    }
    static func detailBriefCopied(_ value: String) -> String {
        String(format: tr("detail.brief_copied", defaultValue: "Brief for %@ copied."), value)
    }
    static func detailAskPlan(_ value: String) -> String {
        String(format: tr("detail.ask_plan", defaultValue: "Ask %@ for a plan, read-only"), value)
    }
    static var detailPreparingBrief: String { tr("detail.preparing_brief", defaultValue: "Preparing the brief") }
    static func detailHitLimit(_ value: String) -> String {
        String(format: tr("detail.hit_limit", defaultValue: "%@ hit its usage limit and stopped."), value)
    }
    static var detailFileChangedOne: String { tr("detail.file_changed_one", defaultValue: "One file was changed.") }
    static func detailFilesChanged(_ value: Int) -> String {
        String(format: tr("detail.files_changed", defaultValue: "%lld files were changed."), Int64(value))
    }
    static var detailChangedFiles: String { tr("detail.changed_files", defaultValue: "Changed files") }
    static func detailAllFiles(_ value: Int) -> String {
        String(format: tr("detail.all_files", defaultValue: "All %lld files"), Int64(value))
    }
    static var detailPreviewOff: String {
        tr(
            "detail.preview_off",
            defaultValue: "File preview is off. On a Mac you can switch it on in Herdall."
        )
    }
    static var detailSteps: String { tr("detail.steps", defaultValue: "Steps") }
    static var detailStepDone: String { tr("detail.step_done", defaultValue: "Done") }
    static var detailStepActive: String { tr("detail.step_active", defaultValue: "In progress") }
    static var detailStepPending: String { tr("detail.step_pending", defaultValue: "Not started") }
    static var detailStepFailed: String { tr("detail.step_failed", defaultValue: "Failed") }
    static var detailSubagents: String { tr("detail.subagents", defaultValue: "Subagents") }
    static var detailPauses: String { tr("detail.pauses", defaultValue: "Pauses at the next step.") }
    static var detailNoteWaitingOne: String { tr("detail.note_waiting_one", defaultValue: "One note is waiting.") }
    static func detailNotesWaiting(_ value: Int) -> String {
        String(format: tr("detail.notes_waiting", defaultValue: "%lld notes are waiting."), Int64(value))
    }
    static var detailCancelNotes: String { tr("detail.cancel_notes", defaultValue: "Cancel") }
    static func detailLowLimitHint(_ value: String) -> String {
        String(format: tr("detail.low_limit_hint", defaultValue: "%@ is low on its limit. Another agent can take over."), value)
    }
    static var detailContextHint: String {
        tr(
            "detail.context_hint",
            defaultValue: "The context is almost full. A new session or another agent can take over."
        )
    }
    static var detailOtherSession: String { tr("detail.other_session", defaultValue: "Open the other session") }
    static func detailOpenInAgent(_ agent: String) -> String {
        String(format: tr("detail.open_in_agent", defaultValue: "Open in %@"), agent)
    }
    static var detailCopied: String { tr("detail.copied", defaultValue: "Copied.") }
    static var detailLoading: String { tr("detail.loading", defaultValue: "Loading") }
    static var detailDictate: String { tr("detail.dictate", defaultValue: "Dictate") }
    static var detailStopDictating: String { tr("detail.stop_dictating", defaultValue: "Stop dictating") }

    // MARK: - Allow rules

    static var rulesTitle: String { tr("rules.title", defaultValue: "Allowed for now") }
    static func rulesEditsIn(_ value: String) -> String {
        String(format: tr("rules.edits_in", defaultValue: "Edits in %@"), value)
    }
    static func rulesEditsTo(_ value: String) -> String {
        String(format: tr("rules.edits_to", defaultValue: "Edits to %@"), value)
    }
    static func rulesCommands(_ value: String) -> String {
        String(format: tr("rules.commands", defaultValue: "Commands that start with “%@”"), value)
    }
    static func rulesMinutesLeft(_ value: Int) -> String {
        String(format: tr("rules.minutes_left", defaultValue: "%lld min left"), Int64(value))
    }
    static var rulesStop: String { tr("rules.stop", defaultValue: "Stop allowing") }
    static var rulesStopAll: String { tr("rules.stop_all", defaultValue: "Stop allowing all") }

    // MARK: - About this session

    static var aboutTitle: String { tr("about.title", defaultValue: "About this session") }
    static var aboutGoal: String { tr("about.goal", defaultValue: "Goal") }
    static var aboutLatest: String { tr("about.latest", defaultValue: "Latest request") }
    static var aboutPlan: String { tr("about.plan", defaultValue: "Plan") }
    static var aboutReviewApproved: String { tr("about.review.approved", defaultValue: "Approved") }
    static var aboutReviewChanges: String { tr("about.review.changes", defaultValue: "Changes requested") }
    static var aboutReviewPending: String { tr("about.review.pending", defaultValue: "Review pending") }
    static var aboutReviewDraft: String { tr("about.review.draft", defaultValue: "Draft") }
    static var aboutAgent: String { tr("about.agent", defaultValue: "Agent") }
    static var aboutModel: String { tr("about.model", defaultValue: "Model") }
    static var aboutContext: String { tr("about.context", defaultValue: "Context") }
    static func aboutContextUsed(_ value: Int) -> String {
        String(format: tr("about.context_used", defaultValue: "%lld%% used"), Int64(value))
    }
    static var aboutTokens: String { tr("about.tokens", defaultValue: "Tokens") }
    static var aboutCost: String { tr("about.cost", defaultValue: "Cost") }
    static var aboutLines: String { tr("about.lines", defaultValue: "Lines changed") }
    static var aboutWorked: String { tr("about.worked", defaultValue: "Working time") }
    static var aboutReads: String { tr("about.reads", defaultValue: "Files read") }
    static var aboutEdits: String { tr("about.edits", defaultValue: "Edits") }
    static var aboutCommands: String { tr("about.commands", defaultValue: "Commands") }
    static var aboutApprovals: String { tr("about.approvals", defaultValue: "Approvals") }
    static var aboutRecentResults: String { tr("about.recent_results", defaultValue: "Recent results") }
    static func aboutGoodOf(_ a: Int, _ b: Int) -> String {
        String(format: tr("about.good_of", defaultValue: "%lld of %lld good"), Int64(a), Int64(b))
    }
    static var aboutWork: String { tr("about.work", defaultValue: "Work so far") }

    // MARK: - Activity log

    static var activityTitle: String { tr("activity.title", defaultValue: "Activity log") }
    static var activitySummary: String { tr("activity.summary", defaultValue: "Summary") }
    static var activityEvents: String { tr("activity.events", defaultValue: "All events") }
    static var activityFailedOnly: String { tr("activity.failed_only", defaultValue: "Failed only") }
    static var activityEmpty: String { tr("activity.empty", defaultValue: "No activity yet") }
    static var activityNoneFailed: String { tr("activity.none_failed", defaultValue: "Nothing failed") }
    static func activityTimes(_ value: Int) -> String {
        String(format: tr("activity.times", defaultValue: "%lld times"), Int64(value))
    }

    // MARK: - Limits

    static var limitsTitle: String { tr("limits.title", defaultValue: "Limits") }
    static var limitsFooter: String {
        tr(
            "limits.footer",
            defaultValue: "Most other agents only report a limit once they hit it."
        )
    }
    static func limitsUntil(_ value: String) -> String {
        String(format: tr("limits.until", defaultValue: "until %@"), value)
    }
    static func limitsResetToday(_ value: String) -> String {
        String(format: tr("limits.reset_today", defaultValue: "Resets today at %@"), value)
    }
    static func limitsResetTomorrow(_ value: String) -> String {
        String(format: tr("limits.reset_tomorrow", defaultValue: "Resets tomorrow at %@"), value)
    }
    static var limitsTomorrow: String { tr("limits.tomorrow", defaultValue: "tomorrow") }
    static func limitsResetDay(_ a: String, _ b: String) -> String {
        String(format: tr("limits.reset_day", defaultValue: "Resets %@ at %@"), a, b)
    }
    static var limitsEmpty: String { tr("limits.empty", defaultValue: "No limits to show") }
    static var limitsEmptyText: String {
        tr(
            "limits.empty_text",
            defaultValue: "Claude and Codex report what is left while they work."
        )
    }
    static var limitsWeek: String { tr("limits.week", defaultValue: "Last 7 days") }

    // MARK: - Last 7 days

    static var weekFinished: String { tr("week.finished", defaultValue: "Finished tasks") }
    static var weekActive: String { tr("week.active", defaultValue: "Working time") }
    static var weekEdits: String { tr("week.edits", defaultValue: "Edits") }
    static var weekCommands: String { tr("week.commands", defaultValue: "Commands") }
    static var weekRepos: String { tr("week.repos", defaultValue: "Repositories") }

    // MARK: - Settings

    static var settingsTitle: String { tr("settings.title", defaultValue: "Settings") }
    static var settingsAlerts: String { tr("settings.alerts", defaultValue: "Alerts") }
    static var settingsNotifications: String { tr("settings.notifications", defaultValue: "Notifications") }
    static var settingsOn: String { tr("settings.on", defaultValue: "On") }
    static var settingsOff: String { tr("settings.off", defaultValue: "Off") }
    static var settingsAlertsFooter: String {
        tr(
            "settings.alerts_footer",
            defaultValue: "Herdall tells you when an agent needs you, fails, or finishes work that took a minute or more."
        )
    }
    static func settingsAlertsFooterAfter(_ length: String) -> String {
        String(format: tr("settings.alerts_footer.after", defaultValue: "Herdall tells you when an agent needs you, fails, or finishes work that took at least %@."), length)
    }
    static var settingsAlertsFooterNoDone: String {
        tr(
            "settings.alerts_footer.no_done",
            defaultValue: "Herdall tells you when an agent needs you or fails. For finished work, choose Notify me when it is done in the menu of a task."
        )
    }
    static var settingsPairAnother: String { tr("settings.pair_another", defaultValue: "Pair another computer") }
    static var settingsPair: String { tr("settings.pair", defaultValue: "Pair a computer") }
    static func settingsCanDoBoth(_ value: String) -> String {
        String(format: tr("settings.can.both", defaultValue: "This phone can answer requests and send messages on %@. You change that on each computer."), value)
    }
    static func settingsCanAnswer(_ value: String) -> String {
        String(format: tr("settings.can.answer", defaultValue: "This phone can answer requests on %@. You change that on each computer."), value)
    }
    static func settingsCanMessage(_ value: String) -> String {
        String(format: tr("settings.can.message", defaultValue: "This phone can send messages on %@. You change that on each computer."), value)
    }
    static func settingsCanWatch(_ value: String) -> String {
        String(format: tr("settings.can.watch", defaultValue: "This phone can only watch %@. You change that on each computer."), value)
    }
    static var settingsLockScreen: String { tr("settings.lock_screen", defaultValue: "Lock Screen") }
    static var settingsLockScreenText: String {
        tr(
            "settings.lock_screen_text",
            defaultValue: "Alerts show the task and what the agent wants. To hide that, turn on \"Hide details in iPhone alerts\" in Herdall on your Mac. On Linux, run \"herdall relay privacy on\"."
        )
    }
    static var settingsLockScreenFooter: String {
        tr(
            "settings.lock_screen_footer",
            defaultValue: "Alert text passes through the relay and Apple. Everything in the app is end-to-end encrypted."
        )
    }
    static var settingsSuggestAgent: String { tr("settings.suggest_agent", defaultValue: "Suggest another agent") }
    static var settingsSuggestAgentFooter: String {
        tr(
            "settings.suggest_agent_footer",
            defaultValue: "When a limit runs low or an agent stops, Herdall offers a brief for another one."
        )
    }
    static var settingsLanguage: String { tr("settings.language", defaultValue: "Language") }
    static var settingsLanguageValue: String { tr("settings.language_value", defaultValue: "English") }
    static var settingsCrashTitle: String {
        tr("settings.crash_title", defaultValue: "If Herdall crashes")
    }
    static var settingsCrashSend: String {
        tr("settings.crash_send", defaultValue: "Send crash reports")
    }
    static var settingsCrashFooter: String {
        tr("settings.crash_footer", defaultValue: "A report goes to Google Firebase. It says where in the app it crashed, the error, your iPhone model and its iOS version. Nothing from your sessions is added.")
    }
    static var crashTitle: String {
        tr("crash.title", defaultValue: "Herdall crashed last time")
    }
    static var crashText: String {
        tr("crash.text", defaultValue: "Send the report? It goes to Google Firebase and says where in the app it crashed, the error, your iPhone model and its iOS version. Nothing from your sessions is added.")
    }
    static var crashSend: String {
        tr("crash.send", defaultValue: "Send")
    }
    static var crashAlways: String {
        tr("crash.always", defaultValue: "Always send")
    }
    static var crashDelete: String {
        tr("crash.delete", defaultValue: "Delete report")
    }
    static var settingsAbout: String { tr("settings.about", defaultValue: "About") }
    static var settingsVersion: String { tr("settings.version", defaultValue: "Version") }
    static var settingsWebsite: String { tr("settings.website", defaultValue: "Website") }
    static var settingsPrivacy: String { tr("settings.privacy", defaultValue: "Privacy policy") }
    static var settingsLeaveDemo: String { tr("settings.leave_demo", defaultValue: "Leave the sample data") }

    // MARK: - Computer

    static var computerLan: String { tr("computer.lan", defaultValue: "Connected on this network") }
    static var computerTailscale: String { tr("computer.tailscale", defaultValue: "Connected through Tailscale") }
    static var computerRelay: String { tr("computer.relay", defaultValue: "Connected through the relay") }
    static var computerConnecting: String { tr("computer.connecting", defaultValue: "Connecting") }
    static var computerOffline: String { tr("computer.offline", defaultValue: "Offline") }
    static var computerPaired: String { tr("computer.paired", defaultValue: "Paired") }
    static var computerRemoved: String { tr("computer.removed", defaultValue: "This phone was removed") }
    static var computerShow: String { tr("computer.show", defaultValue: "Show this computer") }
    static var computerThisPhoneCan: String { tr("computer.this_phone_can", defaultValue: "This phone can") }
    static var computerCanAnswer: String { tr("computer.can.answer", defaultValue: "Answer requests") }
    static var computerCanNotes: String { tr("computer.can.notes", defaultValue: "Send notes while an agent works") }
    static var computerCanReply: String { tr("computer.can.reply", defaultValue: "Continue finished work") }
    static var computerCanReplyOpen: String {
        tr("computer.can.reply_open", defaultValue: "Reply to open sessions")
    }
    static var computerCanPlan: String { tr("computer.can.plan", defaultValue: "Start a read-only plan") }
    static var computerCanScreenshot: String { tr("computer.can.screenshot", defaultValue: "Send screenshots") }
    static var computerCanPreview: String { tr("computer.can.preview", defaultValue: "Show changed files") }
    static var computerCanFooter: String {
        tr(
            "computer.can_footer",
            defaultValue: "You change this in Herdall on the computer."
        )
    }
    static var computerConnection: String { tr("computer.connection", defaultValue: "Connection") }
    static var computerStatus: String { tr("computer.status", defaultValue: "Status") }
    static var computerAddress: String { tr("computer.address", defaultValue: "Address") }
    static var computerRelayOnly: String { tr("computer.relay_only", defaultValue: "Relay only") }
    static var computerFingerprint: String { tr("computer.fingerprint", defaultValue: "Fingerprint") }
    static var computerDeviceId: String { tr("computer.device_id", defaultValue: "This phone's ID") }
    static var computerPower: String { tr("computer.power", defaultValue: "Power") }
    static var computerPowerPlugged: String { tr("computer.power.plugged", defaultValue: "Plugged in") }
    static var computerPowerBattery: String { tr("computer.power.battery", defaultValue: "On battery") }
    static func computerPowerBatteryPercent(_ value: Int) -> String {
        String(format: tr("computer.power.battery_percent", defaultValue: "On battery, %lld%%"), Int64(value))
    }
    static var computerKeptAwake: String { tr("computer.kept_awake", defaultValue: "Kept awake") }
    static var computerUnpair: String { tr("computer.unpair", defaultValue: "Unpair this computer") }
    static func computerUnpairTitle(_ value: String) -> String {
        String(format: tr("computer.unpair_title", defaultValue: "Unpair %@?"), value)
    }
    static var computerUnpairText: String {
        tr(
            "computer.unpair_text",
            defaultValue: "This phone stops getting updates and alerts from it until you pair again."
        )
    }
    static var computerUnpairConfirm: String { tr("computer.unpair_confirm", defaultValue: "Unpair") }

    // MARK: - Cloud sessions

    static var cloudAdd: String { tr("cloud.add", defaultValue: "Add cloud sessions") }
    static var cloudAddFooter: String {
        tr(
            "cloud.add_footer",
            defaultValue: "Shows your cloud sessions on this phone, also while your computer is off. They travel through the relay, end-to-end encrypted."
        )
    }
    static var cloudAdded: String { tr("cloud.added", defaultValue: "Added") }
    static var cloudComputers: String { tr("cloud.computers", defaultValue: "Computers and cloud") }
    static var cloudEmptyText: String {
        tr(
            "cloud.empty_text",
            defaultValue: "Sessions you start in the cloud environment you set up for Herdall show up here."
        )
    }
    static var cloudRemove: String { tr("cloud.remove", defaultValue: "Remove from this phone") }
    static var cloudRemoveConfirm: String { tr("cloud.remove_confirm", defaultValue: "Remove") }
    static var cloudRemoveText: String {
        tr(
            "cloud.remove_text",
            defaultValue: "The sessions stay on your other devices. To see them here again, add the cloud link again."
        )
    }
    static var cloudRemoveTitle: String {
        tr(
            "cloud.remove_title",
            defaultValue: "Remove cloud sessions from this phone?"
        )
    }
    static var cloudShow: String { tr("cloud.show", defaultValue: "Show cloud sessions") }
    static var cloudWatchOnly: String {
        tr(
            "cloud.watch_only",
            defaultValue: "You can only watch cloud sessions here. To answer or write, open the session where it runs."
        )
    }

    // MARK: - Note

    static func noteFor(_ value: String) -> String {
        String(format: tr("note.for", defaultValue: "Note for %@"), value)
    }
    static func noteIsReply(_ value: String) -> String {
        String(
            format: tr(
                "note.is_reply",
                defaultValue: "%@ finished in the meantime. Sending this starts a new turn."
            ),
            value
        )
    }
    static var noteWhen: String { tr("note.when", defaultValue: "Deliver") }
    static var noteNextStep: String { tr("note.next_step", defaultValue: "At the next step") }
    static var noteTurnEnd: String { tr("note.turn_end", defaultValue: "When this turn ends") }
    static var noteDiscardTitle: String { tr("note.discard_title", defaultValue: "Discard this note?") }
    static var noteKeep: String { tr("note.keep", defaultValue: "Keep writing") }

    // MARK: - Dictation

    static var voiceNoSpeech: String {
        tr(
            "voice.no_speech",
            defaultValue: "Allow speech recognition for Herdall in Settings to dictate."
        )
    }
    static var voiceNoMicrophone: String {
        tr(
            "voice.no_microphone",
            defaultValue: "Allow the microphone for Herdall in Settings to dictate."
        )
    }
    static var voiceUnavailable: String {
        tr(
            "voice.unavailable",
            defaultValue: "Dictation is not available right now."
        )
    }
    static var voiceNotInstalled: String {
        tr(
            "voice.not_installed",
            defaultValue: "This language is not installed for offline dictation. You can add it in Settings, under Keyboard."
        )
    }
    static var voiceBusy: String { tr("voice.busy", defaultValue: "The microphone is in use or not available.") }

    // MARK: - Handoff

    static var handoffTitle: String { tr("handoff.title", defaultValue: "Hand off") }
    static func handoffStillWorking(_ value: String) -> String {
        String(format: tr("handoff.still_working", defaultValue: "%@ is still working. Pause it before another agent edits the same files."), value)
    }
    static var handoffCopyBrief: String { tr("handoff.copy_brief", defaultValue: "Copy brief") }
    static var handoffShareBrief: String { tr("handoff.share_brief", defaultValue: "Share brief") }
    static var handoffShowBrief: String { tr("handoff.show_brief", defaultValue: "Read the brief") }
    static var handoffBrief: String { tr("handoff.brief", defaultValue: "Handoff brief") }
    static var handoffPlanFooter: String {
        tr(
            "handoff.plan_footer",
            defaultValue: "The plan starts on your computer and changes no files."
        )
    }
    static var handoffNoAgents: String {
        tr(
            "handoff.no_agents",
            defaultValue: "No other agent is set up on this computer."
        )
    }

    // MARK: - Pairing

    static var pairText: String {
        tr(
            "pair.text",
            defaultValue: "Open Herdall on your computer, or run herdall pair in a terminal. Then point the camera at the code."
        )
    }
    static var pairCamera: String { tr("pair.camera", defaultValue: "Camera for the pairing code") }
    static var pairCameraOff: String { tr("pair.camera_off", defaultValue: "Herdall may not use the camera") }
    static var pairCameraOffText: String {
        tr(
            "pair.camera_off_text",
            defaultValue: "Allow it in Settings, or paste the link below."
        )
    }
    static var pairCameraNone: String { tr("pair.camera_none", defaultValue: "No camera here") }
    static var pairCameraNoneText: String {
        tr(
            "pair.camera_none_text",
            defaultValue: "Paste the pairing link below instead."
        )
    }
    static var pairOpenSettings: String { tr("pair.open_settings", defaultValue: "Open Settings") }
    static var pairLink: String { tr("pair.link", defaultValue: "Pairing link") }
    static var pairLinkInstead: String { tr("pair.link_instead", defaultValue: "Or use the link") }
    static var pairNotALink: String { tr("pair.not_a_link", defaultValue: "That is not a pairing link.") }
    static var pairConnect: String { tr("pair.connect", defaultValue: "Pair") }
    static var pairBusy: String { tr("pair.busy", defaultValue: "Pairing") }
    static var pairConnectionFooter: String {
        tr(
            "pair.connection_footer",
            defaultValue: "On the same network the phone connects straight to your computer. Anywhere else it uses the relay, end-to-end encrypted."
        )
    }
    static var pairNeedsLink: String { tr("pair.needs_link", defaultValue: "Scan the code or paste the link first.") }

    // MARK: - File preview

    static var previewView: String { tr("preview.view", defaultValue: "View") }
    static var previewPage: String { tr("preview.page", defaultValue: "Page") }
    static var previewChanges: String { tr("preview.changes", defaultValue: "Changes") }
    static var previewSource: String { tr("preview.source", defaultValue: "Source") }
    static var previewCopy: String { tr("preview.copy", defaultValue: "Copy") }
    static var previewReload: String { tr("preview.reload", defaultValue: "Reload") }
    static var previewWide: String { tr("preview.wide", defaultValue: "Desktop width") }
    static var previewScripts: String { tr("preview.scripts", defaultValue: "Run scripts on this page") }
    static var previewWrap: String { tr("preview.wrap", defaultValue: "Wrap long lines") }
    static var previewLinkBlocked: String {
        tr(
            "preview.link_blocked",
            defaultValue: "Links do not open in the preview."
        )
    }
    static var previewTruncated: String {
        tr(
            "preview.truncated",
            defaultValue: "This file is long. You see the first part."
        )
    }
    static var previewEmpty: String { tr("preview.empty", defaultValue: "This file is empty") }
    static var previewNoChanges: String { tr("preview.no_changes", defaultValue: "No open changes") }
    static var previewOffTitle: String { tr("preview.off.title", defaultValue: "File preview is off") }
    static var previewFolderTitle: String { tr("preview.folder.title", defaultValue: "macOS blocks this folder") }
    static var previewFolderText: String {
        tr(
            "preview.folder.text",
            defaultValue: "Allow Herdall to read it in System Settings on your Mac, or open the file there."
        )
    }
    static var previewSecretTitle: String { tr("preview.secret.title", defaultValue: "This file may hold secrets") }
    static var previewSecretText: String {
        tr(
            "preview.secret.text",
            defaultValue: "Keys, passwords and environment files are never sent to a phone."
        )
    }
    static var previewBinaryTitle: String { tr("preview.binary.title", defaultValue: "This is not a text file") }
    static var previewBinaryText: String { tr("preview.binary.text", defaultValue: "Open it on your computer.") }
    static func previewPicture(_ name: String, _ width: Int, _ height: Int) -> String {
        String(format: tr("preview.picture", defaultValue: "%@, %lld by %lld pixels"), name, Int64(width), Int64(height))
    }
    static var previewDamagedTitle: String { tr("preview.damaged.title", defaultValue: "This image cannot be opened") }
    static var previewDamagedText: String {
        tr(
            "preview.damaged.text",
            defaultValue: "The file is damaged or not finished yet. Check it on your computer."
        )
    }
    static var previewLargeTitle: String {
        tr(
            "preview.large.title",
            defaultValue: "This image is too large for the phone"
        )
    }
    static var previewLargeText: String {
        tr(
            "preview.large.text",
            defaultValue: "Images up to 5 MB can be shown here. Open it on your computer."
        )
    }
    static var previewPixelsText: String {
        tr(
            "preview.pixels.text",
            defaultValue: "It has too many pixels to open here. Open it on your computer."
        )
    }
    static var previewChangedTitle: String { tr("preview.changed.title", defaultValue: "The file is still changing") }
    static var previewChangedText: String {
        tr(
            "preview.changed.text",
            defaultValue: "It was changed again while it was loading. Try again in a moment."
        )
    }
    static var previewUnreadableTitle: String {
        tr(
            "preview.unreadable.title",
            defaultValue: "Your computer could not read this file"
        )
    }
    static var previewBusyTitle: String { tr("preview.busy.title", defaultValue: "Your computer is busy") }
    static var previewBusyText: String {
        tr(
            "preview.busy.text",
            defaultValue: "Too many files are loading. Try again in a moment."
        )
    }
    static var previewScopeTitle: String { tr("preview.scope.title", defaultValue: "This file cannot be shown") }
    static var previewScopeText: String {
        tr(
            "preview.scope.text",
            defaultValue: "Only files this session worked on are sent to the phone."
        )
    }
    static var previewMissingTitle: String { tr("preview.missing.title", defaultValue: "The file is gone") }
    static var previewMissingText: String {
        tr(
            "preview.missing.text",
            defaultValue: "It was moved or deleted after the agent worked on it."
        )
    }
    static var previewTimeoutTitle: String {
        tr(
            "preview.timeout.title",
            defaultValue: "Your computer did not answer in time"
        )
    }
    static var previewTimeoutText: String {
        tr(
            "preview.timeout.text",
            defaultValue: "It may be asleep or on a slow connection."
        )
    }
    static var previewOfflineTitle: String {
        tr(
            "preview.offline.title",
            defaultValue: "The file could not be loaded"
        )
    }
    static var previewOfflineText: String {
        tr(
            "preview.offline.text",
            defaultValue: "Check that your computer is awake and online."
        )
    }
    static var previewUpdateTitle: String {
        tr(
            "preview.update.title",
            defaultValue: "Update Herdall on your computer"
        )
    }
    static var previewUpdateText: String {
        tr(
            "preview.update.text",
            defaultValue: "The version there cannot show files on a phone yet."
        )
    }

    // MARK: - Screenshot

    static var screenshotHint: String {
        tr(
            "screenshot.hint",
            defaultValue: "Draw on the picture to point something out."
        )
    }
    static var screenshotPicture: String { tr("screenshot.picture", defaultValue: "The screenshot") }
    static func screenshotLines(_ value: Int) -> String {
        String(format: tr("screenshot.lines", defaultValue: "%lld lines drawn"), Int64(value))
    }
    static var screenshotLineOne: String { tr("screenshot.line_one", defaultValue: "1 line drawn") }
    static var screenshotUndo: String { tr("screenshot.undo", defaultValue: "Undo last line") }
    static var screenshotClear: String { tr("screenshot.clear", defaultValue: "Remove all lines") }
    static var screenshotCaption: String { tr("screenshot.caption", defaultValue: "What to look at") }
    static var screenshotFor: String { tr("screenshot.for", defaultValue: "For") }
    static var screenshotGeneral: String { tr("screenshot.general", defaultValue: "No session, just the computer") }
    static var screenshotBroken: String { tr("screenshot.broken", defaultValue: "This picture could not be opened.") }
    static var screenshotDiscardTitle: String {
        tr(
            "screenshot.discard_title",
            defaultValue: "Discard this screenshot?"
        )
    }

    // MARK: - Lock Screen, Dynamic Island and widgets

    static var glanceNeedsYouOne: String { tr("glance.needs_you_one", defaultValue: "1 needs you") }
    static func glanceNeedYou(_ value: Int) -> String {
        String(format: tr("glance.need_you", defaultValue: "%lld need you"), Int64(value))
    }
    static func glanceFailed(_ value: Int) -> String {
        String(format: tr("glance.failed", defaultValue: "%lld failed"), Int64(value))
    }
    static func glanceWorking(_ value: Int) -> String {
        String(format: tr("glance.working", defaultValue: "%lld working"), Int64(value))
    }
    static var glanceDone: String { tr("glance.done", defaultValue: "Done") }
    static var glanceStale: String { tr("glance.stale", defaultValue: "Open Herdall to update") }
    static var glanceHidden: String { tr("glance.hidden", defaultValue: "Unlock to see the task") }
    static var widgetDescription: String { tr("widget.description", defaultValue: "Shows which agents need you.") }
    static var widgetOpenText: String { tr("widget.open_text", defaultValue: "Open the app to see your agents.") }
    static var widgetSampleTask: String { tr("widget.sample_task", defaultValue: "Rate-limit the login route") }
    static var widgetSampleLine: String {
        tr(
            "widget.sample_line",
            defaultValue: "Wants to edit src/routes/login.ts"
        )
    }
    static var widgetSampleTaskTwo: String { tr("widget.sample_task_two", defaultValue: "Move sync to a queue") }
    static var widgetSampleLineTwo: String {
        tr(
            "widget.sample_line_two",
            defaultValue: "Running the integration tests"
        )
    }
    // END app screens
}
