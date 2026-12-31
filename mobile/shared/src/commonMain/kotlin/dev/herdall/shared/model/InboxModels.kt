package dev.herdall.shared.model

import dev.herdall.shared.i18n.HerdallSharedStrings
import dev.herdall.shared.i18n.HostSwitch

/**
 * The shared inbox model: one flat list ordered by whose move it is. Every client draws these rows
 * as they are, so the wording, the order and the "can I answer this here" rules live in one place.
 * Mirrored one to one by `HerdallMacCore/InboxModels.swift`; change both together.
 */
enum class InboxSection {
    NEEDS_YOU,
    FAILED,
    DONE,
    WORKING,
    EARLIER;

    /** Localized section title and state word ("Needs you", "Failed", "Done", "Working", "Earlier"). */
    val title: String
        get() = HerdallSharedStrings.inboxSectionTitle(this)
}

/** One session as the inbox shows it. Every text is final: localized, plain and without Markdown. */
data class InboxRow(
    val session: SessionSnapshot,
    val section: InboxSection,
    val title: String,
    /** One plain sentence: what it wants, what went wrong, how it ended, or what it does now. */
    val line: String,
    /** "Step 4 of 5" while it works through real steps, else null. */
    val stepText: String?,
    val repoName: String,
    val agentName: String,
    /** "repo · Agent", plus the host when a host name was passed. */
    val place: String,
    /** The time [timeLabel] counts from (waiting since, working since, or last change). */
    val sinceMs: Long,
    /** "now", "1m", "2h", "3d"; empty when the time is unknown. */
    val timeLabel: String,
    /** Full spoken text. Starts with the state word, so state is never colour alone. */
    val accessibilityLabel: String,
    val isMuted: Boolean,
    val isPinned: Boolean,
    /** True for a finished result that was not opened yet. */
    val isUnread: Boolean,
) {
    val sessionKey: String
        get() = session.sessionKey
}

/** A non-empty inbox section with its rows in display order. */
data class InboxGroup(
    val section: InboxSection,
    val rows: List<InboxRow>,
) {
    val title: String
        get() = section.title

    /** Rows that count: muted sessions stay listed but never add to a number. */
    val count: Int
        get() = rows.count { !it.isMuted }
}

/** Whether and where a waiting session can be answered. */
enum class AnswerCapability {
    /** A live request this device may answer: show the actions. */
    ANSWER_HERE,

    /** The time to answer here ran out; the agent still asks on the computer. */
    TIMED_OUT,

    /** Somebody answered it on the computer. */
    ANSWERED_ELSEWHERE,

    /** The agent never takes answers from outside its own window. */
    ONLY_IN_AGENT,

    /** Answering is off for this device and can be switched on at the computer. */
    OFF_FOR_THIS_DEVICE,

    /** The agent asks in its terminal and there is nothing to answer here. */
    IN_TERMINAL,
}

data class AnswerState(
    val capability: AnswerCapability,
    /** Plain sentence for the place where the actions would be. */
    val sentence: String,
    /** Optional second sentence ("This one waits for you on studio-mac."). */
    val detail: String? = null,
) {
    val canAnswerHere: Boolean
        get() = capability == AnswerCapability.ANSWER_HERE

    /** True when the UI may offer the way to the setting. It never switches it on by itself. */
    val canBeSwitchedOn: Boolean
        get() = capability == AnswerCapability.OFF_FOR_THIS_DEVICE
}

/** What the text box at the bottom of a session does right now. */
enum class MessageBoxKind {
    /** Queue a note (`enqueueSteering` with [MessageBox.noteMode]). */
    RUNNING_NOTE,

    /** Continue a finished session, in its open window or as a new run (`replyIdleSession`). */
    REPLY,

    /** Free text answer to the open question (`decideGate` with `ALLOW` and `answers`). */
    ANSWER,

    /** No box; [MessageBox.reason] says why in one line. (Not `NONE`: Swift reads that as nil.) */
    UNAVAILABLE,
}

data class MessageBox(
    val kind: MessageBoxKind,
    /** Label and placeholder; empty for [MessageBoxKind.UNAVAILABLE]. */
    val placeholder: String = "",
    /** Why there is no box; null for every other kind. */
    val reason: String? = null,
    /**
     * The delivery mode a note needs for this agent. Set for [MessageBoxKind.RUNNING_NOTE], and for
     * a waiting session whose agent could still take a note (offer it in the menu, not as a box).
     */
    val noteMode: SteeringMode? = null,
    /** What to say once a note is queued; set together with [noteMode]. */
    val noteConfirmation: String? = null,
) {
    val isAvailable: Boolean
        get() = kind != MessageBoxKind.UNAVAILABLE
}

/** One limit window ("5-hour", "Weekly", "Monthly spend"). */
data class LimitWindow(
    val label: String,
    val title: String,
    val percentLeft: Int,
    val isLow: Boolean,
    val resetsAtMs: Long?,
) {
    /** "24% left". */
    val leftLine: String
        get() = HerdallSharedStrings.percentLeft(percentLeft)

    /** Non-boxed Swift-friendly helper (0 when unknown). */
    val resetsAtMsOrZero: Long
        get() = resetsAtMs ?: 0L
}

/** What is left on one agent account. The wire value is already percent left, never percent used. */
data class LimitSummary(
    val agent: AgentKind,
    val agentName: String,
    /** The window the short line talks about, see [AgentQuota.limitSummary]. */
    val headline: LimitWindow,
    val windows: List<LimitWindow>,
    val isStale: Boolean,
    /** Localized age of stale numbers ("2h ago"), null while they are fresh. */
    val staleText: String?,
) {
    val percentLeft: Int
        get() = headline.percentLeft

    /** 25% or less: show the reset time and emphasise it. */
    val isLow: Boolean
        get() = headline.isLow

    val resetsAtMs: Long?
        get() = headline.resetsAtMs

    val resetsAtMsOrZero: Long
        get() = headline.resetsAtMsOrZero

    /** "24% left". */
    val leftLine: String
        get() = headline.leftLine

    /** "Claude 24% left", for the bottom bar. */
    val barLine: String
        get() = "$agentName $leftLine"

    /** "Claude 24%", for a bar that already said "left" once. */
    val shortBarLine: String
        get() = "$agentName ${HerdallSharedStrings.percent(percentLeft)}"

    /** Spoken summary of every window. Clients append the reset time in the platform's format. */
    val accessibilityLabel: String
        get() = buildList {
            add(agentName)
            windows.forEach { add("${it.title}, ${it.leftLine}") }
            staleText?.let { add(it) }
        }.joinToString(". ")
}

/** What to do first after a usage limit stopped a session. */
enum class LimitAdviceKind {
    /** The agent usually continues by itself after the reset: leave it open. */
    WAIT,

    /** Waiting takes too long, or nothing says that it continues: another agent can. */
    HAND_OFF,
}

/** See [SessionSnapshot.limitAdvice]. The app formats the reset time, the sentences live here. */
data class LimitAdvice(
    val kind: LimitAdviceKind,
    /** When the last exhausted window resets; null when unknown. */
    val resetAtMs: Long?,
) {
    val isWait: Boolean
        get() = kind == LimitAdviceKind.WAIT

    /** Non-boxed Swift-friendly helper (0 when unknown). */
    val resetAtMsOrZero: Long
        get() = resetAtMs ?: 0L

    /**
     * The sentence for the page of the session. [day] is null for today, else "tomorrow", "Sunday" or
     * a date; [time] is the clock time. Null when there is no reset to tell about.
     */
    fun sentence(day: String?, time: String, nowMs: Long): String? = when {
        resetAtMs == null -> null
        isWait -> HerdallSharedStrings.limitWait(day, time)
        // Right after the reset "The limit resets at" is no longer true.
        resetAtMs <= nowMs -> null
        else -> HerdallSharedStrings.limitHandOff(day, time)
    }

    /** What to do before another agent takes over; null when the agent does not continue by itself. */
    fun handoffWarning(day: String?, time: String): String? =
        if (isWait) HerdallSharedStrings.limitHandoffWarning(day, time) else null
}

/** One "Continue with" row. */
data class HandoffChoice(
    val agent: AgentKind,
    /** "Codex", or "New Claude session" for the agent the session already has. */
    val name: String,
    /** Null when the computer has no limit data for the agent. */
    val percentLeft: Int?,
    /** "82% left", "Limit reached" or "No limit data". */
    val limitLine: String,
    val isLow: Boolean,
    val isExhausted: Boolean,
    val isRecommended: Boolean,
    /** The same agent again, in a fresh session. */
    val isSameAgent: Boolean,
) {
    /** Non-boxed Swift-friendly helper (-1 when unknown). */
    val percentLeftOrMinusOne: Int
        get() = percentLeft ?: -1
}

/** At or below this, a limit is low. Same threshold as the handoff suggestion. */
const val LOW_LIMIT_PERCENT: Int = 25

/** Time and duration words the inbox uses. A Kotlin object so Swift calls `InboxFormat.shared`. */
object InboxFormat {
    /** "now", "1m", "2h", "3d" (Turkish "şimdi", "1 dk", "2 sa", "3 g"); empty when unknown. */
    fun timeLabel(sinceMs: Long, nowMs: Long): String =
        if (sinceMs <= 0L) "" else HerdallSharedStrings.compactAge(minutesBetween(sinceMs, nowMs))

    /** "just now", "1 minute", "2 hours", "3 days"; empty when unknown. */
    fun spokenTime(sinceMs: Long, nowMs: Long): String =
        if (sinceMs <= 0L) "" else HerdallSharedStrings.spokenAge(minutesBetween(sinceMs, nowMs))

    /** "45 sec", "18 min", "1 h 12 min". */
    fun duration(ms: Long): String = HerdallSharedStrings.plainDuration((ms / 1000L).coerceAtLeast(0L))

    internal fun minutesBetween(sinceMs: Long, nowMs: Long): Long =
        ((nowMs - sinceMs) / 60_000L).coerceAtLeast(0L)
}

/**
 * At most [max] UTF-16 units, the "…" at the end included. Never cuts inside an emoji or an accented
 * letter.
 */
internal fun String.shortenedTo(max: Int): String {
    if (length <= max) return this
    var end = max - 1
    while (end > 0 && isInsideCharacter(end)) end--
    return take(end).trimEnd() + "\u2026"
}

private const val ZERO_WIDTH_JOINER = '\u200D'

private fun String.isInsideCharacter(index: Int): Boolean {
    val next = this[index]
    return next.isLowSurrogate() || next == ZERO_WIDTH_JOINER || this[index - 1] == ZERO_WIDTH_JOINER ||
        next.category == CharCategory.NON_SPACING_MARK || next.category == CharCategory.COMBINING_SPACING_MARK ||
        next.category == CharCategory.ENCLOSING_MARK ||
        // Skin tones follow the emoji they belong to.
        (next == '\uD83C' && getOrNull(index + 1) in '\uDFFB'..'\uDFFF')
}

// region Agent facts (verified against src/gate.rs, src/steering.rs and src/handoff.rs)

/**
 * Agents whose approvals can only be answered in their own window. `is_passive_only_agent` names
 * Antigravity and Cline; the hooks of Windsurf and Devin are passive as well (`is_supported_gate_event` is false).
 */
internal val AgentKind.isPassiveOnly: Boolean
    get() = when (this) {
        AgentKind.ANTIGRAVITY, AgentKind.CLINE, AgentKind.WINDSURF, AgentKind.DEVIN -> true
        else -> false
    }

/** The delivery mode that reaches the agent soonest, or null when it takes no notes at all. */
internal val AgentKind.preferredNoteMode: SteeringMode?
    get() = when (this) {
        AgentKind.CLAUDE, AgentKind.ANTIGRAVITY, AgentKind.GEMINI, AgentKind.OPENCODE, AgentKind.CLINE ->
            SteeringMode.WHISPER
        // Codex reads notes only when a turn ends; a whisper note would never be delivered.
        AgentKind.CODEX -> SteeringMode.TURN_END
        AgentKind.GROK, AgentKind.WINDSURF, AgentKind.DEVIN, AgentKind.CUSTOM -> null
    }

// endregion

/** Builds the inbox texts. Kept apart from [SessionSnapshot] so the wire model stays readable. */
internal object InboxPresenter {
    /** A fallback belongs to the current request when it was recorded at most this much earlier. */
    private const val FALLBACK_MATCH_MS = 60_000L
    private const val MAX_INLINE_PATH = 48
    private const val MAX_LINE = 200

    /** Every break Unicode knows, like `.newlines` in Swift: a hidden second line must show as "…". */
    private val LINE_BREAK = Regex("[\\n-\\r\\u0085\\u2028\\u2029]")

    private val EDIT_TOOLS = setOf(
        "edit", "write", "multiedit", "edit_file", "write_file", "write_to_file", "replace_file_content",
        "multi_replace_file_content", "replace_in_file", "apply_patch", "write_code", "notebookedit",
        "replace", "patch", "create_file",
    )
    private val COMMAND_TOOLS = setOf("bash", "run_command", "shell", "exec", "terminal", "run_shell_command")
    private val READ_TOOLS = setOf("read", "read_file", "view_file", "view")
    private val PLAN_TOOLS = setOf("exitplanmode", "exit_plan_mode", "approve_plan", "submit_plan")
    private val APPROVE_TOOL_REGEX = Regex("^Approve .+\\?$")

    fun section(session: SessionSnapshot, seenOutcomes: Map<String, Long>): InboxSection = when {
        session.status == SessionStatus.WAITING_INPUT -> InboxSection.NEEDS_YOU
        session.keptOpen -> InboxSection.EARLIER
        session.status == SessionStatus.ERROR -> InboxSection.FAILED
        session.status == SessionStatus.RUNNING -> InboxSection.WORKING
        hasUnseenOutcome(session, seenOutcomes) -> InboxSection.DONE
        else -> InboxSection.EARLIER
    }

    fun groups(
        sessions: List<SessionSnapshot>,
        seenOutcomes: Map<String, Long>,
        nowMs: Long,
        hostName: String?,
    ): List<InboxGroup> {
        val bySection = sessions
            .distinctBy { it.sessionKey }
            .groupBy { section(it, seenOutcomes) }
        return InboxSection.entries.mapNotNull { section ->
            val members = bySection[section] ?: return@mapNotNull null
            InboxGroup(
                section = section,
                rows = members.sortedWith(comparator(section)).map { row(it, section, nowMs, hostName) },
            )
        }
    }

    private fun comparator(section: InboxSection): Comparator<SessionSnapshot> {
        val unmutedFirst = compareBy<SessionSnapshot> { it.muted }
        return when (section) {
            InboxSection.NEEDS_YOU -> unmutedFirst
                .thenByDescending { it.pinned }
                .thenBy { sinceMs(it, section) }
            // Session start, not the last event: a row must not move while its session works.
            InboxSection.WORKING -> unmutedFirst
                .thenByDescending { it.pinned }
                .thenBy { it.startedAtMs.takeIf { ms -> ms > 0L } ?: it.statusChangedAtMs }
            InboxSection.FAILED, InboxSection.DONE, InboxSection.EARLIER -> unmutedFirst
                .thenByDescending { sinceMs(it, section) }
        }.thenBy { it.sessionKey }
    }

    fun sinceMs(session: SessionSnapshot, section: InboxSection): Long {
        fun firstKnown(vararg candidates: Long?): Long = candidates.firstOrNull { it != null && it > 0L } ?: 0L
        return when (section) {
            InboxSection.NEEDS_YOU ->
                firstKnown(session.waiting?.sinceMs, session.statusChangedAtMs, session.lastEventAtMs)
            InboxSection.WORKING ->
                firstKnown(session.statusChangedAtMs, session.startedAtMs, session.lastEventAtMs)
            InboxSection.FAILED, InboxSection.DONE, InboxSection.EARLIER ->
                firstKnown(session.lastEventAtMs, session.statusChangedAtMs)
        }
    }

    fun row(session: SessionSnapshot, section: InboxSection, nowMs: Long, hostName: String?): InboxRow {
        val title = plain(session.displayTitle).ifEmpty { session.plainAgentName }
        val line = line(session)
        val step = session.stepText.takeIf { section == InboxSection.WORKING }
        val since = sinceMs(session, section)
        val place = place(session, hostName)
        return InboxRow(
            session = session,
            section = section,
            title = title,
            line = line,
            stepText = step,
            repoName = session.repoGroupTitle.trim().ifEmpty { session.plainAgentName },
            agentName = session.plainAgentName,
            place = place,
            sinceMs = since,
            timeLabel = InboxFormat.timeLabel(since, nowMs),
            accessibilityLabel = listOf(
                section.title,
                title,
                line,
                step.orEmpty(),
                place.replace(" · ", ", "),
                InboxFormat.spokenTime(since, nowMs),
                if (session.pinned) HerdallSharedStrings.pinnedWord() else "",
                if (session.muted) HerdallSharedStrings.mutedWord() else "",
            ).map { it.trim().trimEnd('.') }.filter { it.isNotEmpty() }.joinToString(". "),
            isMuted = session.muted,
            isPinned = session.pinned,
            isUnread = section == InboxSection.DONE,
        )
    }

    fun place(session: SessionSnapshot, hostName: String?): String =
        listOf(session.repoGroupTitle.trim(), agentOnHost(session, hostName))
            .filter { it.isNotEmpty() }
            .joinToString(" · ")

    fun agentOnHost(session: SessionSnapshot, hostName: String?): String {
        // The computer that lists a cloud session is not the one it runs on.
        if (session.cloud != null) return HerdallSharedStrings.agentInCloud(session.plainAgentName)
        val host = hostName?.trim()?.takeIf { it.isNotEmpty() } ?: return session.plainAgentName
        return HerdallSharedStrings.agentOnHost(session.plainAgentName, hostDisplayName(host))
    }

    fun detailStatus(session: SessionSnapshot, hostName: String?, nowMs: Long): String {
        // Seen or unseen makes no difference to the words here: both finished. How it ended does.
        val section = section(session.copy(keptOpen = false), emptyMap())
        val since = sinceMs(session, section)
        if (since <= 0L) return agentOnHost(session, hostName)
        val minutes = InboxFormat.minutesBetween(since, nowMs)
        val state = when {
            session.status == SessionStatus.STALE -> HerdallSharedStrings.noNewsFor(minutes)
            session.status == SessionStatus.IDLE && !hasFinishedSomething(session) -> HerdallSharedStrings.idleFor(minutes)
            else -> HerdallSharedStrings.stateWithTime(section, minutes)
        }
        return "${agentOnHost(session, hostName)} · $state"
    }

    /** False for a session that was only opened: it is idle, not finished. */
    private fun hasFinishedSomething(session: SessionSnapshot): Boolean =
        session.isCompletedState || (session.lastTurnDurationMs ?: 0L) >= 1000L || session.outcomeCollapsedLead != null

    // region The one plain line

    fun line(session: SessionSnapshot): String = when (session.status) {
        SessionStatus.WAITING_INPUT -> waitingLine(session.waiting)
        SessionStatus.ERROR -> failedLine(session)
        SessionStatus.RUNNING -> workingLine(session)
        SessionStatus.IDLE, SessionStatus.ENDED -> finishedLine(session)
        SessionStatus.STALE -> HerdallSharedStrings.noNewsLine()
    }

    private fun waitingLine(waiting: WaitingState?): String {
        if (waiting == null) return waitingReasonLabel(WaitReason.UNKNOWN)
        val gate = waiting.gate
        val question = (gate?.questions.orEmpty() + waiting.questions)
            .firstOrNull { it.question.isNotBlank() }
            ?.let { plain(it.question) }
        if (!question.isNullOrEmpty()) return question
        if (gate != null) return gateLine(gate)

        val tool = waiting.toolName?.trim().orEmpty()
        val target = waiting.targetSummary?.trim()?.takeIf { it.isNotEmpty() }
        val message = waiting.messagePreview?.trim()?.takeIf { it.isNotEmpty() && !isGenericMessage(it) }
        if (tool.lowercase() in PLAN_TOOLS) return HerdallSharedStrings.wantsPlanReview()
        if (waiting.messagePreview?.trim().equals("Waiting for your review", ignoreCase = true)) {
            return HerdallSharedStrings.wantsReview()
        }
        if (waiting.reason == WaitReason.PERMISSION && tool.isNotEmpty()) {
            if (target == null && message != null && !isCommandTool(tool)) return plain(message)
            return toolLine(tool, target ?: message)
        }
        if (waiting.reason == WaitReason.PERMISSION && target != null) {
            return HerdallSharedStrings.wantsToRun(oneLineCommand(target))
        }
        return message?.let { plain(it) }?.takeIf { it.isNotEmpty() } ?: waitingReasonLabel(waiting.reason)
    }

    private fun gateLine(gate: PendingGateInfo): String = when (gate.kind) {
        GatePromptKind.PLAN_APPROVAL -> HerdallSharedStrings.wantsPlanReview()
        GatePromptKind.QUESTION ->
            plain(gate.commandPreview).takeIf { it.isNotEmpty() && !it.startsWith("{") }
                ?: waitingReasonLabel(WaitReason.QUESTION)
        GatePromptKind.FILE_EDIT -> toolLine("edit", gate.targetPath)
        GatePromptKind.COMMAND -> HerdallSharedStrings.wantsToRun(oneLineCommand(gate.commandPreview))
        // The preview of an unknown tool is its raw JSON input: name the tool instead.
        GatePromptKind.GENERIC -> toolLine(gate.toolName, gate.targetPath)
    }

    private fun toolLine(tool: String, target: String?): String {
        val low = tool.trim().lowercase()
        val clean = target?.trim()?.takeIf { it.isNotEmpty() }
        return when {
            low in EDIT_TOOLS -> HerdallSharedStrings.wantsToEdit(clean?.let { inlinePath(it) })
            isCommandTool(low) -> HerdallSharedStrings.wantsToRun(clean?.let { oneLineCommand(it) }.orEmpty())
            low in READ_TOOLS && clean != null -> HerdallSharedStrings.wantsToRead(inlinePath(clean))
            else -> HerdallSharedStrings.wantsToUse(plainToolName(tool))
        }
    }

    private fun isCommandTool(tool: String): Boolean {
        val low = tool.trim().lowercase()
        return low in COMMAND_TOOLS || low.contains("command")
    }

    /** `mcp__tracker__create_issue` reads as "create issue"; plain names stay as they are. */
    private fun plainToolName(tool: String): String {
        val clean = tool.trim()
        if (!clean.startsWith("mcp__")) return clean
        return clean.substringAfterLast("__").replace('_', ' ').trim().ifEmpty { clean }
    }

    /** Texts the daemon or an adapter writes when it knows nothing more than "it is waiting". */
    private fun isGenericMessage(message: String): Boolean {
        val low = message.lowercase()
        return low.startsWith("tool approval needed") ||
            low == "waiting for your review" ||
            low == "waiting for approval" ||
            low == "waiting for your answer" ||
            low == "waiting for input" ||
            APPROVE_TOOL_REGEX.matches(message)
    }

    private fun failedLine(session: SessionSnapshot): String {
        if (session.isQuotaLimitError) return HerdallSharedStrings.hitUsageLimit()
        return session.lastError?.let { firstLine(it) }
            ?: session.digest?.headline?.let { firstLine(it) }
            ?: HerdallSharedStrings.stoppedWithError()
    }

    private fun workingLine(session: SessionSnapshot): String {
        val subagents = session.runningSubagentsCount
        if (subagents > 0) return HerdallSharedStrings.subagentsRunning(subagents)
        session.activeStepHeadline?.let { plain(it) }?.takeIf { it.isNotEmpty() }?.let { return it }
        session.run?.pulse?.let { firstLine(it) }?.let { return it }
        // Written by the daemon and never Markdown: `__init__.py` must keep its underscores.
        session.digest?.headline?.let { oneLineCommand(it) }?.takeIf { it.isNotEmpty() }
            ?.let { return HerdallSharedStrings.activityLine(it) }
        val tool = session.activeTools.lastOrNull() ?: return InboxSection.WORKING.title
        val target = tool.targetSummary?.trim()?.takeIf { it.isNotEmpty() }
        val low = tool.name.trim().lowercase()
        return when {
            low in EDIT_TOOLS && target != null -> HerdallSharedStrings.activityLine("Editing ${inlinePath(target)}")
            low in READ_TOOLS && target != null -> HerdallSharedStrings.activityLine("Reading ${inlinePath(target)}")
            isCommandTool(low) && target != null -> HerdallSharedStrings.activityLine("Running ${oneLineCommand(target)}")
            else -> InboxSection.WORKING.title
        }
    }

    private fun finishedLine(session: SessionSnapshot): String {
        val duration = session.lastTurnDurationMs
        if (duration != null && duration >= 1000L) return HerdallSharedStrings.finishedIn(InboxFormat.duration(duration))
        session.outcomeCollapsedLead?.let { plain(it) }?.takeIf { it.isNotEmpty() }?.let { return it }
        session.run?.pulse?.let { firstLine(it) }?.let { return it }
        return if (session.isCompletedState) HerdallSharedStrings.finishedLine() else HerdallSharedStrings.idleLine()
    }

    private fun plain(raw: String): String = capped(stripOutcomeMarkdownToPlainText(raw))

    private fun firstLine(raw: String): String? =
        raw.splitToSequence(LINE_BREAK).map { plain(it) }.firstOrNull { it.isNotEmpty() }

    private fun oneLineCommand(raw: String): String {
        val lines = raw.split(LINE_BREAK).map { it.trim() }.filter { it.isNotEmpty() }
        val first = lines.firstOrNull() ?: return ""
        return capped(if (lines.size > 1) "$first \u2026" else first)
    }

    private fun capped(text: String): String = text.shortenedTo(MAX_LINE)

    /** Paths inside the repository stay whole while they fit; long or absolute ones keep two parts. */
    internal fun inlinePath(raw: String): String {
        val clean = raw.trim().replace('\\', '/')
        val isInsideRepo = !clean.startsWith("/") && !clean.startsWith("~") && !clean.contains(":/")
        return if (isInsideRepo && clean.length <= MAX_INLINE_PATH) clean else shortenFilePath(clean)
    }

    // endregion

    // region Answering

    fun answerState(
        session: SessionSnapshot,
        capabilities: HostCapabilities,
        hostName: String?,
        nowMs: Long,
    ): AnswerState? {
        if (session.status != SessionStatus.WAITING_INPUT) return null
        if (session.cloud != null) {
            return AnswerState(AnswerCapability.IN_TERMINAL, HerdallSharedStrings.answerInCloud(session.plainAgentName))
        }
        val capability = answerCapability(session, capabilities, nowMs)
        val agent = session.plainAgentName
        // Desktop and editor sessions ask in the app's window, not in a terminal.
        val inWindow = session.surface == AgentSurface.IDE || session.surface == AgentSurface.DESKTOP
        val host = hostName?.let { hostDisplayName(it) }
        return AnswerState(
            capability = capability,
            sentence = HerdallSharedStrings.answerSentence(
                capability,
                agent,
                host,
                inWindow,
                switch = when {
                    !capabilities.isLinux -> HostSwitch.APP
                    // `herdall gate` knows only Claude Code.
                    session.agent == AgentKind.CLAUDE -> HostSwitch.COMMAND
                    else -> HostSwitch.NONE
                },
            ),
            detail = if (capability == AnswerCapability.ONLY_IN_AGENT) {
                HerdallSharedStrings.waitsOnHost(host)
            } else {
                null
            },
        )
    }

    private fun answerCapability(
        session: SessionSnapshot,
        capabilities: HostCapabilities,
        nowMs: Long,
    ): AnswerCapability {
        val waiting = session.waiting
        val gate = waiting?.gate
        if (gate != null) {
            // 0 means an older daemon sent no deadline; the daemon stays the judge of it.
            if (gate.expiresAtMs in 1L..nowMs) return AnswerCapability.TIMED_OUT
            return if (capabilities.canApprove && gate.remoteAllowed) {
                AnswerCapability.ANSWER_HERE
            } else {
                AnswerCapability.OFF_FOR_THIS_DEVICE
            }
        }
        if (session.agent.isPassiveOnly) return AnswerCapability.ONLY_IN_AGENT
        val fallback = session.visibleGateFallback(nowMs)
            ?.takeIf { it.atMs + FALLBACK_MATCH_MS >= (waiting?.sinceMs ?: 0L) }
        when (fallback?.reasonKind) {
            GateFallbackReason.TIMEOUT -> return AnswerCapability.TIMED_OUT
            GateFallbackReason.ANSWERED_ON_HOST -> return AnswerCapability.ANSWERED_ELSEWHERE
            GateFallbackReason.SHUTDOWN, GateFallbackReason.UNKNOWN -> return AnswerCapability.IN_TERMINAL
            null -> Unit
        }
        val couldBeAnswered = !capabilities.canApprove && !session.isRemoteApprovalOff
        return if (couldBeAnswered) AnswerCapability.OFF_FOR_THIS_DEVICE else AnswerCapability.IN_TERMINAL
    }

    // endregion

    // region Message box

    fun noteConfirmation(session: SessionSnapshot, mode: SteeringMode): String {
        val inTurn = session.status == SessionStatus.RUNNING || session.status == SessionStatus.WAITING_INPUT
        return HerdallSharedStrings.noteConfirmation(session.plainAgentName, mode, inTurn)
    }

    fun messageBox(
        session: SessionSnapshot,
        capabilities: HostCapabilities,
        hostName: String?,
        nowMs: Long,
        limitAdvice: LimitAdvice?,
    ): MessageBox {
        val agent = session.plainAgentName
        val host = hostName?.let { hostDisplayName(it) }
        val noteMode = session.agent.preferredNoteMode?.takeIf { capabilities.canSteer }
        val confirmation = noteMode?.let { noteConfirmation(session, it) }

        // On Linux only replies to open sessions have a command.
        val messageSwitch = if (capabilities.isLinux) HostSwitch.NONE else HostSwitch.APP
        val replySwitch = if (capabilities.isLinux) HostSwitch.COMMAND else HostSwitch.APP

        fun note() = MessageBox(
            kind = MessageBoxKind.RUNNING_NOTE,
            placeholder = HerdallSharedStrings.noteBoxLabel(agent),
            noteMode = noteMode,
            noteConfirmation = confirmation,
        )

        fun unavailable(reason: String) = MessageBox(kind = MessageBoxKind.UNAVAILABLE, reason = reason)

        fun reply() = MessageBox(kind = MessageBoxKind.REPLY, placeholder = HerdallSharedStrings.replyBoxLabel(agent))

        /** A new run continues the session. */
        fun resume() = when {
            !session.supportsIdleCliResume -> unavailable(HerdallSharedStrings.cannotContinueHere(agent, host))
            capabilities.remoteIdleReplyEnabled -> reply()
            else -> unavailable(HerdallSharedStrings.repliesOff(host, switch = messageSwitch))
        }

        /** Never a note: an agent that has finished does not read it. */
        fun finished(route: String) = when (route) {
            "open" ->
                if (capabilities.remoteOpenReplyEnabled) {
                    reply()
                } else {
                    unavailable(HerdallSharedStrings.openRepliesOff(host, switch = replySwitch))
                }
            "setup" -> unavailable(
                if (capabilities.openReplyEnabled) {
                    HerdallSharedStrings.openReplyNeedsRestart()
                } else {
                    HerdallSharedStrings.openReplyNeedsSwitch(agent, host, switch = replySwitch)
                },
            )
            "stopped" -> unavailable(HerdallSharedStrings.stoppedByYou(agent))
            "closed" -> resume()
            // `terminal`, and whatever a newer computer may say.
            else -> unavailable(HerdallSharedStrings.replyInItsWindow(agent))
        }

        if (session.cloud != null) {
            return unavailable(
                if (session.status == SessionStatus.WAITING_INPUT) {
                    HerdallSharedStrings.answerInCloud(agent)
                } else {
                    HerdallSharedStrings.replyInCloud(agent)
                },
            )
        }
        return when (session.status) {
            SessionStatus.WAITING_INPUT -> {
                val answer = answerState(session, capabilities, hostName, nowMs)
                val questions = session.waiting?.gate?.questions.orEmpty()
                val isLiveQuestion = answer?.canAnswerHere == true &&
                    session.waiting?.gate?.kind == GatePromptKind.QUESTION
                if (isLiveQuestion && questions.size == 1) {
                    MessageBox(
                        kind = MessageBoxKind.ANSWER,
                        placeholder = HerdallSharedStrings.answerBoxLabel(questions.first().options.isNotEmpty()),
                    )
                } else {
                    val reason = when {
                        isLiveQuestion && questions.size > 1 -> HerdallSharedStrings.answerEachQuestion()
                        answer?.canAnswerHere == true -> HerdallSharedStrings.answerRequestFirst()
                        else -> answer?.sentence.orEmpty()
                    }
                    unavailable(reason).copy(noteMode = noteMode, noteConfirmation = confirmation)
                }
            }

            SessionStatus.RUNNING -> when {
                session.agent.preferredNoteMode == null -> unavailable(HerdallSharedStrings.takesNoNotes(agent))
                noteMode == null -> unavailable(HerdallSharedStrings.notesOff(host, switch = messageSwitch))
                else -> note()
            }

            SessionStatus.ERROR, SessionStatus.IDLE, SessionStatus.ENDED, SessionStatus.STALE -> {
                val route = session.replyRoute
                val canResume = session.supportsIdleCliResume && session.status != SessionStatus.STALE
                when {
                    session.isQuotaLimitError -> unavailable(
                        if (limitAdvice?.isWait == true) {
                            HerdallSharedStrings.hitUsageLimitSentence(agent)
                        } else {
                            HerdallSharedStrings.continueWithAnother(agent)
                        },
                    )
                    route != null -> finished(route)
                    // An older computer does not say where a reply goes.
                    canResume && capabilities.remoteIdleReplyEnabled -> reply()
                    noteMode != null && session.status != SessionStatus.ENDED -> note()
                    canResume -> resume()
                    else -> unavailable(HerdallSharedStrings.cannotContinueHere(agent, host))
                }
            }
        }
    }

    // endregion

    // region Limits

    fun limitSummary(quota: AgentQuota, nowMs: Long): LimitSummary? {
        val visible = quota.visibleWindows(nowMs)
        val windows = visible.map { w ->
            val left = w.remainingPct.coerceIn(0, 100)
            LimitWindow(
                label = w.label,
                title = HerdallSharedStrings.limitWindowTitle(w.label, w.period, w.isSpend),
                percentLeft = left,
                isLow = left <= LOW_LIMIT_PERCENT,
                resetsAtMs = w.resetsAtMs,
            )
        }
        val first = windows.firstOrNull() ?: return null
        val tightest = windows.minBy { it.percentLeft }
        val stale = quota.isStale(nowMs)
        return LimitSummary(
            agent = quota.agent,
            agentName = quota.agent.plainName,
            headline = if (tightest.isLow && tightest.percentLeft < first.percentLeft) tightest else first,
            windows = windows,
            isStale = stale,
            staleText = if (stale) {
                HerdallSharedStrings.updatedAgo(InboxFormat.timeLabel(quota.updatedAtMs.coerceAtLeast(1L), nowMs))
            } else {
                null
            },
        )
    }

    /** Claude resumes a minute or two after the reset; until then the advice must not change. */
    private const val RESET_GRACE_MS = 10L * 60_000L
    private const val LONGEST_WAIT_MS = 24L * 60L * 60_000L

    /**
     * Reads the windows as they came, not [AgentQuota.visibleWindows]: those end one minute after the
     * reset, before Claude had time to continue.
     */
    fun limitAdvice(session: SessionSnapshot, quotas: List<AgentQuota>, nowMs: Long): LimitAdvice? {
        if (!session.isQuotaLimitError || session.cloud != null) return null
        val exhausted = quotas.firstOrNull { it.agent == session.agent }?.windows.orEmpty().filter { window ->
            window.remainingPct <= 0 && window.resetsAtMs.let { it == null || it >= nowMs - RESET_GRACE_MS }
        }
        val resetAtMs = exhausted.mapNotNull { it.resetsAtMs }.maxOrNull()
        val autoResume = session.quotaAutoResume?.stateKind
        val waits = session.agent == AgentKind.CLAUDE &&
            resetAtMs != null && resetAtMs - nowMs <= LONGEST_WAIT_MS &&
            exhausted.none { it.isSpend } &&
            autoResume != QuotaAutoResumeState.DISABLED && autoResume != QuotaAutoResumeState.STALE
        return LimitAdvice(if (waits) LimitAdviceKind.WAIT else LimitAdviceKind.HAND_OFF, resetAtMs)
    }

    fun handoffChoices(
        response: HandoffResponse,
        limits: List<LimitSummary>,
    ): List<HandoffChoice> = response.candidates.map { candidate ->
        // The limit list and this list must never show two numbers for one account.
        val known = limits.firstOrNull { it.agent == candidate.agent }
        val left = when {
            candidate.exhausted -> 0
            known != null -> known.percentLeft
            else -> candidate.bindingRemainingPct?.coerceIn(0, 100)
        }
        val isSameAgent = candidate.agent == response.sourceAgent
        HandoffChoice(
            agent = candidate.agent,
            name = candidate.agent.plainName.let { if (isSameAgent) HerdallSharedStrings.newSession(it) else it },
            percentLeft = left,
            limitLine = when (left) {
                null -> HerdallSharedStrings.noLimitData()
                0 -> HerdallSharedStrings.limitReached()
                else -> HerdallSharedStrings.percentLeft(left)
            },
            isLow = left != null && left <= LOW_LIMIT_PERCENT,
            isExhausted = left == 0,
            isRecommended = candidate.agent == response.recommendedTarget,
            isSameAgent = isSameAgent,
        )
    }

    // endregion
}
