package dev.herdall.shared.model

import dev.herdall.shared.i18n.HerdallSharedStrings
import kotlinx.serialization.KSerializer
import kotlinx.serialization.EncodeDefault
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.Transient
import kotlinx.serialization.builtins.nullable
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.descriptors.nullable
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.JsonDecoder
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.longOrNull

@Serializable
enum class AgentKind {
    @SerialName("antigravity") ANTIGRAVITY,
    @SerialName("claude") CLAUDE,
    @SerialName("grok") GROK,
    @SerialName("codex") CODEX,
    @SerialName("gemini") GEMINI,
    @SerialName("opencode") OPENCODE,
    @SerialName("windsurf") WINDSURF,
    @SerialName("cline") CLINE,

    /** Only its cloud sessions. */
    @SerialName("devin") DEVIN,
    @SerialName("custom") CUSTOM;

    val displayName: String
        get() = when (this) {
            ANTIGRAVITY -> "Antigravity"
            CLAUDE -> "Claude"
            GROK -> "Grok Build"
            CODEX -> "Codex"
            GEMINI -> "Gemini CLI"
            OPENCODE -> "OpenCode"
            WINDSURF -> "Windsurf"
            CLINE -> "Cline"
            DEVIN -> "Devin"
            CUSTOM -> "Harness"
        }

    /** Everyday name for sentences: "Gemini", not "Gemini CLI". */
    val plainName: String
        get() = when (this) {
            GEMINI -> "Gemini"
            CUSTOM -> HerdallSharedStrings.genericAgentName()
            else -> displayName
        }

    val wireName: String
        get() = name.lowercase()
}

@Serializable
enum class AgentSurface {
    @SerialName("cli") CLI,
    @SerialName("desktop") DESKTOP,
    @SerialName("ide") IDE,
    @SerialName("unknown") UNKNOWN;

    val displayName: String
        get() = when (this) {
            CLI -> "CLI"
            DESKTOP -> "Desktop"
            IDE -> "IDE"
            UNKNOWN -> "Local"
        }
}

@Serializable
enum class SessionStatus {
    @SerialName("running") RUNNING,
    @SerialName("waiting_input") WAITING_INPUT,
    @SerialName("idle") IDLE,
    @SerialName("error") ERROR,
    @SerialName("stale") STALE,
    @SerialName("ended") ENDED;

    val isAttentionRequired: Boolean
        get() = this == WAITING_INPUT || this == ERROR

    val isActive: Boolean
        get() = this == RUNNING || this == WAITING_INPUT

    val badge: String
        get() = when (this) {
            RUNNING -> "RUN"
            WAITING_INPUT -> "WAIT"
            IDLE -> "IDLE"
            ERROR -> "ERR"
            STALE -> "STALE"
            ENDED -> "END"
        }

    val priority: Int
        get() = when (this) {
            WAITING_INPUT -> 0
            ERROR -> 1
            RUNNING -> 2
            IDLE -> 3
            STALE -> 4
            ENDED -> 5
        }
}

@Serializable
enum class WaitReason {
    @SerialName("permission") PERMISSION,
    @SerialName("question") QUESTION,
    @SerialName("unknown") UNKNOWN
}

@Serializable
data class ActiveTool(
    @SerialName("tool_call_id") val toolCallId: String? = null,
    val name: String,
    @SerialName("target_summary") val targetSummary: String? = null,
    @SerialName("started_at_ms") val startedAtMs: Long = 0L,
)

@Serializable
enum class GateDecision(val wireValue: String) {
    @SerialName("allow") ALLOW("allow"),
    @SerialName("deny") DENY("deny"),
    @SerialName("defer") DEFER_LOCAL("defer"),
}

@Serializable
enum class GatePromptKind {
    @SerialName("command") COMMAND,
    @SerialName("file_edit") FILE_EDIT,
    @SerialName("plan_approval") PLAN_APPROVAL,
    @SerialName("question") QUESTION,
    @SerialName("generic") GENERIC,
}

@Serializable
data class FileLineDelta(
    val added: Int = 0,
    val removed: Int = 0,
)

@Serializable
enum class AdvisoryKind {
    @SerialName("file_collision") FILE_COLLISION,
    @SerialName("repo_concurrent_edit") REPO_CONCURRENT_EDIT,
    @SerialName("fix_loop") FIX_LOOP,
    @SerialName("tool_stall") TOOL_STALL,
    @SerialName("context_rot") CONTEXT_ROT,
}

@Serializable
enum class AdvisorySeverity {
    @SerialName("info") INFO,
    @SerialName("warning") WARNING,
    @SerialName("critical") CRITICAL,
}

enum class ProactiveHandoffSignal {
    QUOTA_EXHAUSTED,
    FIX_LOOP,
    TOOL_STALL,
    LOW_RUNWAY,
    CONTEXT_ROT;

}

@Serializable
data class SessionAdvisory(
    val id: String,
    val kind: AdvisoryKind = AdvisoryKind.REPO_CONCURRENT_EDIT,
    val severity: AdvisorySeverity = AdvisorySeverity.WARNING,
    val title: String = "",
    val detail: String? = null,
    @SerialName("related_sessions") val relatedSessions: List<String> = emptyList(),
    @SerialName("target_path") val targetPath: String? = null,
    @SerialName("since_ms") val sinceMs: Long = 0L,
)

@Serializable
data class HostPowerState(
    @SerialName("on_ac") val onAc: Boolean = false,
    @SerialName("battery_pct") val batteryPct: Int? = null,
    @SerialName("awake_guard_active") val awakeGuardActive: Boolean = false,
    @SerialName("updated_at_ms") val updatedAtMs: Long = 0L,
)

@Serializable
enum class GateRiskLevel {
    @SerialName("low") LOW,
    @SerialName("medium") MEDIUM,
    @SerialName("high") HIGH;

    val badgeLabel: String
        get() = HerdallSharedStrings.gateRiskBadgeLabel(this)
}

@Serializable
data class GateQuestionOption(
    val label: String,
    @SerialName("description") val detail: String? = null,
)

@Serializable
data class GateQuestionItem(
    val header: String? = null,
    val question: String = "",
    @SerialName("multi_select") val multiSelect: Boolean = false,
    val options: List<GateQuestionOption> = emptyList(),
)

@Serializable
data class PendingGateInfo(
    @SerialName("gate_id") val gateId: String,
    @SerialName("payload_digest") val payloadDigest: String,
    @SerialName("tool_name") val toolName: String = "Tool",
    @SerialName("command_preview") val commandPreview: String = "",
    @SerialName("expires_at_ms") val expiresAtMs: Long = 0L,
    @SerialName("remote_allowed") val remoteAllowed: Boolean = false,
    val kind: GatePromptKind = GatePromptKind.COMMAND,
    @SerialName("target_path") val targetPath: String? = null,
    @SerialName("diff_preview") val diffPreview: String? = null,
    @SerialName("plan_preview") val planPreview: String? = null,
    @SerialName("lines_added") val linesAdded: Int? = null,
    @SerialName("lines_removed") val linesRemoved: Int? = null,
    @SerialName("risk_level") val riskLevel: GateRiskLevel = GateRiskLevel.MEDIUM,
    @SerialName("risk_reasons") val riskReasons: List<String> = emptyList(),
    @SerialName("session_rule_suggestion") val sessionRuleSuggestion: String? = null,
    val questions: List<GateQuestionItem> = emptyList(),
    /**
     * Latest deadline "More time" can reach. Present only for lease-capable gates (Claude Code and
     * Codex on a daemon that supports `/v1/gate/extend`); absent on older daemons and other agents.
     */
    @SerialName("max_expires_at_ms") val maxExpiresAtMs: Long? = null,
) {
    /** True while "More time" can still move the deadline (the lease is below its cap). */
    val isExtendable: Boolean
        get() = maxExpiresAtMs != null && maxExpiresAtMs > expiresAtMs

    /** Whole seconds left in the window, never negative. */
    fun remainingSeconds(nowMs: Long): Long = gateRemainingSeconds(expiresAtMs, nowMs)

    /** "Answer here for 0:47": how long this device can still answer. */
    fun answerWindowLabel(nowMs: Long): String {
        val rem = remainingSeconds(nowMs)
        return HerdallSharedStrings.answerHereFor("${rem / 60L}:${(rem % 60L).toString().padStart(2, '0')}")
    }

    /** Spoken countdown, e.g. "Expires in 2 minutes 54 seconds". */
    fun countdownAccessibilityLabel(nowMs: Long): String =
        formatGateCountdownAccessibility(expiresAtMs, nowMs)

}

@Serializable
enum class SteeringMode {
    @SerialName("whisper") WHISPER,
    @SerialName("turn_end") TURN_END;

    val wireValue: String
        get() = when (this) {
            WHISPER -> "whisper"
            TURN_END -> "turn_end"
        }
}

@Serializable
data class CatchUpDigest(
    @SerialName("since_ms") val sinceMs: Long = 0L,
    @SerialName("generated_at_ms") val generatedAtMs: Long = 0L,
    @SerialName("completed_turns") val completedTurns: Int = 0,
    @SerialName("files_touched_count") val filesTouchedCount: Int = 0,
    @SerialName("waiting_count") val waitingCount: Int = 0,
    @SerialName("error_count") val errorCount: Int = 0,
    @SerialName("quota_exhausted_count") val quotaExhaustedCount: Int = 0,
    val highlights: List<String> = emptyList(),
) {
    val hasNoteworthyActivity: Boolean
        get() = completedTurns > 0 || waitingCount > 0 || errorCount > 0 || filesTouchedCount > 0

    companion object {
        fun synthesize(sessions: Collection<SessionSnapshot>, sinceMs: Long, nowMs: Long): CatchUpDigest {
            var completed = 0
            var waiting = 0
            var errors = 0
            var quotaHit = 0
            val files = linkedSetOf<String>()
            val notes = mutableListOf<String>()
            for (s in sessions) {
                if (s.status == SessionStatus.WAITING_INPUT) {
                    waiting++
                    if (notes.size < 4) notes.add("${s.displayTitle} waiting for input")
                }
                if (s.status == SessionStatus.ERROR && !s.keptOpen) {
                    errors++
                    if (s.isQuotaLimitError) quotaHit++
                    if (notes.size < 4) notes.add("${s.displayTitle} hit an error")
                }
                if (s.lastEventAtMs >= sinceMs) {
                    if (s.isCompletedState && s.lastTurnDurationMs != null) {
                        completed++
                        if (notes.size < 4) notes.add("${s.displayTitle} finished a turn")
                    }
                    files.addAll(s.filesTouched)
                }
            }
            return CatchUpDigest(
                sinceMs = sinceMs,
                generatedAtMs = nowMs,
                completedTurns = completed,
                filesTouchedCount = files.size,
                waitingCount = waiting,
                errorCount = errors,
                quotaExhaustedCount = quotaHit,
                highlights = notes,
            )
        }
    }
}

@Serializable
data class HostCapabilities(
    @SerialName("gate_enabled") val gateEnabled: Boolean = false,
    @SerialName("can_approve") val canApprove: Boolean = false,
    @SerialName("steering_enabled") val steeringEnabled: Boolean = false,
    @SerialName("can_steer") val canSteer: Boolean = false,
    @SerialName("inbox_enabled") val inboxEnabled: Boolean = false,
    @SerialName("remote_handoff_enabled") val remoteHandoffEnabled: Boolean = false,
    @SerialName("remote_idle_reply_enabled") val remoteIdleReplyEnabled: Boolean = false,
    /** Replies into open sessions are on at the computer. */
    @SerialName("open_reply_enabled") val openReplyEnabled: Boolean = false,
    /** This phone may send them. */
    @SerialName("remote_open_reply_enabled") val remoteOpenReplyEnabled: Boolean = false,
    /** The computer can tell its older sessions. */
    @SerialName("history_enabled") val historyEnabled: Boolean = false,
    @SerialName("file_preview_mode") val filePreviewMode: String? = null,
    /** Null for computers from before this was sent. Read it with [announcesTurnsAfterSecs]. */
    @SerialName("long_turn_notify_secs") val longTurnNotifySecs: Long? = null,
    /** How this computer names itself in the id of a low-limit alert. */
    @SerialName("alert_host_tag") val alertHostTag: String? = null,
    /** `macos` or `linux`; null for computers from before this was sent. */
    @SerialName("host_os") val hostOs: String? = null,
) {
    /** There is no Mac app with switches, only the `herdall` command. */
    val isLinux: Boolean
        get() = hostOs == "linux"

    /** A finished turn is announced from this length on; 0 means never. */
    val announcesTurnsAfterSecs: Long
        get() = longTurnNotifySecs?.coerceAtLeast(0L) ?: DEFAULT_LONG_TURN_SECS
}

private const val DEFAULT_LONG_TURN_SECS = 60L

/**
 * Whether the phone itself announces that a turn finished while it is connected: a long turn, by the
 * computer's own setting [announcesTurnsAfterSecs], or a watched one. The same rule as the daemon's
 * (`is_alertable_state` in src/apns.rs).
 */
fun isFinishedTurnWorthAnAlert(
    before: SessionSnapshot,
    now: SessionSnapshot,
    announcesTurnsAfterSecs: Long,
): Boolean {
    if (before.status != SessionStatus.RUNNING || now.muted) return false
    val isDone = now.status == SessionStatus.IDLE || (now.status == SessionStatus.ENDED && now.run != null)
    // A turn the user stopped has no result.
    if (!isDone || now.outcomeCollapsedLead == null) return false
    if (before.watched || now.watched) return true
    return announcesTurnsAfterSecs > 0L && (now.lastTurnDurationMs ?: 0L) / 1_000L >= announcesTurnsAfterSecs
}

@Serializable
data class HealthResponse(
    val ok: Boolean = true,
    @SerialName("daemon_epoch") val daemonEpoch: String = "",
    val version: String = "",
    @SerialName("gate_enabled") val gateEnabled: Boolean = false,
    @SerialName("can_approve") val canApprove: Boolean = false,
    @SerialName("steering_enabled") val steeringEnabled: Boolean = false,
    @SerialName("can_steer") val canSteer: Boolean = false,
    @SerialName("inbox_enabled") val inboxEnabled: Boolean = false,
    @SerialName("remote_handoff_enabled") val remoteHandoffEnabled: Boolean = false,
    @SerialName("remote_idle_reply_enabled") val remoteIdleReplyEnabled: Boolean = false,
    /** Replies into open sessions are on at the computer. */
    @SerialName("open_reply_enabled") val openReplyEnabled: Boolean = false,
    /** This phone may send them. */
    @SerialName("remote_open_reply_enabled") val remoteOpenReplyEnabled: Boolean = false,
    /** The computer can tell its older sessions. */
    @SerialName("history_enabled") val historyEnabled: Boolean = false,
    @SerialName("file_preview_mode") val filePreviewMode: String? = null,
    @SerialName("file_preview_remote_enabled") val filePreviewRemoteEnabled: Boolean = false,
    @SerialName("long_turn_notify_secs") val longTurnNotifySecs: Long? = null,
    @SerialName("alert_host_tag") val alertHostTag: String? = null,
    @SerialName("host_os") val hostOs: String? = null,
) {
    fun toHostCapabilities(): HostCapabilities = HostCapabilities(
        gateEnabled = gateEnabled,
        canApprove = canApprove,
        steeringEnabled = steeringEnabled,
        canSteer = canSteer,
        inboxEnabled = inboxEnabled,
        remoteHandoffEnabled = remoteHandoffEnabled,
        remoteIdleReplyEnabled = remoteIdleReplyEnabled,
        openReplyEnabled = openReplyEnabled,
        remoteOpenReplyEnabled = remoteOpenReplyEnabled,
        historyEnabled = historyEnabled,
        filePreviewMode = filePreviewMode,
        longTurnNotifySecs = longTurnNotifySecs,
        alertHostTag = alertHostTag,
        hostOs = hostOs,
    )
}

/** An open session answers only after the agent took the message, which can take the computer 25 s. */
internal const val SESSION_REPLY_TIMEOUT_MS = 35_000L

@Serializable
data class SessionReplyRequest(
    @SerialName("session_key") val sessionKey: String,
    val text: String,
)

@Serializable
data class SessionReplyResponse(
    val ok: Boolean = true,
    val agent: AgentKind? = null,
    val launched: String = "",
    /** `open_session` or `new_run`; null for older computers. */
    val delivery: String? = null,
)

/** The image fields are only sent when asked for, so a text request is what it always was. */
@OptIn(ExperimentalSerializationApi::class)
@Serializable
data class FilePreviewRequest(
    val path: String,
    val mode: String = "auto",
    @EncodeDefault(EncodeDefault.Mode.NEVER)
    @SerialName("accept_images") val acceptImages: Boolean = false,
    /** Where the wanted part of the image starts. */
    @EncodeDefault(EncodeDefault.Mode.NEVER)
    @SerialName("image_offset") val imageOffset: Long = 0L,
    /** [FilePreviewImagePart.tag] of the first part; required for every later one. */
    @EncodeDefault(EncodeDefault.Mode.NEVER)
    @SerialName("image_tag") val imageTag: String? = null,
) {
    /** A part of an image is far bigger than a text and needs longer on a slow network. */
    internal val replyTimeoutMs: Long
        get() = if (acceptImages && (imageTag != null || isImagePath(path))) 30_000L else 10_000L
}

private fun isImagePath(path: String): Boolean =
    path.substringAfterLast('.', "").lowercase() in setOf("png", "jpg", "jpeg", "gif", "webp")

/** One part of an image as it travels. The apps get a whole [PreviewImage]. */
@Serializable
data class FilePreviewImagePart(
    @SerialName("media_type") val mediaType: String = "",
    @SerialName("total_bytes") val totalBytes: Long = 0L,
    /** Changes with the file. */
    val tag: String = "",
    val offset: Long = 0L,
    /** Standard Base64 with padding. */
    val data: String = "",
)

@Serializable
data class FilePreviewResponse(
    val ok: Boolean = false,
    val path: String = "",
    @SerialName("display_name") val displayName: String = "",
    @SerialName("file_class") val fileClass: String = "repo",
    @SerialName("active_mode") val activeMode: String = "content",
    @SerialName("available_modes") val availableModes: List<String> = emptyList(),
    val language: String? = null,
    val content: String? = null,
    val truncated: Boolean = false,
    @SerialName("original_bytes") val originalBytes: Long? = null,
    @SerialName("error_code") val errorCode: String? = null,
    @SerialName("error_message") val errorMessage: String? = null,
    val image: FilePreviewImagePart? = null,
)

@Serializable
data class HandoffCandidate(
    val agent: AgentKind,
    @SerialName("display_name") val displayName: String,
    @SerialName("binding_window_label") val bindingWindowLabel: String? = null,
    @SerialName("binding_remaining_pct") val bindingRemainingPct: Int? = null,
    @SerialName("quota_updated_at_ms") val quotaUpdatedAtMs: Long? = null,
    val exhausted: Boolean = false,
    @SerialName("supports_gui_focus") val supportsGuiFocus: Boolean = false,
    @SerialName("bundle_ids") val bundleIds: List<String> = emptyList(),
)

@Serializable
data class HandoffResponse(
    val ok: Boolean = true,
    @SerialName("session_key") val sessionKey: String,
    @SerialName("source_agent") val sourceAgent: AgentKind,
    @SerialName("source_still_running") val sourceStillRunning: Boolean = false,
    @SerialName("recommended_target") val recommendedTarget: AgentKind? = null,
    @SerialName("brief_markdown") val briefMarkdown: String = "",
    val candidates: List<HandoffCandidate> = emptyList(),
    /**
     * The agent [briefMarkdown] names as the one who continues, null when it names nobody. Not on
     * the wire: the controller fills it in. [recommendedTarget] stays the suggestion of the computer.
     */
    @Transient val briefTarget: AgentKind? = null,
) {
    /** True when the brief can be given to [agent]. */
    fun isBriefFor(agent: AgentKind): Boolean =
        briefMarkdown.isNotBlank() && (briefTarget == null || briefTarget == agent)

    /** [agent] inside "Copy brief for ...": "Codex", or "a new Claude session" for the agent it already has. */
    fun nameInSentence(agent: AgentKind): String =
        if (agent == sourceAgent) HerdallSharedStrings.newSessionInSentence(agent.plainName) else agent.plainName
}

@Serializable
data class WaitingState(
    val reason: WaitReason = WaitReason.UNKNOWN,
    @SerialName("message_preview") val messagePreview: String? = null,
    @SerialName("tool_name") val toolName: String? = null,
    @SerialName("target_summary") val targetSummary: String? = null,
    @SerialName("since_ms") val sinceMs: Long = 0L,
    val gate: PendingGateInfo? = null,
    val questions: List<GateQuestionItem> = emptyList(),
    @SerialName("escalated_from_subagent_id") val escalatedFromSubagentId: String? = null,
) {
    val passiveApprovalToolBadge: String?
        get() = toolName?.trim()?.takeIf { it.isNotEmpty() }?.uppercase()

    val passiveApprovalCodePreview: String?
        get() = targetSummary?.trim()?.takeIf { it.isNotEmpty() }

    val passiveApprovalCaption: String?
        get() {
            val code = passiveApprovalCodePreview
            return messagePreview?.trim()?.takeIf { it.isNotEmpty() && it != code }
        }

    val hasPassiveApprovalDetail: Boolean
        get() = gate == null &&
            questions.isEmpty() &&
            reason == WaitReason.PERMISSION &&
            (passiveApprovalToolBadge != null ||
                passiveApprovalCodePreview != null ||
                passiveApprovalCaption != null)
}

/** How long clients show a `lastGateFallback` banner after `atMs`. */
const val GATE_FALLBACK_VISIBLE_MS: Long = 10L * 60_000L

/** How long clients show a `quotaAutoResume` line after `atMs` (daemon `QUOTA_AUTO_RESUME_VISIBLE_MS`). */
const val QUOTA_AUTO_RESUME_VISIBLE_MS: Long = 30L * 60_000L

/** Same list as the daemon's `is_quota_or_rate_limit_error` (`src/usage.rs`). */
private val QUOTA_ERROR_MARKERS = listOf(
    "429", "resource_exhausted", "resourceexhausted", "quota", "rate limit", "rate_limit",
    "usage limit", "usage_limit_exceeded", "spend_limit_exceeded",
)

/** Host names the daemon or pairing use when the real name is unknown. */
private val HOST_NAME_PLACEHOLDERS = setOf("herdall host", "this mac")

/**
 * Typed view of `GateFallbackInfo.reason`. Not `@Serializable` on purpose: the wire value stays a
 * plain `String`, because `coerceInputValues` would silently turn an unknown enum value into the
 * property default instead of [UNKNOWN].
 */
enum class GateFallbackReason(val wireValue: String) {
    TIMEOUT("timeout"),
    ANSWERED_ON_HOST("answered_on_host"),
    SHUTDOWN("shutdown"),
    UNKNOWN("unknown");

    companion object {
        fun fromWire(raw: String?): GateFallbackReason =
            entries.firstOrNull { it != UNKNOWN && it.wireValue == raw } ?: UNKNOWN
    }
}

/** Why the session's last remote approval ended without a remote decision. */
@Serializable
data class GateFallbackInfo(
    @SerialName("gate_id") val gateId: String = "",
    /** `timeout`, `answered_on_host` or `shutdown`; open-ended on the wire. */
    val reason: String = "",
    @SerialName("at_ms") val atMs: Long = 0L,
) {
    val reasonKind: GateFallbackReason
        get() = GateFallbackReason.fromWire(reason)
}

/** Typed view of `ApprovalPosture.posture` (wire value stays a `String`, see [GateFallbackReason]). */
enum class ApprovalPostureKind(val wireValue: String) {
    GATED("gated"),
    EDITS_AUTO("edits_auto"),
    PLAN_ONLY("plan_only"),
    UNGATED("ungated"),
    UNKNOWN("unknown");

    companion object {
        fun fromWire(raw: String?): ApprovalPostureKind =
            entries.firstOrNull { it != UNKNOWN && it.wireValue == raw } ?: UNKNOWN
    }
}

/** Whether a session's tool approvals can reach the phone (the agent's own permission mode). */
@Serializable
data class ApprovalPosture(
    /** `gated`, `edits_auto`, `plan_only` or `ungated`; open-ended on the wire. */
    val posture: String = "",
    val label: String = "",
) {
    val postureKind: ApprovalPostureKind
        get() = ApprovalPostureKind.fromWire(posture)
}

/** Typed view of `QuotaAutoResumeInfo.state` (wire value stays a `String`, see [GateFallbackReason]). */
enum class QuotaAutoResumeState(val wireValue: String) {
    FIRED("fired"),
    STALE("stale"),
    DISABLED("disabled"),
    UNKNOWN("unknown");

    companion object {
        fun fromWire(raw: String?): QuotaAutoResumeState =
            entries.firstOrNull { it != UNKNOWN && it.wireValue == raw } ?: UNKNOWN
    }
}

/** The last usage-limit auto-resume notice the agent reported for a session. */
@Serializable
data class QuotaAutoResumeInfo(
    /** `fired`, `stale` or `disabled`; open-ended on the wire. */
    val state: String = "",
    val message: String? = null,
    @SerialName("at_ms") val atMs: Long = 0L,
) {
    val stateKind: QuotaAutoResumeState
        get() = QuotaAutoResumeState.fromWire(state)
}

/** Typed view of `PullRequestInfo.review_state` (wire value stays a `String`, see [GateFallbackReason]). */
enum class PullRequestReviewState(val wireValue: String) {
    APPROVED("approved"),
    CHANGES_REQUESTED("changes_requested"),
    PENDING("pending"),
    DRAFT("draft"),
    UNKNOWN("unknown");

    /** Visible state text; null for [UNKNOWN] (an unknown state is never shown). */
    val displayText: String?
        get() = when (this) {
            APPROVED -> "Approved"
            CHANGES_REQUESTED -> "Changes requested"
            PENDING -> "Review pending"
            DRAFT -> "Draft"
            UNKNOWN -> null
        }

    companion object {
        fun fromWire(raw: String?): PullRequestReviewState =
            entries.firstOrNull { it != UNKNOWN && it.wireValue == raw?.trim()?.lowercase() } ?: UNKNOWN
    }
}

/** Longest PR url a client will open (matches the daemon's 512-byte cap). */
private const val MAX_PULL_REQUEST_URL_BYTES: Int = 512

/**
 * The open pull request (GitHub) or merge request (GitLab, `kind == "mr"`) for the session's
 * branch. `review_state` and `kind` are open-ended strings; `url` is present on LAN only.
 */
@Serializable
data class PullRequestInfo(
    val number: Long = 0L,
    val url: String? = null,
    @SerialName("review_state") val reviewState: String? = null,
    val kind: String? = null,
) {
    /** True for a GitLab merge request. */
    val isMergeRequest: Boolean
        get() = kind?.trim()?.lowercase() == "mr"

    val reviewStateKind: PullRequestReviewState
        get() = PullRequestReviewState.fromWire(reviewState)

    /** Chip text: "PR #1234" or "MR !1234"; null when the number is not a positive integer. */
    val chipText: String?
        get() {
            if (number <= 0L) return null
            return if (isMergeRequest) "MR !$number" else "PR #$number"
        }

    /** "Approved", "Changes requested", "Review pending", "Draft", or null for an absent/unknown state. */
    val reviewStateLabel: String?
        get() = reviewStateKind.displayText

    /**
     * The url only when it is safe to hand to the system browser: `https://` with a host, no
     * whitespace or control characters, at most 512 bytes. Otherwise null (render static text).
     */
    val openableUrl: String?
        get() {
            val raw = url ?: return null
            if (raw.isEmpty() || raw.encodeToByteArray().size > MAX_PULL_REQUEST_URL_BYTES) return null
            if (raw.any { it.isWhitespace() || it.isISOControl() }) return null
            if (!raw.startsWith("https://")) return null
            val host = raw.removePrefix("https://").substringBefore('/').substringBefore('?').substringBefore('#')
            if (host.isEmpty() || host.startsWith('@') || host.startsWith(':')) return null
            return raw
        }

    /**
     * Accessible name: "Open pull request 1234, approved" when [openableUrl] is set, otherwise the
     * static "Pull request 1234, approved" (or "merge request"). The state is omitted when unknown.
     */
    val accessibilityLabel: String?
        get() {
            if (number <= 0L) return null
            val noun = if (isMergeRequest) "merge request" else "pull request"
            val base = if (openableUrl != null) "Open $noun $number" else "${noun.replaceFirstChar { it.uppercase() }} $number"
            val state = reviewStateLabel?.lowercase() ?: return base
            return "$base, $state"
        }
}

/** Agent-reported line totals for the whole session (Claude `cost.total_lines_*`). */
@Serializable
data class LineTotals(
    val added: Long = 0L,
    val removed: Long = 0L,
) {
    /** "+156 −23" (U+2212 minus sign). */
    val displayText: String
        get() = "+${added.coerceAtLeast(0L)} \u2212${removed.coerceAtLeast(0L)}"

    /** "156 lines added, 23 removed" ("1 line added" in the singular). */
    val accessibilityLabel: String
        get() {
            val a = added.coerceAtLeast(0L)
            val r = removed.coerceAtLeast(0L)
            return "$a ${if (a == 1L) "line" else "lines"} added, $r removed"
        }
}

/**
 * Decodes an optional object field without ever failing the enclosing snapshot: a JSON `null`,
 * a non-object value or an object that does not decode all become `null`.
 */
internal open class LenientObjectSerializer<T : Any>(private val inner: KSerializer<T>) : KSerializer<T?> {
    override val descriptor: SerialDescriptor = inner.descriptor.nullable

    override fun deserialize(decoder: Decoder): T? {
        val jsonDecoder = decoder as? JsonDecoder
            ?: return decoder.decodeNullableSerializableValue(inner.nullable)
        val element = jsonDecoder.decodeJsonElement()
        if (element !is JsonObject) return null
        return runCatching { jsonDecoder.json.decodeFromJsonElement(inner, element) }.getOrNull()
    }

    override fun serialize(encoder: Encoder, value: T?) {
        encoder.encodeNullableSerializableValue(inner, value)
    }
}

internal object LenientPullRequestInfoSerializer : LenientObjectSerializer<PullRequestInfo>(PullRequestInfo.serializer())

internal object LenientLineTotalsSerializer : LenientObjectSerializer<LineTotals>(LineTotals.serializer())

/** Last path component of a `/` or `\\` separated path, ignoring trailing separators; null if none. */
internal fun lastPathComponent(path: String?): String? {
    val trimmed = path?.trim()?.trimEnd('/', '\\') ?: return null
    if (trimmed.isEmpty()) return null
    return trimmed.substringAfterLast('/').substringAfterLast('\\').takeIf { it.isNotEmpty() }
}

/** Response of `POST /v1/gate/extend` and of the relay `gate_extend_res` op. */
@Serializable
data class GateExtendResponse(
    val ok: Boolean = false,
    @SerialName("expires_at_ms") val expiresAtMs: Long = 0L,
    @SerialName("max_expires_at_ms") val maxExpiresAtMs: Long? = null,
)

/** Active RAM-only low-risk session allow rule for audit and 1-tap revoke (Phase 4 D3). */
@Serializable
data class ActiveAllowRuleInfo(
    @SerialName("tool_kind") val toolKind: String = "tool",
    val pattern: String = "",
    @SerialName("expires_at_ms") val expiresAtMs: Long = 0L,
    @SerialName("created_by") val createdBy: String? = null,
) {
    fun remainingMinutes(nowMs: Long): Int {
        val remMs = (expiresAtMs - nowMs).coerceAtLeast(0L)
        return ((remMs + 59_999L) / 60_000L).toInt().coerceAtLeast(1)
    }
}

/** Response of `POST /v1/gate/rules/revoke` and of the relay `gate_rules_revoke_res` op. */
@Serializable
data class GateRuleRevokeResponse(
    val ok: Boolean = false,
    val removed: Boolean = false,
    @SerialName("remaining_count") val remainingCount: Int = 0,
)

/** Whole seconds left until [expiresAtMs], never negative. */
fun gateRemainingSeconds(expiresAtMs: Long, nowMs: Long): Long =
    ((expiresAtMs - nowMs) / 1000L).coerceAtLeast(0L)

/**
 * Visible gate countdown, e.g. "2:54 left". Separate from the pairing countdown helpers, whose
 * format must not change.
 */
fun formatGateCountdown(expiresAtMs: Long, nowMs: Long): String {
    val rem = gateRemainingSeconds(expiresAtMs, nowMs)
    val secs = (rem % 60L).toString().padStart(2, '0')
    return HerdallSharedStrings.formatGateCountdown(rem / 60L, secs)
}

/** Spoken gate countdown, e.g. "Expires in 2 minutes 54 seconds". */
fun formatGateCountdownAccessibility(expiresAtMs: Long, nowMs: Long): String {
    val rem = gateRemainingSeconds(expiresAtMs, nowMs)
    return HerdallSharedStrings.formatGateCountdownAccessibility(rem / 60L, rem % 60L)
}

/**
 * The paired host's name for approval copy ("Decide on {name}"), or "your computer" when every
 * candidate is blank or a placeholder ("Herdall Host", "This Mac").
 */
fun hostDisplayName(pairedHostName: String?, missionHostName: String? = null): String =
    listOf(pairedHostName, missionHostName)
        .firstNotNullOfOrNull { name ->
            name?.trim()?.takeIf { it.isNotEmpty() && it.lowercase() !in HOST_NAME_PLACEHOLDERS }
        }
        ?: HerdallSharedStrings.defaultComputerName()

/**
 * Short label for the "decide at the computer" (`DEFER_LOCAL`) action. "Decide on Mac" only when
 * the host platform is known to be macOS. No host platform field exists on the wire yet, so
 * callers pass nothing and get "Decide on computer".
 */
fun deferActionLabel(hostPlatform: String? = null): String =
    HerdallSharedStrings.deferActionLabel(hostPlatform?.trim()?.lowercase() == "macos")

/** Accessibility label for the defer action, with the full host name. */
fun deferActionAccessibilityLabel(hostName: String?): String =
    HerdallSharedStrings.deferActionAccessibilityLabel(hostDisplayName(hostName))

/** One-line pre-expiry explanation shown inside the approval card before the countdown reaches 0. */
fun gateTimeoutHint(hostName: String?): String {
    val resolved = hostDisplayName(hostName)
    val isDefault = resolved == HerdallSharedStrings.defaultComputerName()
    return HerdallSharedStrings.gateTimeoutHint(resolved, isDefault)
}

/** Human-readable label for [WaitReason] (never leaks raw enum names like "UNKNOWN"). */
fun waitingReasonLabel(reason: WaitReason): String =
    HerdallSharedStrings.waitingReasonLabel(reason)

@Serializable
enum class SubagentStatus {
    @SerialName("running") RUNNING,
    @SerialName("waiting") WAITING,
    @SerialName("done") DONE,
    @SerialName("error") ERROR,
}

@Serializable
data class ActiveSubagent(
    val id: String? = null,
    val label: String? = null,
    @SerialName("started_at_ms") val startedAtMs: Long = 0L,
    val status: SubagentStatus = SubagentStatus.RUNNING,
    val activity: String? = null,
    @SerialName("updated_at_ms") val updatedAtMs: Long? = null,
) {
    val isActive: Boolean
        get() = status == SubagentStatus.RUNNING || status == SubagentStatus.WAITING

    val displayLabel: String
        get() = label?.trim()?.takeIf { it.isNotEmpty() } ?: "Subagent"

    val cleanActivity: String?
        get() = activity?.trim()?.takeIf { it.isNotEmpty() }

    val updatedAtMsOrZero: Long
        get() = updatedAtMs ?: 0L

}

@Serializable
enum class ActivityPhase {
    @SerialName("planning") PLANNING,
    @SerialName("exploring") EXPLORING,
    @SerialName("editing") EDITING,
    @SerialName("building_testing") BUILDING_TESTING,
    @SerialName("delegating") DELEGATING,
    @SerialName("waiting_approval") WAITING_APPROVAL,
    @SerialName("waiting_answer") WAITING_ANSWER,
    @SerialName("error") ERROR,
    @SerialName("idle") IDLE,
    @SerialName("stale") STALE,
    @SerialName("ended") ENDED;

    val badge: String
        get() = when (this) {
            PLANNING -> "PLAN"
            EXPLORING -> "READ"
            EDITING -> "EDIT"
            BUILDING_TESTING -> "BUILD"
            DELEGATING -> "SUB"
            WAITING_APPROVAL, WAITING_ANSWER -> "WAIT"
            ERROR -> "ERR"
            IDLE -> "IDLE"
            STALE -> "STALE"
            ENDED -> "END"
        }

    val label: String
        get() = when (this) {
            PLANNING -> "Planning"
            EXPLORING -> "Exploring code"
            EDITING -> "Editing code"
            BUILDING_TESTING -> "Building & testing"
            DELEGATING -> "Running subagents"
            WAITING_APPROVAL -> "Waiting for approval"
            WAITING_ANSWER -> "Waiting for answer"
            ERROR -> "Blocked by error"
            IDLE -> "Idle"
            STALE -> "Stale"
            ENDED -> "Ended"
        }
}

@Serializable
data class InstrumentFact(
    val label: String,
    val value: String,
    /** Spoken form when [value] does not read well aloud (e.g. "+156 −23"); null to read the value. */
    @SerialName("accessibility_label") val accessibilityLabel: String? = null,
)

@Serializable
data class SessionDigestStats(
    val reads: Int = 0,
    val edits: Int = 0,
    val commands: Int = 0,
    @SerialName("files_edited") val filesEdited: Int = 0,
)

@Serializable
data class SessionDigest(
    val phase: ActivityPhase,
    val headline: String,
    val goal: String? = null,
    val detail: String? = null,
    val stats: SessionDigestStats = SessionDigestStats(),
)

@Serializable
data class Milestone(
    val id: String,
    val phase: ActivityPhase,
    val title: String,
    val detail: String? = null,
    val count: Int = 1,
    @SerialName("started_at_ms") val startedAtMs: Long = 0L,
    @SerialName("ended_at_ms") val endedAtMs: Long = 0L,
    val ok: Boolean = true,
)

@Serializable
enum class RunKind {
    @SerialName("agent") AGENT,
    @SerialName("loop") LOOP,
    @SerialName("graph") GRAPH,
    @SerialName("workflow") WORKFLOW;

    val label: String
        get() = when (this) {
            AGENT -> "AGENT"
            LOOP -> "LOOP"
            GRAPH -> "GRAPH"
            WORKFLOW -> "FLOW"
        }
}

@Serializable
enum class PulseOutcome {
    @SerialName("ok") OK,
    @SerialName("warn") WARN,
    @SerialName("error") ERROR,
}

@Serializable
data class RunNode(
    val id: String,
    val label: String,
    val state: String = "pending",
)

@Serializable
data class RunMetadata(
    val kind: RunKind? = null,
    val title: String? = null,
    val harness: String? = null,
    val badge: String? = null,
    val accent: String? = null,
    @SerialName("progress_pct") val progressPct: Int? = null,
    @SerialName("iteration_current") val iterationCurrent: Int? = null,
    @SerialName("iteration_total") val iterationTotal: Int? = null,
    val nodes: List<RunNode> = emptyList(),
    @SerialName("current_node") val currentNode: String? = null,
    val pulse: String? = null,
    @SerialName("heartbeat_ttl_sec") val heartbeatTtlSec: Long? = null,
    val metrics: Map<String, String> = emptyMap(),
    val rhythm: List<PulseOutcome> = emptyList(),
) {
    val effectiveProgressFraction: Float?
        get() {
            if (progressPct != null) {
                return (progressPct.coerceIn(0, 100)) / 100f
            }
            val cur = iterationCurrent
            val tot = iterationTotal
            if (cur != null && tot != null && tot > 0) {
                return (cur.coerceIn(0, tot).toFloat() / tot.toFloat()).coerceIn(0f, 1f)
            }
            if (nodes.isNotEmpty()) {
                val doneCount = nodes.count { it.state.equals("done", ignoreCase = true) }
                val activeBoost = if (nodes.any { it.state.equals("active", ignoreCase = true) }) 0.45f else 0f
                return ((doneCount + activeBoost) / nodes.size.toFloat()).coerceIn(0.08f, 1f)
            }
            return null
        }

}

@Serializable
data class SessionUsage(
    @SerialName("context_tokens") val contextTokens: Long? = null,
    @SerialName("context_window_tokens") val contextWindowTokens: Long? = null,
    @SerialName("context_used_pct") val contextUsedPct: Int? = null,
    @SerialName("cost_usd_micros") val costUsdMicros: Long? = null,
) {

    /** Non-boxed Swift-friendly helper (-1 when absent). */
    val contextUsedPctOrMinusOne: Int
        get() = contextUsedPct?.coerceIn(0, 100) ?: -1

    val formattedTokensSummary: String?
        get() {
            val tokens = contextTokens?.takeIf { it > 0L } ?: return null
            val window = contextWindowTokens?.takeIf { it > 0L }
            return if (window != null) {
                "${formatCompactTokens(tokens)} / ${formatCompactTokens(window)}"
            } else {
                "${formatCompactTokens(tokens)} tok"
            }
        }

    val formattedCost: String?
        get() = costUsdMicros?.let { formatUsdMicros(it) }

}

/** Wire label of the agent's spend-limit window (Claude `rate_limits.spend_limit`). */
const val SPEND_QUOTA_WINDOW_LABEL: String = "spend"

@Serializable
data class QuotaWindow(
    val label: String,
    @SerialName("remaining_pct") val remainingPct: Int,
    @SerialName("resets_at_ms") val resetsAtMs: Long? = null,
    /** `daily`, `weekly` or `monthly` on the spend window only; open-ended on the wire. */
    val period: String? = null,
) {
    /** True for the spend-limit window (`label == "spend"`). */
    val isSpend: Boolean
        get() = label.equals(SPEND_QUOTA_WINDOW_LABEL, ignoreCase = true)

    /**
     * Short visible name: the raw label for time windows (`5h`, `7d`), and "Monthly spend",
     * "Weekly spend", "Daily spend" or "Spend limit" (absent or unknown period) for spend.
     */
    val displayLabel: String
        get() {
            if (!isSpend) return label
            return when (period?.trim()?.lowercase()) {
                "monthly" -> "Monthly spend"
                "weekly" -> "Weekly spend"
                "daily" -> "Daily spend"
                else -> "Spend limit"
            }
        }

    /** Runway order: 5h, then 7d, then any other window, then spend. */
    internal val displayRank: Int
        get() = when {
            label.equals("5h", ignoreCase = true) -> 0
            label.equals("7d", ignoreCase = true) -> 1
            isSpend -> 3
            else -> 2
        }

    fun isVisible(updatedAtMs: Long, nowMs: Long): Boolean {
        val reset = resetsAtMs
        if (reset != null) {
            return nowMs < reset + 60_000L
        }
        val ttlMs = if (label.equals("5h", ignoreCase = true)) 6L * 3600L * 1000L else 24L * 3600L * 1000L
        return nowMs - updatedAtMs <= ttlMs
    }

}

@Serializable
data class AgentQuota(
    val agent: AgentKind,
    val windows: List<QuotaWindow> = emptyList(),
    @SerialName("updated_at_ms") val updatedAtMs: Long = 0L,
) {

    fun visibleWindows(nowMs: Long): List<QuotaWindow> {
        if (nowMs - updatedAtMs > 24L * 3600L * 1000L) return emptyList()
        return windows.filter { it.isVisible(updatedAtMs, nowMs) }.sortedBy { it.displayRank }
    }

    fun isStale(nowMs: Long): Boolean = nowMs - updatedAtMs > STALE_THRESHOLD_MS

    fun bindingWindow(nowMs: Long): QuotaWindow? {
        val active = visibleWindows(nowMs)
        return active.minWithOrNull(
            compareBy<QuotaWindow> { it.remainingPct }
                .thenBy { if (it.label.equals("5h", ignoreCase = true)) 0 else 1 }
                .thenBy { it.label }
        )
    }

    /**
     * What is left on this account, or null when no window is current.
     *
     * The headline is the shortest running window (the 5-hour one), because that is what stops the
     * next request. A longer window takes over once it is low ([LOW_LIMIT_PERCENT]) and tighter.
     */
    fun limitSummary(nowMs: Long): LimitSummary? = InboxPresenter.limitSummary(this, nowMs)

    companion object {
        const val STALE_THRESHOLD_MS: Long = 15L * 60_000L
    }
}

@Serializable
data class DailyFlightDay(
    @SerialName("day_label") val dayLabel: String = "",
    val missions: Int = 0,
)

@Serializable
data class DailyFlightLog(
    @SerialName("today_missions") val todayMissions: Int = 0,
    @SerialName("today_active_ms") val todayActiveMs: Long = 0L,
    @SerialName("today_edits") val todayEdits: Int = 0,
    @SerialName("today_commands") val todayCommands: Int = 0,
    @SerialName("today_repos") val todayRepos: Int = 0,
    @SerialName("last_7_days") val last7Days: List<DailyFlightDay> = emptyList(),
) {
    val hasHistory: Boolean
        get() = todayMissions > 0 || last7Days.any { it.missions > 0 }

    val weekTotalMissions: Int
        get() = last7Days.sumOf { it.missions }

}

fun formatFlightDuration(ms: Long): String {
    if (ms <= 0L) return "0m"
    val totalSec = ms / 1000L
    if (totalSec < 60L) {
        return "${totalSec.coerceAtLeast(1L)}s"
    }
    val totalMin = totalSec / 60L
    val remSec = totalSec % 60L
    if (totalMin < 10L) {
        return if (remSec > 0L) "${totalMin}m ${remSec}s" else "${totalMin}m"
    }
    if (totalMin < 60L) {
        return "${totalMin}m"
    }
    val hours = totalMin / 60L
    val remMin = totalMin % 60L
    return if (remMin > 0L) "${hours}h ${remMin}m" else "${hours}h"
}

fun formatCompactTokens(count: Long): String {
    if (count >= 999_500L) {
        val tenths = (count + 50_000L) / 100_000L
        return "${tenths / 10L}.${tenths % 10L}M"
    }
    if (count >= 1_000L) {
        val k = (count + 500L) / 1_000L
        return "${k}k"
    }
    return "${count.coerceAtLeast(0L)}"
}

fun formatUsdMicros(micros: Long): String? {
    if (micros <= 0L) return null
    if (micros < 10_000L) return "<$0.01"
    val cents = (micros + 5_000L) / 10_000L
    val dollars = cents / 100L
    val remCents = (cents % 100L).toString().padStart(2, '0')
    return "$$dollars.$remCents"
}

@Serializable
data class CloudOrigin(
    /** The page of the session at its own service. */
    val url: String? = null,
)

@Serializable
data class SessionSnapshot(
    @SerialName("session_key") val sessionKey: String,
    val agent: AgentKind,
    val surface: AgentSurface = AgentSurface.UNKNOWN,
    @SerialName("project_name") val projectName: String,
    @SerialName("project_root") val projectRoot: String? = null,
    val cwd: String? = null,
    @SerialName("git_branch") val gitBranch: String? = null,
    val status: SessionStatus,
    val model: String? = null,
    val seq: Long = 0L,
    @SerialName("turn_seq") val turnSeq: Int = 0,
    @SerialName("active_tools") val activeTools: List<ActiveTool> = emptyList(),
    val waiting: WaitingState? = null,
    @SerialName("active_subagents") val activeSubagents: List<ActiveSubagent> = emptyList(),
    @SerialName("plan_steps") val planSteps: List<RunNode> = emptyList(),
    @SerialName("files_touched") val filesTouched: List<String> = emptyList(),
    @SerialName("last_prompt_preview") val lastPromptPreview: String? = null,
    @SerialName("initial_goal") val initialGoal: String? = null,
    @SerialName("active_plan_path") val activePlanPath: String? = null,
    @SerialName("last_tool_summary") val lastToolSummary: String? = null,
    @SerialName("last_tool_duration_ms") val lastToolDurationMs: Long? = null,
    @SerialName("last_outcome_preview") val lastOutcomePreview: String? = null,
    @SerialName("last_error") val lastError: String? = null,
    @SerialName("started_at_ms") val startedAtMs: Long = 0L,
    @SerialName("status_changed_at_ms") val statusChangedAtMs: Long = 0L,
    @SerialName("last_event_at_ms") val lastEventAtMs: Long = 0L,
    @SerialName("last_turn_duration_ms") val lastTurnDurationMs: Long? = null,
    val pinned: Boolean = false,
    val muted: Boolean = false,
    val digest: SessionDigest? = null,
    val run: RunMetadata? = null,
    val usage: SessionUsage? = null,
    @SerialName("quota_observed") val quotaObserved: Boolean = false,
    val rhythm: List<PulseOutcome> = emptyList(),
    @SerialName("active_ms") val activeMs: Long = 0L,
    @SerialName("file_deltas") val fileDeltas: Map<String, FileLineDelta> = emptyMap(),
    @SerialName("last_outcome_detail") val lastOutcomeDetail: String? = null,
    val advisories: List<SessionAdvisory> = emptyList(),
    @SerialName("pending_steering_count") val pendingSteeringCount: Int = 0,
    @SerialName("brake_pending") val brakePending: Boolean = false,
    @SerialName("last_steering_delivered_at_ms") val lastSteeringDeliveredAtMs: Long? = null,
    val watched: Boolean = false,
    @SerialName("last_gate_fallback") val lastGateFallback: GateFallbackInfo? = null,
    @SerialName("approval_posture") val approvalPosture: ApprovalPosture? = null,
    @SerialName("quota_auto_resume") val quotaAutoResume: QuotaAutoResumeInfo? = null,
    /** The agent's own session title (Claude `session_name`), redacted by the daemon. */
    @SerialName("agent_title") val agentTitle: String? = null,
    @Serializable(with = LenientPullRequestInfoSerializer::class)
    @SerialName("pull_request") val pullRequest: PullRequestInfo? = null,
    @Serializable(with = LenientLineTotalsSerializer::class)
    @SerialName("line_totals") val lineTotals: LineTotals? = null,
    /** Main repository root (linked worktrees resolve to it). */
    @SerialName("repo_root") val repoRoot: String? = null,
    /** Active RAM-only low-risk session allow rules (never persisted; never High risk). */
    @SerialName("active_allow_rules") val activeAllowRules: List<ActiveAllowRuleInfo> = emptyList(),
    /**
     * Where a reply to a finished session goes: `open`, `setup`, `stopped`, `terminal` or `closed`;
     * open-ended on the wire. Null while it works or waits, and always for older computers.
     */
    @SerialName("reply_route") val replyRoute: String? = null,
    /**
     * Old news, only here because the session is still open on the computer (or from the history).
     * It is filed under "earlier" and never counted or announced.
     */
    @SerialName("kept_open") val keptOpen: Boolean = false,
    /** Set when the session runs on a cloud machine. It can be watched from here, not answered. */
    val cloud: CloudOrigin? = null,
) {
    /** Non-expired active low-risk allow rules sorted by soonest expiry then pattern. */
    fun visibleAllowRules(nowMs: Long): List<ActiveAllowRuleInfo> =
        activeAllowRules
            .filter { it.pattern.isNotBlank() && it.expiresAtMs > nowMs }
            .sortedWith(compareBy<ActiveAllowRuleInfo> { it.expiresAtMs }.thenBy { it.pattern })
    /**
     * The fallback to show as a banner: only while no gate is open and for
     * [GATE_FALLBACK_VISIBLE_MS] after it was recorded.
     */
    fun visibleGateFallback(nowMs: Long): GateFallbackInfo? {
        val fallback = lastGateFallback ?: return null
        if (waiting?.gate != null) return null
        return fallback.takeIf { nowMs - it.atMs <= GATE_FALLBACK_VISIBLE_MS }
    }

    /** Banner text for [visibleGateFallback]; null for an unknown reason. [hostName] is the raw name. */
    fun gateFallbackMessage(hostName: String?, nowMs: Long): String? {
        val fallback = visibleGateFallback(nowMs) ?: return null
        val host = hostDisplayName(hostName)
        return HerdallSharedStrings.gateFallbackMessage(fallback.reasonKind, host)
    }

    /** True when the session's approvals never reach the phone (`ungated` posture). */
    val isRemoteApprovalOff: Boolean
        get() = approvalPosture?.postureKind == ApprovalPostureKind.UNGATED

    /** Small posture badge, hidden for the default "gated / Approvals on" posture. */
    val approvalPostureBadge: String?
        get() {
            val posture = approvalPosture ?: return null
            val label = posture.label.trim().takeIf { it.isNotEmpty() } ?: return null
            if (posture.postureKind == ApprovalPostureKind.GATED && label == "Approvals on") return null
            return label
        }

    /** Gate-area notice for the posture: localized [REMOTE_APPROVALS_OFF_LINE] when ungated. */
    val approvalPostureNotice: String?
        get() = if (isRemoteApprovalOff) HerdallSharedStrings.remoteApprovalsOffLine() else null

    /** The auto-resume notice while it is at most [QUOTA_AUTO_RESUME_VISIBLE_MS] old. */
    fun visibleQuotaAutoResume(nowMs: Long): QuotaAutoResumeInfo? =
        quotaAutoResume?.takeIf { nowMs - it.atMs <= QUOTA_AUTO_RESUME_VISIBLE_MS }

    /** One-line text for [visibleQuotaAutoResume]; null for an unknown state. */
    fun quotaAutoResumeLine(nowMs: Long): String? =
        HerdallSharedStrings.quotaAutoResumeLine(visibleQuotaAutoResume(nowMs)?.stateKind)

    /** Title priority (mirrors the daemon): `run.title` > `agent_title` > project name > agent name. */
    val displayTitle: String
        get() = run?.title?.trim()?.takeIf { it.isNotEmpty() }
            ?: agentTitleText
            ?: projectName.trim().ifBlank { agent.displayName }

    /** Trimmed [agentTitle], null when blank. */
    val agentTitleText: String?
        get() = agentTitle?.trim()?.takeIf { it.isNotEmpty() }

    /** The PR chip to show: only when the number is valid. */
    val visiblePullRequest: PullRequestInfo?
        get() = pullRequest?.takeIf { it.number > 0L }

    /** Group title: last path component of `repo_root`, else `project_name`. */
    val repoGroupTitle: String
        get() = lastPathComponent(repoRoot) ?: projectName

    /** Trimmed branch, null when blank. */
    val branchLabel: String?
        get() = gitBranch?.trim()?.takeIf { it.isNotEmpty() }

    val harnessDisplayName: String
        get() {
            run?.harness?.trim()?.takeIf { it.isNotEmpty() }?.let { return it }
            return if (agent == AgentKind.GROK && surface != AgentSurface.CLI) {
                "Cursor"
            } else {
                agent.displayName
            }
        }

    /** Agent name for sentences: the run's harness, "Cursor", or [AgentKind.plainName]. */
    val plainAgentName: String
        get() = run?.harness?.trim()?.takeIf { it.isNotEmpty() }
            ?: if (agent == AgentKind.GROK && surface != AgentSurface.CLI) "Cursor" else agent.plainName

    // region Inbox (see InboxModels.kt)

    /** Which inbox section the session belongs to right now. */
    fun inboxSection(seenOutcomes: Map<String, Long>): InboxSection =
        InboxPresenter.section(this, seenOutcomes)

    /** The session as one inbox row. Pass [hostName] only where the row should name the computer. */
    fun inboxRow(seenOutcomes: Map<String, Long>, nowMs: Long, hostName: String? = null): InboxRow =
        InboxPresenter.row(this, InboxPresenter.section(this, seenOutcomes), nowMs, hostName)

    /** The one plain line ("Wants to edit src/routes/login.ts", "Finished in 18 min"). */
    val inboxLine: String
        get() = InboxPresenter.line(this)

    /** "Step 4 of 5" (or "Round 14 of 20" for a loop), null without real steps. */
    val stepText: String?
        get() {
            if (planSteps.isNotEmpty()) {
                val active = planSteps.indexOfFirst { it.state.equals("active", ignoreCase = true) }
                val current = if (active >= 0) active + 1 else (completedStepsCount + 1).coerceAtMost(planSteps.size)
                return HerdallSharedStrings.stepOf(current, planSteps.size)
            }
            val round = run?.iterationCurrent ?: return null
            val total = run.iterationTotal?.takeIf { it > 0 } ?: return null
            return HerdallSharedStrings.roundOf(round.coerceIn(0, total), total)
        }

    /** First header line of the detail screen: "repo · branch". */
    val repoBranchLine: String
        get() = listOfNotNull(repoGroupTitle.trim().takeIf { it.isNotEmpty() }, branchLabel).joinToString(" · ")

    /** Second header line: "Claude on studio-mac · waiting 1m". A null [hostName] leaves the host out. */
    fun detailStatusLine(hostName: String?, nowMs: Long): String =
        InboxPresenter.detailStatus(this, hostName, nowMs)

    /**
     * Whether and where the open request can be answered; null unless the session is waiting.
     * Phones pass the paired computer's name; the computer itself passes null.
     */
    fun answerState(capabilities: HostCapabilities, hostName: String?, nowMs: Long): AnswerState? =
        InboxPresenter.answerState(this, capabilities, hostName, nowMs)

    /**
     * What the text box does right now, or why there is none. Pass the [limitAdvice] of the session, so
     * the reason does not ask for another agent while waiting is the better advice.
     */
    fun messageBox(
        capabilities: HostCapabilities,
        hostName: String?,
        nowMs: Long,
        limitAdvice: LimitAdvice? = null,
    ): MessageBox = InboxPresenter.messageBox(this, capabilities, hostName, nowMs, limitAdvice)

    /**
     * What to do first when a usage limit stopped the session; null for every other session. Claude
     * usually continues by itself after the reset, so within a day of it waiting comes before a handoff.
     */
    fun limitAdvice(quotas: List<AgentQuota>, nowMs: Long): LimitAdvice? =
        InboxPresenter.limitAdvice(this, quotas, nowMs)

    /**
     * Agents that read notes at a step and at the end of a turn (`hook_supports_whisper` and
     * `hook_supports_turn_end`). Codex and Cline know one of the two, so there is nothing to choose.
     */
    val canChooseNoteTime: Boolean
        get() = when (agent) {
            AgentKind.CLAUDE, AgentKind.ANTIGRAVITY, AgentKind.GEMINI, AgentKind.OPENCODE -> true
            else -> false
        }

    /** "Claude gets it at the next step." for a note sent with [mode]. */
    fun noteConfirmation(mode: SteeringMode): String =
        InboxPresenter.noteConfirmation(this, mode)

    /** "Claude continued." after Allow or an answer, "Denied. Claude continued." after Deny. */
    fun continuedNotice(denied: Boolean): String = HerdallSharedStrings.continuedNotice(plainAgentName, denied)

    // endregion

    val shortModelName: String?
        get() = formatShortModelName(model)

    val stageSubtitleAgent: String
        get() = harnessDisplayName

    val stageSubtitleBranch: String?
        get() = run?.currentNode?.trim()?.takeIf { it.isNotEmpty() }
            ?: gitBranch?.trim()?.takeIf { it.isNotEmpty() }
            ?: surface.displayName.takeIf { it != "Local" }

    val repoFilesTouchedCount: Int
        get() = filesTouched.count { classifyTouchedPath(it).fileClass == TouchedFileClass.REPO }

    val sessionGoalText: String?
        get() = digest?.goal?.trim()?.takeIf { it.isNotEmpty() }
            ?: agentTitleText
            ?: initialGoal?.trim()?.takeIf { it.isNotEmpty() }
            ?: lastPromptPreview?.trim()?.takeIf { it.isNotEmpty() }

    val distinctLatestRequest: String?
        get() {
            val latest = lastPromptPreview?.trim()?.takeIf { it.length >= 4 } ?: return null
            val goal = sessionGoalText ?: return null
            fun normalize(text: String): String {
                var cur = text.trim().lowercase()
                while (true) {
                    cur = when {
                        cur.endsWith("...") -> cur.dropLast(3).trimEnd()
                        cur.endsWith("…") -> cur.dropLast(1).trimEnd()
                        else -> return cur
                    }
                }
            }
            val latestNorm = normalize(latest)
            val goalNorm = normalize(goal)
            if (latestNorm.length < 4) return null
            if (latestNorm == goalNorm) return null
            if (goalNorm.length >= 4 && (goalNorm.startsWith(latestNorm) || latestNorm.startsWith(goalNorm))) {
                return null
            }
            return latest
        }

    val activePlanDisplayName: String?
        get() = activePlanPath?.trim()?.takeIf { it.isNotEmpty() }?.let { classifyTouchedPath(it).fileName }

    val outcomeCollapsedLead: String?
        get() {
            lastOutcomePreview?.trim()?.takeIf { it.isNotEmpty() }?.let { return it }
            val detail = lastOutcomeDetail?.trim()?.takeIf { it.isNotEmpty() } ?: return null
            return stripOutcomeMarkdownToPlainText(detail).takeIf { it.isNotEmpty() }
        }

    val outcomeClosingQuestion: String?
        get() {
            val detail = lastOutcomeDetail?.trim()?.takeIf { it.isNotEmpty() } ?: return null
            val lastPara = extractLastProseParagraph(detail) ?: return null
            val probe = stripInlineCodeAndLinkUrlsForQuestionProbe(lastPara)
            if (!containsSentenceTerminatingQuestionMark(probe)) return null
            val plain = stripOutcomeMarkdownToPlainText(lastPara)
            return plain.takeIf { it.isNotEmpty() && it.length <= 320 }
        }

    val prioritizedShowcaseFiles: List<String>
        get() {
            if (filesTouched.isEmpty()) return emptyList()
            val repo = mutableListOf<String>()
            val plan = mutableListOf<String>()
            val otherNonScratch = mutableListOf<String>()
            val scratch = mutableListOf<String>()
            val seen = hashSetOf<String>()

            for (raw in filesTouched.asReversed()) {
                val trimmed = raw.trim()
                if (trimmed.isEmpty()) continue
                val dedupKey = trimmed.replace('\\', '/')
                if (!seen.add(dedupKey)) continue
                if (isScratchArtifactPath(trimmed)) {
                    scratch += trimmed
                } else {
                    when (classifyTouchedPath(trimmed).fileClass) {
                        TouchedFileClass.REPO -> repo += trimmed
                        TouchedFileClass.PLAN -> plan += trimmed
                        TouchedFileClass.ARTIFACT, TouchedFileClass.MEMORY -> otherNonScratch += trimmed
                    }
                }
            }

            val nonScratch = repo + plan + otherNonScratch
            return if (nonScratch.isNotEmpty()) nonScratch else scratch
        }

    val isCustomRun: Boolean
        get() = run != null || agent == AgentKind.CUSTOM

    val supportsIdleCliResume: Boolean
        get() = !isCustomRun && (agent == AgentKind.CLAUDE || agent == AgentKind.CODEX || agent == AgentKind.GEMINI)

    val isCompletedState: Boolean
        get() = status == SessionStatus.ENDED || (status == SessionStatus.IDLE && hasCompletedWork)

    val effectiveRhythm: List<PulseOutcome>
        get() = run?.rhythm?.takeIf { it.isNotEmpty() } ?: rhythm

    val isQuotaLimitError: Boolean
        get() {
            if (status != SessionStatus.ERROR) return false
            if (digest?.headline.equals("Quota / rate limit reached", ignoreCase = true)) return true
            val err = lastError?.lowercase() ?: return false
            return QUOTA_ERROR_MARKERS.any { it in err }
        }

    val missionReceiptLine: String?
        get() {
            if (!isCompletedState) return null
            val durMs = lastTurnDurationMs ?: activeMs.takeIf { it > 0L }
            val hasDur = (durMs ?: 0L) >= 1000L
            val reads = digest?.stats?.reads ?: 0
            val edits = digest?.stats?.edits ?: 0
            val cost = usage?.formattedCost
            if (!hasDur && reads <= 0 && edits <= 0 && cost == null) return null

            val filesInGrid = instrumentFacts.any { it.label.equals("Files", ignoreCase = true) }

            return buildList {
                if (durMs != null && durMs >= 1000L) {
                    add("Finished in ${formatFlightDuration(durMs)}")
                } else {
                    add("Finished")
                }
                if (reads > 0) {
                    add(if (reads == 1) "1 read" else "$reads reads")
                }
                if (edits > 0) {
                    add(if (edits == 1) "1 edit" else "$edits edits")
                } else if (!filesInGrid) {
                    val files = maxOf(digest?.stats?.filesEdited ?: 0, repoFilesTouchedCount)
                    if (files > 0) {
                        add(if (files == 1) "1 file" else "$files files")
                    }
                }
                if (cost != null) add(cost)
            }.joinToString(" · ")
        }

    fun proactiveHandoffSignal(
        quotas: List<AgentQuota>,
        nowMs: Long,
        thresholdPct: Int = 25,
    ): ProactiveHandoffSignal? {
        // The work of a cloud session is on its machine, so nothing here can take it over.
        if (isCustomRun || cloud != null) return null
        if (isQuotaLimitError) return ProactiveHandoffSignal.QUOTA_EXHAUSTED
        if (status == SessionStatus.ENDED) return null
        if (advisories.any { it.kind == AdvisoryKind.FIX_LOOP }) {
            return ProactiveHandoffSignal.FIX_LOOP
        }
        if (advisories.any { it.kind == AdvisoryKind.TOOL_STALL }) {
            return ProactiveHandoffSignal.TOOL_STALL
        }
        if (quotaObserved) {
            val matched = quotas.firstOrNull { it.agent == agent }
            val binding = matched?.bindingWindow(nowMs)
            if (binding != null && binding.remainingPct <= thresholdPct) {
                return ProactiveHandoffSignal.LOW_RUNWAY
            }
        }
        if (advisories.any { it.kind == AdvisoryKind.CONTEXT_ROT } || (usage?.contextUsedPct ?: 0) >= 85) {
            return ProactiveHandoffSignal.CONTEXT_ROT
        }
        return null
    }

    val primaryActivityLine: String
        get() = digest?.headline?.takeIf { it.isNotBlank() } ?: when {
            waiting != null -> listOfNotNull(waiting.toolName, waiting.targetSummary)
                .joinToString(" → ")
                .ifBlank { waiting.messagePreview ?: "Waiting for input" }
            activeTools.isNotEmpty() -> {
                val t = activeTools.last()
                if (!t.targetSummary.isNullOrBlank()) "${t.name} → ${t.targetSummary}" else t.name
            }
            status == SessionStatus.ERROR && !lastError.isNullOrBlank() -> lastError
            !lastToolSummary.isNullOrBlank() -> lastToolSummary
            !lastOutcomePreview.isNullOrBlank() -> lastOutcomePreview
            !lastPromptPreview.isNullOrBlank() -> lastPromptPreview
            else -> status.badge
        }

    val canDismiss: Boolean
        get() = status == SessionStatus.IDLE ||
            status == SessionStatus.ENDED ||
            status == SessionStatus.STALE ||
            status == SessionStatus.ERROR

    val stagePhaseLabel: String
        get() = when (status) {
            SessionStatus.WAITING_INPUT ->
                if (digest?.phase == ActivityPhase.WAITING_ANSWER) "ANSWER" else "APPROVE"
            SessionStatus.ERROR -> "ERROR"
            SessionStatus.IDLE -> if (hasCompletedWork) "DONE" else "READY"
            SessionStatus.STALE -> if (run != null) "STALLED" else "STALE"
            SessionStatus.ENDED -> "DONE"
            SessionStatus.RUNNING -> {
                val r = run
                when {
                    r?.iterationTotal != null && r.iterationTotal > 0 -> "ITERATION"
                    r?.kind != null -> r.kind.label
                    r != null -> "LIVE"
                    else -> digest?.phase?.badge ?: if (activeTools.isNotEmpty()) "TOOL" else "LIVE"
                }
            }
        }

    val stageCaptionLine: String
        get() {
            run?.pulse?.trim()?.takeIf { it.isNotEmpty() }?.let { return it }
            return when (status) {
                SessionStatus.WAITING_INPUT ->
                    digest?.headline?.takeIf { it.isNotBlank() }
                        ?: waiting?.messagePreview?.takeIf { it.isNotBlank() }
                        ?: HerdallSharedStrings.stageWaitingFallback()
                SessionStatus.ERROR ->
                    digest?.headline?.takeIf { it.isNotBlank() }
                        ?: lastError?.takeIf { it.isNotBlank() }
                        ?: HerdallSharedStrings.stageErrorFallback()
                SessionStatus.RUNNING ->
                    digest?.headline?.takeIf { it.isNotBlank() } ?: primaryActivityLine
                SessionStatus.IDLE, SessionStatus.ENDED -> {
                    missionReceiptLine?.let { return it }
                    if (lastOutcomeDetail.isNullOrBlank()) {
                        lastOutcomePreview?.trim()?.takeIf { it.isNotEmpty() }?.let { return it }
                    }
                    val files = maxOf(digest?.stats?.filesEdited ?: 0, repoFilesTouchedCount)
                    when {
                        files > 0 -> HerdallSharedStrings.stageFilesUpdated(files)
                        !digest?.headline.isNullOrBlank() &&
                            !digest!!.headline.equals("Idle", ignoreCase = true) -> digest.headline
                        else -> HerdallSharedStrings.stageStandingBy()
                    }
                }
                SessionStatus.STALE ->
                    if (run != null) HerdallSharedStrings.stageStaleRunHeartbeat() else HerdallSharedStrings.stageInactiveSession()
            }
        }

    val timerAnchorMs: Long
        get() = when (status) {
            SessionStatus.WAITING_INPUT ->
                waiting?.sinceMs?.takeIf { it > 0L }
                    ?: statusChangedAtMs.takeIf { it > 0L }
                    ?: lastEventAtMs
            SessionStatus.RUNNING ->
                activeTools.lastOrNull()?.startedAtMs?.takeIf { it > 0L }
                    ?: statusChangedAtMs.takeIf { it > 0L }
                    ?: lastEventAtMs
            else -> lastEventAtMs.takeIf { it > 0L } ?: statusChangedAtMs
        }

    val hasCompletedWork: Boolean
        get() = (status == SessionStatus.IDLE || status == SessionStatus.ENDED) &&
            (filesTouched.isNotEmpty() ||
                (digest?.stats?.edits ?: 0) > 0 ||
                (digest?.stats?.commands ?: 0) > 0)

    val runningSubagentsCount: Int
        get() = activeSubagents.count { it.isActive }

    val finishedSubagentsCount: Int
        get() = activeSubagents.size - runningSubagentsCount

    val completedStepsCount: Int
        get() = planSteps.count {
            it.state.equals("done", ignoreCase = true) || it.state.equals("skipped", ignoreCase = true)
        }

    val hasFailedSteps: Boolean
        get() = planSteps.any { it.state.equals("error", ignoreCase = true) }

    val activeStepHeadline: String?
        get() {
            val activeLabels = planSteps
                .filter { it.state.equals("active", ignoreCase = true) }
                .map { it.label.trim() }
                .filter { it.isNotEmpty() }
            val first = activeLabels.firstOrNull() ?: return null
            if (activeLabels.size >= 2) {
                val suffix = " (+${activeLabels.size - 1})"
                if (first.length + suffix.length <= 80) {
                    return "$first$suffix"
                }
            }
            return first
        }

    val instrumentFacts: List<InstrumentFact>
        get() {
            val out = mutableListOf<InstrumentFact>()
            fun addUnique(label: String, value: String) {
                val cleanLabel = label.trim()
                val cleanVal = value.trim()
                if (cleanLabel.isEmpty() || cleanVal.isEmpty()) return
                if (out.none { it.label.equals(cleanLabel, ignoreCase = true) }) {
                    out += InstrumentFact(cleanLabel, cleanVal)
                }
            }

            // 1. Custom run.metrics (up to 3) / Progress
            run?.metrics?.entries?.take(3)?.forEach { (k, v) ->
                addUnique(k.replace('_', ' '), v)
            }

            if (out.size < 3) {
                val cur = run?.iterationCurrent
                val tot = run?.iterationTotal
                if (cur != null && tot != null && tot > 0) {
                    val pct = ((cur.coerceIn(0, tot).toFloat() / tot.toFloat()) * 100f).toInt()
                    addUnique("Progress", "$pct%")
                } else if (run?.progressPct != null) {
                    addUnique("Progress", "${run.progressPct.coerceIn(0, 100)}%")
                }
            }

            // 1b. STEPS when plan_steps is present
            if (out.size < 3 && planSteps.isNotEmpty()) {
                addUnique("Steps", "$completedStepsCount/${planSteps.size}")
            }

            // 2. FILES (Repo files only via classifyTouchedPath or digest.stats.filesEdited)
            val files = maxOf(digest?.stats?.filesEdited ?: 0, repoFilesTouchedCount)
            if (out.size < 3 && files > 0) {
                addUnique("Files", if (files == 1) "1 edited" else "$files edited")
            }

            // 2b. LINES (agent-reported totals)
            val lines = lineTotals
            if (out.size < 3 && lines != null && out.none { it.label.equals("Lines", ignoreCase = true) }) {
                out += InstrumentFact("Lines", lines.displayText, lines.accessibilityLabel)
            }

            // 3. TOOLS / Active
            val ops = (digest?.stats?.reads ?: 0) + (digest?.stats?.edits ?: 0) + (digest?.stats?.commands ?: 0)
            if (out.size < 3 && ops > 0) {
                addUnique("Tools", if (ops == 1) "1 call" else "$ops calls")
            } else if (out.size < 3 && activeTools.isNotEmpty()) {
                addUnique("Active", activeTools.last().name)
            }

            // 4. TIME on completed state when duration >= 1s
            if (out.size < 3 && isCompletedState) {
                val durMs = lastTurnDurationMs ?: activeMs.takeIf { it > 0L }
                if (durMs != null && durMs >= 1000L) {
                    addUnique("Time", formatFlightDuration(durMs))
                }
            }

            // 5. SUBAGENTS when present
            if (out.size < 3 && activeSubagents.isNotEmpty()) {
                val total = activeSubagents.size
                val finished = finishedSubagentsCount
                val running = runningSubagentsCount
                val subVal = if (finished > 0) "$finished/$total done" else "$running active"
                addUnique("Subagents", subVal)
            }

            // 6. TURN
            if (out.size < 3 && turnSeq > 0) {
                addUnique("Turn", "#$turnSeq")
            }

            // 7. NODE
            if (out.size < 3) {
                run?.currentNode?.trim()?.takeIf { it.isNotEmpty() }?.let { addUnique("Node", it) }
            }

            // 8. BRANCH (only if long > 24 chars and truncated in subtitle, or subtitle didn't show gitBranch)
            if (out.size < 3) {
                val cleanBranch = gitBranch?.trim()?.takeIf { it.isNotEmpty() }
                if (cleanBranch != null) {
                    val shownInSubtitle = stageSubtitleBranch == cleanBranch
                    if (!shownInSubtitle || cleanBranch.length > 24) {
                        addUnique("Branch", cleanBranch)
                    }
                }
            }

            // 9. Fallbacks
            if (out.size < 3) {
                addUnique("Harness", stageSubtitleAgent)
            }
            if (out.size < 3) {
                addUnique("Phase", stagePhaseLabel)
            }
            if (out.size < 3) {
                addUnique("Surface", surface.displayName)
            }
            return out.take(3)
        }

}

@Serializable
data class CanonicalEvent(
    val id: Long? = null,
    val seq: Long = 0L,
    val source: String = "hook",
    @SerialName("session_key") val sessionKey: String,
    val agent: AgentKind,
    val surface: AgentSurface = AgentSurface.UNKNOWN,
    @SerialName("timestamp_ms") val timestampMs: Long = 0L,
    val cwd: String? = null,
    @SerialName("project_root") val projectRoot: String? = null,
    val model: String? = null,
    val kind: JsonObject = JsonObject(emptyMap()),
) {
    val kindType: String
        get() = (kind["type"] as? JsonPrimitive)?.takeIf { it.isString }?.contentOrNull ?: "event"

    val summaryLine: String
        get() {
            fun str(k: String): String? =
                (kind[k] as? JsonPrimitive)?.takeIf { it.isString }?.contentOrNull?.takeIf { it.isNotBlank() }

            return when (kindType) {
                "session_started" -> "Session started"
                "turn_started" -> str("prompt_preview") ?: "New turn started"
                "tool_started" -> {
                    val tool = str("tool_name") ?: "Tool"
                    val target = str("target_summary")
                    if (target != null) "$tool → $target" else tool
                }
                "tool_finished" -> {
                    val tool = str("tool_name") ?: "Tool"
                    val target = str("target_summary")
                    val err = str("error_summary")
                    val base = if (target != null) "$tool → $target" else tool
                    if (err != null) "$base · $err" else base
                }
                "waiting_for_input" -> {
                    val tool = str("tool_name")
                    val target = str("target_summary")
                    val msg = str("message_preview")
                    when {
                        tool != null && target != null -> "Waiting: $tool → $target"
                        msg != null -> "Waiting: $msg"
                        else -> "Waiting for input"
                    }
                }
                "subagent_started" -> "Subagent: ${str("label") ?: "spawned"}"
                "subagent_finished" ->
                    if ((kind["ok"] as? JsonPrimitive)?.booleanOrNull == false) "Subagent failed" else "Subagent finished"
                "turn_finished" -> str("error_summary") ?: str("outcome_preview") ?: "Turn finished"
                "session_ended" -> "Session ended"
                else -> kindType.replace('_', ' ')
            }
        }

    val durationMs: Long?
        get() = (kind["duration_ms"] as? JsonPrimitive)?.longOrNull

    val isError: Boolean
        get() {
            if ((kindType == "tool_finished" || kindType == "subagent_finished") &&
                (kind["ok"] as? JsonPrimitive)?.booleanOrNull == false
            ) {
                return true
            }
            val err = (kind["error_summary"] as? JsonPrimitive)
                ?.takeIf { it.isString }
                ?.contentOrNull
                ?.takeIf { it.isNotBlank() }
            return err != null
        }
}

@Serializable
data class HostInfo(
    val name: String = "Herdall Host",
    @SerialName("daemon_epoch") val daemonEpoch: String = "",
    val seq: Long = 0L,
    val version: String = "",
    val power: HostPowerState? = null,
)

@Serializable
data class MissionSummary(
    val running: Int = 0,
    val waiting: Int = 0,
    val error: Int = 0,
    val idle: Int = 0,
    val stale: Int = 0,
    val ended: Int = 0,
    val total: Int = 0,
)

@Serializable
data class AttentionItem(
    @SerialName("session_key") val sessionKey: String,
    val agent: String,
    @SerialName("project_name") val projectName: String,
    val status: SessionStatus,
    val headline: String,
    val detail: String? = null,
    @SerialName("since_ms") val sinceMs: Long = 0L,
    val muted: Boolean = false,
)

@Serializable
data class PairedHostConfig(
    val hostName: String,
    val hosts: List<String>,
    val tlsPort: Int,
    val fingerprintB64Url: String,
    val deviceId: String,
    val deviceToken: String,
    val e2eeKeyB64Url: String? = null,
    val relayUrl: String? = null,
    val roomId: String? = null,
    val clientTicket: String? = null,
    val cachedPushGrants: Map<String, String> = emptyMap(),
    val syncedFcmToken: String? = null,
    val lastConnectedAtMs: Long = 0L,
    /** [HostCapabilities.alertHostTag]; null until the computer sent it. */
    val alertHostTag: String? = null,
    /** Set when this entry is no computer but the user's cloud sessions, see [isCloud]. */
    val cloud: CloudAccess? = null,
) {
    /** Cloud machines leave their sessions at the relay, and this phone reads them there itself. */
    val isCloud: Boolean
        get() = cloud != null

    val hostId: String
        get() = roomId?.takeIf { it.isNotBlank() } ?: fingerprintB64Url

    val shortFingerprint: String
        get() = fingerprintB64Url.take(12)

    val hasRelay: Boolean
        get() = !e2eeKeyB64Url.isNullOrBlank() &&
            !relayUrl.isNullOrBlank() &&
            !roomId.isNullOrBlank() &&
            (isCloud || !clientTicket.isNullOrBlank())

    val isRelayOnly: Boolean
        get() = hosts.isEmpty() && hasRelay

    val endpointDisplay: String
        get() = if (isRelayOnly || (hosts.isEmpty() && tlsPort == 0)) {
            "E2EE Relay only (headless)"
        } else {
            "${hosts.joinToString(", ")}:$tlsPort"
        }

    fun withPrioritizedHost(host: String): PairedHostConfig {
        val cleaned = host.trim()
        if (cleaned.isEmpty()) return this
        val next = listOf(cleaned) + hosts.filter { it != cleaned }
        return copy(hosts = next)
    }

    override fun toString(): String =
        "PairedHostConfig(hostId=$hostId, hostName=$hostName, hosts=$hosts, tlsPort=$tlsPort, fp=$shortFingerprint…, deviceId=$deviceId, deviceToken=<redacted>, hasRelay=$hasRelay, e2eeKey=<redacted>, clientTicket=<redacted>, cachedGrants=${cachedPushGrants.size}, hasSyncedFcm=${!syncedFcmToken.isNullOrBlank()})"
}

/** The key of the cloud link, and what the user marked. No computer keeps the marks for the phone. */
@Serializable
data class CloudAccess(
    val key: String,
    val pinned: Set<String> = emptySet(),
    val muted: Set<String> = emptySet(),
    /** SHA-256 of the push token the machines can alert, and when the board got it. */
    val alertsFor: String? = null,
    val alertsAtMs: Long = 0L,
) {
    override fun toString(): String = "CloudAccess(key=<redacted>, pinned=${pinned.size}, muted=${muted.size})"
}

/**
 * This phone's place on a cloud board the user removed. While it is there the machines keep alerting
 * this phone, so it is kept until the relay confirmed that the place is empty.
 */
@Serializable
data class CloudLeave(
    val key: String,
    val relayUrl: String,
    val slot: String,
    val sinceMs: Long,
) {
    override fun toString(): String = "CloudLeave(key=<redacted>, relayUrl=$relayUrl, sinceMs=$sinceMs)"
}

@Serializable
data class PairedHostsStoreState(
    val hosts: List<PairedHostConfig> = emptyList(),
    val activeHostId: String? = null,
    /** Boards this phone still has to be taken off. Never shown. */
    val cloudLeaves: List<CloudLeave> = emptyList(),
) {
    val activeHost: PairedHostConfig?
        get() = hosts.firstOrNull { it.hostId == activeHostId } ?: hosts.firstOrNull()
}

data class PairingPayload(
    val hosts: List<String>,
    val port: Int,
    val fingerprintB64Url: String,
    val code: String,
    val hostName: String,
    val relayUrl: String? = null,
    val roomId: String? = null,
    val pairingTicket: String? = null,
) {
    val hasRelay: Boolean
        get() = !relayUrl.isNullOrBlank() && !roomId.isNullOrBlank() && !pairingTicket.isNullOrBlank()

    override fun toString(): String =
        "PairingPayload(hostName=$hostName, hosts=$hosts, port=$port, fp=${fingerprintB64Url.take(12)}…, code=<redacted>, hasRelay=$hasRelay, pt=<redacted>)"
}

@Serializable
data class PairExchangeRequest(
    val code: String,
    @SerialName("device_name") val deviceName: String,
    val platform: String,
) {
    override fun toString(): String =
        "PairExchangeRequest(code=<redacted>, deviceName=$deviceName, platform=$platform)"
}

@Serializable
data class PairExchangeResponse(
    @SerialName("device_id") val deviceId: String,
    @SerialName("device_token") val deviceToken: String,
    @SerialName("device_name") val deviceName: String,
    val platform: String,
    @SerialName("daemon_epoch") val daemonEpoch: String,
    @SerialName("e2ee_key") val e2eeKey: String? = null,
    @SerialName("relay_url") val relayUrl: String? = null,
    @SerialName("room_id") val roomId: String? = null,
    @SerialName("client_ticket") val clientTicket: String? = null,
) {
    override fun toString(): String =
        "PairExchangeResponse(deviceId=$deviceId, deviceToken=<redacted>, deviceName=$deviceName, platform=$platform, daemonEpoch=$daemonEpoch, e2eeKey=<redacted>, clientTicket=<redacted>)"
}

enum class TransportKind {
    LAN,
    TAILSCALE,
    RELAY,
    LOOPBACK;

    val label: String
        get() = when (this) {
            LAN -> "LAN"
            TAILSCALE -> "Tailscale"
            RELAY -> "Relay"
            LOOPBACK -> "Local"
        }

}

/** One page of the sessions that left the list, newest first (`GET /v1/history`). */
@Serializable
data class HistoryResponse(
    val sessions: List<SessionSnapshot> = emptyList(),
    @SerialName("has_more") val hasMore: Boolean = false,
)

/** What the history page shows. Mirrored by `HistoryState` in `Models.swift`. */
data class HistoryState(
    val sessions: List<SessionSnapshot> = emptyList(),
    val hasMore: Boolean = false,
    val isBusy: Boolean = false,
    /** The computer has answered at least once. */
    val isLoaded: Boolean = false,
    val error: String? = null,
    /** The request that failed was for older sessions, not for the newest ones. */
    val failedOlder: Boolean = false,
    /** Loaded earlier and not on the pages now. Only so that an open one does not vanish. */
    private val others: List<SessionSnapshot> = emptyList(),
) {
    /** Rows for the sessions that are not back in the list by now ([listed]). */
    fun rows(listed: Set<String>, nowMs: Long): List<InboxRow> =
        sessions.filter { it.sessionKey !in listed }
            .map { InboxPresenter.row(it, InboxSection.EARLIER, nowMs, hostName = null) }

    fun session(sessionKey: String): SessionSnapshot? =
        (sessions.asSequence() + others).firstOrNull { it.sessionKey == sessionKey }

    /** [detail] with the way a reply goes that the history knows: the computer keeps it only for listed sessions. */
    fun withRoute(detail: SessionSnapshot): SessionSnapshot =
        session(detail.sessionKey)?.let { detail.copy(replyRoute = it.replyRoute, keptOpen = true) } ?: detail

    /**
     * The state after [page] arrived: added below when it is [older], else the pages start over.
     * A session can enter the history anywhere, so older pages from before could hide a gap.
     */
    fun withPage(page: HistoryResponse, older: Boolean): HistoryState {
        val shown = ((if (older) sessions else emptyList()) + page.sessions).distinctBy { it.sessionKey }
        val keys = shown.mapTo(mutableSetOf()) { it.sessionKey }
        return HistoryState(
            sessions = shown,
            hasMore = page.hasMore && page.sessions.isNotEmpty(),
            isLoaded = true,
            others = (sessions + others).filter { it.sessionKey !in keys }.distinctBy { it.sessionKey },
        )
    }

    /** Takes over what happened to sessions that were back in the list, so nothing older shows once they leave it. */
    fun following(listed: Map<String, SessionSnapshot>): HistoryState {
        fun List<SessionSnapshot>.updated() = map { listed[it.sessionKey]?.copy(keptOpen = true) ?: it }
        return copy(sessions = sessions.updated().sortedByDescending { it.lastEventAtMs }, others = others.updated())
    }
}

const val MAX_SEEN_OUTCOMES: Int = 200

/**
 * True when a completed or idle session has a fresh outcome (closing question, preview, or detail)
 * that has not yet been acknowledged at its current [SessionSnapshot.lastEventAtMs].
 */
fun hasUnseenOutcome(session: SessionSnapshot, seenOutcomes: Map<String, Long>): Boolean {
    if (session.keptOpen) return false
    if (session.status == SessionStatus.WAITING_INPUT || session.status == SessionStatus.ERROR) return false
    if (!session.isCompletedState && session.status != SessionStatus.IDLE) return false
    val hasOutcome = session.outcomeClosingQuestion != null ||
        !session.lastOutcomePreview.isNullOrBlank() ||
        !session.lastOutcomeDetail.isNullOrBlank()
    if (!hasOutcome) return false
    return seenOutcomes[session.sessionKey] != session.lastEventAtMs
}

fun pruneSeenOutcomes(
    seenOutcomes: Map<String, Long>,
    maxEntries: Int = MAX_SEEN_OUTCOMES,
): Map<String, Long> {
    if (maxEntries <= 0) return emptyMap()
    if (seenOutcomes.size <= maxEntries) return seenOutcomes
    return seenOutcomes.entries
        .sortedByDescending { it.value }
        .take(maxEntries)
        .associate { it.key to it.value }
}

sealed class ConnectionState {
    data object Unpaired : ConnectionState()
    data class Connecting(val host: String) : ConnectionState()
    data class Connected(val host: String, val transport: TransportKind) : ConnectionState()
    data class HostOffline(val hostName: String) : ConnectionState()
    data class Reconnecting(val attempt: Int, val lastError: String?) : ConnectionState()
    data object Revoked : ConnectionState()
}

object PairingUriParser {
    private const val PREFIX = "herdall://pair?"

    fun parse(raw: String, allowLoopbackHttp: Boolean = false): Result<PairingPayload> {
        val trimmed = raw.trim()
        if (!trimmed.startsWith(PREFIX)) {
            return Result.failure(IllegalArgumentException("Expected herdall://pair?... URI"))
        }
        val query = trimmed.removePrefix(PREFIX)
        val params = mutableMapOf<String, String>()
        for (part in query.split('&')) {
            if (part.isEmpty()) continue
            val idx = part.indexOf('=')
            if (idx <= 0) continue
            val k = part.substring(0, idx)
            val v = percentDecode(part.substring(idx + 1))
            params[k] = v
        }
        val version = params["v"]
        if (version != "1") {
            return Result.failure(IllegalArgumentException("Unsupported pairing version: $version"))
        }

        // All-or-none validation for optional remote E2EE relay parameters (`r`, `rid`, `pt`).
        val rawRelayUrl = params["r"]?.trim()?.takeIf { it.isNotEmpty() }
        val rawRoomId = params["rid"]?.trim()?.takeIf { it.isNotEmpty() }
        val rawPairingTicket = params["pt"]?.trim()?.takeIf { it.isNotEmpty() }
        val relayParamCount = listOfNotNull(rawRelayUrl, rawRoomId, rawPairingTicket).size
        if (relayParamCount in 1..2) {
            return Result.failure(IllegalArgumentException("Incomplete relay parameters (r, rid, pt must all be present)"))
        }
        val relayUrl = if (rawRelayUrl != null) {
            val normalized = rawRelayUrl.trimEnd('/')
            if (!isValidRelayUrl(normalized, allowLoopbackHttp)) {
                return Result.failure(IllegalArgumentException("Invalid relay URL (r): must use https://"))
            }
            normalized
        } else null

        if (rawRoomId != null && !isValidSha256B64Url(rawRoomId)) {
            return Result.failure(IllegalArgumentException("Invalid relay room ID (rid)"))
        }
        if (rawPairingTicket != null && !isValidSignedTicket(rawPairingTicket)) {
            return Result.failure(IllegalArgumentException("Invalid relay pairing ticket (pt)"))
        }
        val hasRelay = relayUrl != null && rawRoomId != null && rawPairingTicket != null

        val hosts = params["h"]
            ?.split(',')
            ?.map { it.trim() }
            ?.filter { it.isNotEmpty() }
            .orEmpty()
        val rawPort = params["p"]?.trim()
        val isRelayOnlyUri = hasRelay && hosts.isEmpty() && (rawPort.isNullOrEmpty() || rawPort == "0")
        val port = if (isRelayOnlyUri) {
            0
        } else {
            if (hosts.isEmpty()) {
                return Result.failure(IllegalArgumentException("Missing host candidates (h)"))
            }
            if (hosts.any { !isValidHostCandidate(it) }) {
                return Result.failure(IllegalArgumentException("Invalid host candidate in h"))
            }
            val parsedPort = rawPort?.toIntOrNull()
                ?: return Result.failure(IllegalArgumentException("Invalid port (p)"))
            if (parsedPort !in 1..65535) {
                return Result.failure(IllegalArgumentException("Port out of range: $parsedPort"))
            }
            parsedPort
        }
        val fp = params["fp"]?.trim().orEmpty()
        if (!isValidSha256B64Url(fp)) {
            return Result.failure(IllegalArgumentException("Missing or invalid TLS fingerprint (fp)"))
        }
        val code = params["c"]?.trim().orEmpty()
        if (code.length < 8) {
            return Result.failure(IllegalArgumentException("Missing pairing code (c)"))
        }
        val hostName = params["n"]?.trim()?.takeIf { it.isNotEmpty() } ?: hosts.firstOrNull() ?: "Herdall Host"

        return Result.success(
            PairingPayload(
                hosts = hosts,
                port = port,
                fingerprintB64Url = fp,
                code = code,
                hostName = hostName,
                relayUrl = relayUrl,
                roomId = rawRoomId,
                pairingTicket = rawPairingTicket,
            )
        )
    }

    internal fun percentDecode(input: String): String {
        val out = ByteArray(input.encodeToByteArray().size)
        var outLen = 0
        var i = 0
        while (i < input.length) {
            val ch = input[i]
            if (ch == '%' && i + 2 < input.length) {
                val hi = input[i + 1].digitToIntOrNull(16)
                val lo = input[i + 2].digitToIntOrNull(16)
                if (hi != null && lo != null) {
                    out[outLen++] = ((hi shl 4) or lo).toByte()
                    i += 3
                    continue
                }
            }
            val utf8 = ch.toString().encodeToByteArray()
            for (b in utf8) {
                if (outLen < out.size) {
                    out[outLen++] = b
                }
            }
            i++
        }
        return out.copyOf(outLen).decodeToString()
    }

    private fun isValidSha256B64Url(fp: String): Boolean =
        fp.length == 43 && fp.all { ch ->
            ch in 'A'..'Z' || ch in 'a'..'z' || ch in '0'..'9' || ch == '-' || ch == '_'
        }

    internal fun isValidRelayUrl(url: String, allowLoopbackHttp: Boolean): Boolean {
        if (url.isEmpty() || url.length > 256 || url.any { it.isWhitespace() || it.isISOControl() }) {
            return false
        }
        val lower = url.lowercase()
        if (lower.startsWith("https://")) {
            val rest = url.substring(8)
            return rest.isNotEmpty() && !rest.startsWith('/')
        }
        if (allowLoopbackHttp && (
                lower.startsWith("http://127.0.0.1:") ||
                lower == "http://127.0.0.1" ||
                lower.startsWith("http://localhost:") ||
                lower == "http://localhost"
            )
        ) {
            return true
        }
        return false
    }

    private fun isValidSignedTicket(ticket: String): Boolean {
        if (ticket.length > 1024) return false
        val parts = ticket.split('.')
        if (parts.size != 2 || parts[0].isEmpty() || parts[1].length != 43) return false
        return parts.all { seg ->
            seg.all { ch -> ch in 'A'..'Z' || ch in 'a'..'z' || ch in '0'..'9' || ch == '-' || ch == '_' }
        }
    }

    private fun isValidHostCandidate(host: String): Boolean {
        if (host.isEmpty() || host.length > 253) return false
        return host.all { ch ->
            ch in 'A'..'Z' || ch in 'a'..'z' || ch in '0'..'9' ||
                ch == '.' || ch == '-' || ch == ':' || ch == '[' || ch == ']'
        }
    }
}

fun classifyTransport(host: String): TransportKind {
    val clean = host.trim().lowercase()
    if (clean == "127.0.0.1" || clean == "localhost" || clean == "::1") {
        return TransportKind.LOOPBACK
    }
    if (clean.endsWith(".ts.net")) {
        return TransportKind.TAILSCALE
    }
    val parts = clean.split('.')
    if (parts.size == 4) {
        val a = parts[0].toIntOrNull()
        val b = parts[1].toIntOrNull()
        if (a == 100 && b != null && (b and 0b1100_0000) == 64) {
            return TransportKind.TAILSCALE
        }
    }
    return TransportKind.LAN
}

enum class TouchedFileClass {
    REPO,
    ARTIFACT,
    PLAN,
    MEMORY;

    val wireName: String
        get() = name.lowercase()
}

data class ClassifiedTouchedFile(
    val rawPath: String,
    val fileName: String,
    val directory: String?,
    val fileClass: TouchedFileClass,
    val badgeLabel: String?,
)

fun isScratchArtifactPath(raw: String): Boolean {
    val clean = raw.trim().replace('\\', '/')
    val cleanLow = clean.lowercase()
    if (cleanLow.startsWith("scratch/") || cleanLow.startsWith("./scratch/")) {
        return true
    }
    val check = if (clean.startsWith("/")) clean else "/$clean"
    val low = check.lowercase()
    if (low.contains("/.gemini/antigravity") && low.contains("/brain/") && low.contains("/scratch/")) {
        return true
    }
    val geminiMarker = "/.gemini/"
    val geminiIdx = low.indexOf(geminiMarker)
    return geminiIdx >= 0 && low.substring(geminiIdx).contains("/scratch/")
}

fun classifyTouchedPath(raw: String): ClassifiedTouchedFile {
    val clean = raw.trim().replace('\\', '/')
    val parts = clean.split('/').filter { it.isNotEmpty() }
    val fileName = parts.lastOrNull() ?: clean
    val check = if (clean.startsWith("/")) clean else "/$clean"
    val low = check.lowercase()

    if (low.contains("/.gemini/antigravity/brain/") ||
        low.contains("/.gemini/antigravity-cli/brain/") ||
        low.contains("/.gemini/antigravity-ide/brain/")
    ) {
        return ClassifiedTouchedFile(
            rawPath = raw,
            fileName = fileName,
            directory = null,
            fileClass = TouchedFileClass.ARTIFACT,
            badgeLabel = "ARTIFACT",
        )
    }

    if (low.contains("/.claude/plans/")) {
        return ClassifiedTouchedFile(
            rawPath = raw,
            fileName = fileName,
            directory = null,
            fileClass = TouchedFileClass.PLAN,
            badgeLabel = "PLAN",
        )
    }

    val projMarker = "/.claude/projects/"
    val projIdx = low.indexOf(projMarker)
    if (projIdx >= 0 && low.substring(projIdx + projMarker.length).contains("/memory/")) {
        return ClassifiedTouchedFile(
            rawPath = raw,
            fileName = fileName,
            directory = null,
            fileClass = TouchedFileClass.MEMORY,
            badgeLabel = "MEMORY",
        )
    }

    val rawParentParts = if (parts.size > 1) parts.dropLast(1) else emptyList()
    val parentParts = rawParentParts.filterNot { UUID_SEGMENT_REGEX.matches(it) }
    val isAbsoluteOrHome = clean.startsWith("/") ||
        clean.startsWith("~/") ||
        (clean.length >= 2 && clean[1] == ':')

    val directory: String? = if (parentParts.isEmpty()) {
        null
    } else if (!isAbsoluteOrHome) {
        parentParts.joinToString("/")
    } else {
        var stripped = parentParts
        if (stripped.firstOrNull() == "~") {
            stripped = stripped.drop(1)
        } else if (stripped.size >= 2 && (stripped[0].equals("Users", ignoreCase = true) || stripped[0].equals("home", ignoreCase = true))) {
            stripped = stripped.drop(2)
        } else if (stripped.firstOrNull()?.endsWith(":") == true) {
            stripped = stripped.drop(1)
            if (stripped.size >= 2 && stripped[0].equals("Users", ignoreCase = true)) {
                stripped = stripped.drop(2)
            }
        }
        val tail = stripped.takeLast(2)
        if (tail.isEmpty()) null else tail.joinToString("/")
    }

    return ClassifiedTouchedFile(
        rawPath = raw,
        fileName = fileName,
        directory = directory,
        fileClass = TouchedFileClass.REPO,
        badgeLabel = null,
    )
}

private val UUID_SEGMENT_REGEX =
    Regex("^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$")
private val MODEL_PROVIDER_PREFIXES = listOf("anthropic/", "openai/", "google/", "models/")
private val DATED_SUFFIX_REGEX = Regex("([-@]20\\d{6}|-20\\d{2}-\\d{2}-\\d{2})$")
private val CLAUDE_FAMILY_FIRST_REGEX = Regex("^claude-(opus|sonnet|haiku)-(\\d+)(?:[-.](\\d{1,2})(?!\\d))?.*$")
private val CLAUDE_VERSION_FIRST_REGEX = Regex("^claude-(\\d+)(?:[-.](\\d{1,2})(?!\\d))?-(opus|sonnet|haiku).*$")
private val GEMINI_VARIANT_REGEX = Regex("^gemini-(\\d+(?:\\.\\d+)?)-(pro|flash).*$")
private val O_SERIES_REGEX = Regex("^o[134]($|[-.].*)$")

fun formatShortModelName(raw: String?): String? {
    val trimmed = raw?.trim()?.takeIf { it.isNotEmpty() } ?: return null
    var s = trimmed
    val lowStart = s.lowercase()
    for (prefix in MODEL_PROVIDER_PREFIXES) {
        if (lowStart.startsWith(prefix)) {
            s = s.substring(prefix.length).trim()
            break
        }
    }
    if (s.isEmpty()) return null
    s = DATED_SUFFIX_REGEX.replace(s, "")
    val low = s.lowercase()

    CLAUDE_FAMILY_FIRST_REGEX.matchEntire(low)?.let { m ->
        val family = m.groupValues[1].replaceFirstChar { it.uppercaseChar() }
        val major = m.groupValues[2]
        val minor = m.groupValues[3]
        return if (minor.isNotEmpty()) "$family $major.$minor" else "$family $major"
    }

    CLAUDE_VERSION_FIRST_REGEX.matchEntire(low)?.let { m ->
        val major = m.groupValues[1]
        val minor = m.groupValues[2]
        val family = m.groupValues[3].replaceFirstChar { it.uppercaseChar() }
        return if (minor.isNotEmpty()) "$family $major.$minor" else "$family $major"
    }

    if (low == "gemini-4" || low.startsWith("gemini-4-")) {
        return "Gemini 4"
    }
    if (low.startsWith("gemini-2.5-pro")) {
        return "Gemini 2.5 Pro"
    }
    if (low.startsWith("gemini-2.5-flash")) {
        return "Gemini 2.5 Flash"
    }
    GEMINI_VARIANT_REGEX.matchEntire(low)?.let { m ->
        val ver = m.groupValues[1]
        val tier = m.groupValues[2].replaceFirstChar { it.uppercaseChar() }
        return "Gemini $ver $tier".take(18).trimEnd()
    }

    if (low.startsWith("gpt-")) {
        val rest = s.substring(4).trim()
        return if (rest.isEmpty()) "GPT" else "GPT-$rest".take(18).trimEnd('-', ' ')
    }

    if (O_SERIES_REGEX.matches(low)) {
        return low.take(18).trimEnd('-', ' ')
    }

    val cleaned = s
        .replace('_', ' ')
        .replace('-', ' ')
        .split(' ')
        .filter { it.isNotBlank() }
        .joinToString(" ") { token ->
            if (token.first().isLetter() && token.none { it.isUpperCase() }) {
                token.replaceFirstChar { it.uppercaseChar() }
            } else {
                token
            }
        }
        .trim()
    if (cleaned.isEmpty()) return null
    return cleaned.take(18).trimEnd('-', ' ')
}

fun shortenFilePath(raw: String): String {
    val clean = raw.trim().replace('\\', '/')
    val parts = clean.split('/').filter { it.isNotEmpty() }
    return when {
        parts.isEmpty() -> clean
        parts.size == 1 -> parts[0]
        else -> "${parts[parts.size - 2]}/${parts.last()}"
    }
}

data class PairingErrorAdvice(
    val title: String,
    val guidance: String,
    val suggestOpenSettings: Boolean = false,
)

fun diagnosePairingError(rawMessage: String?): PairingErrorAdvice =
    HerdallSharedStrings.diagnosePairingError(rawMessage)

fun cleanDiscoveredServiceName(rawName: String): String {
    var s = rawName.trim()
    if (s.startsWith("Herdall (") && s.endsWith(")")) {
        s = s.removePrefix("Herdall (").removeSuffix(")").trim()
    }
    if (s.endsWith(".local")) {
        s = s.removeSuffix(".local").trim()
    }
    return s.ifBlank { "Mac" }
}

private val outcomeTruncatedRegex = Regex("""\r?\n?<truncated\s+\d+\s+bytes>\r?\n?""")
private val outcomeMdLinkRegex = Regex("""\[([^\[\]\n]+)]\(([^)\s]+)\)""")

private fun stripInlineMarkdownPlain(line: String): String {
    val unlinked = outcomeMdLinkRegex.replace(line) { it.groupValues[1] }
    val sb = StringBuilder(unlinked.length)
    var i = 0
    val len = unlinked.length
    while (i < len) {
        val c = unlinked[i]
        when {
            c == '`' -> {
                val end = unlinked.indexOf('`', i + 1)
                if (end > i + 1) {
                    sb.append(unlinked, i + 1, end)
                    i = end + 1
                } else {
                    sb.append(c); i++
                }
            }
            unlinked.startsWith("***", i) -> {
                val end = unlinked.indexOf("***", i + 3)
                if (end > i + 3) {
                    sb.append(unlinked, i + 3, end)
                    i = end + 3
                } else {
                    sb.append(c); i++
                }
            }
            unlinked.startsWith("**", i) || unlinked.startsWith("__", i) -> {
                val marker = unlinked.substring(i, i + 2)
                val end = unlinked.indexOf(marker, i + 2)
                if (end > i + 2) {
                    sb.append(unlinked, i + 2, end)
                    i = end + 2
                } else {
                    sb.append(c); i++
                }
            }
            c == '*' -> {
                val end = unlinked.indexOf('*', i + 1)
                if (end > i + 1) {
                    sb.append(unlinked, i + 1, end)
                    i = end + 1
                } else {
                    sb.append(c); i++
                }
            }
            c == '_' && (i == 0 || !unlinked[i - 1].isLetterOrDigit()) -> {
                var end = unlinked.indexOf('_', i + 1)
                while (end > i + 1 && end + 1 < len && unlinked[end + 1].isLetterOrDigit()) {
                    end = unlinked.indexOf('_', end + 1)
                }
                if (end > i + 1) {
                    sb.append(unlinked, i + 1, end)
                    i = end + 1
                } else {
                    sb.append(c); i++
                }
            }
            else -> {
                sb.append(c); i++
            }
        }
    }
    return sb.toString()
}

/** Every kind of space counts, no-break spaces too: `\s` leaves those out on Android. */
private fun String.withSingleSpaces(): String =
    map { if (it.isWhitespace()) ' ' else it }.joinToString("").split(' ').filter { it.isNotEmpty() }.joinToString(" ")

internal fun stripOutcomeMarkdownToPlainText(raw: String): String {
    val s1 = outcomeTruncatedRegex.replace(raw, " … ")
    val parts = mutableListOf<String>()
    for (rawLine in s1.lineSequence()) {
        val trimmed = rawLine.trim()
        if (trimmed.isEmpty() || trimmed.startsWith("```") || trimmed.startsWith("~~~") ||
            trimmed == "---" || trimmed == "***" || trimmed == "___"
        ) {
            continue
        }
        var line = trimmed.trimStart('#').trimStart()
        while (line.startsWith(">")) {
            line = line.removePrefix(">").trimStart()
        }
        val bulleted = when {
            line.startsWith("- ") -> "• " + line.removePrefix("- ").trimStart()
            line.startsWith("* ") -> "• " + line.removePrefix("* ").trimStart()
            else -> line
        }
        val cleaned = stripInlineMarkdownPlain(bulleted).withSingleSpaces()
        if (cleaned.isNotEmpty()) {
            parts += cleaned
        }
    }
    return if (parts.isNotEmpty()) {
        parts.joinToString(" ")
    } else {
        s1.withSingleSpaces()
    }
}

private fun extractLastProseParagraph(detail: String): String? {
    val proseLines = mutableListOf<String>()
    var inFence = false
    for (rawLine in detail.lineSequence()) {
        val trimmed = rawLine.trim()
        if (trimmed.startsWith("```") || trimmed.startsWith("~~~")) {
            inFence = !inFence
            if (proseLines.lastOrNull()?.isNotEmpty() == true) {
                proseLines += ""
            }
            continue
        }
        if (inFence) continue
        if (trimmed == "---" || trimmed == "***" || trimmed == "___") {
            if (proseLines.lastOrNull()?.isNotEmpty() == true) {
                proseLines += ""
            }
            continue
        }
        proseLines += trimmed
    }
    var end = proseLines.size - 1
    while (end >= 0 && proseLines[end].isEmpty()) end--
    if (end < 0) return null
    var start = end
    while (start > 0 && proseLines[start - 1].isNotEmpty()) start--
    return proseLines.subList(start, end + 1).joinToString("\n").trim().takeIf { it.isNotEmpty() }
}

private fun stripInlineCodeAndLinkUrlsForQuestionProbe(text: String): String {
    val noLinks = outcomeMdLinkRegex.replace(text) { it.groupValues[1] }
    val sb = StringBuilder(noLinks.length)
    var i = 0
    val len = noLinks.length
    while (i < len) {
        if (noLinks[i] == '`') {
            val end = noLinks.indexOf('`', i + 1)
            if (end > i) {
                sb.append(' ')
                i = end + 1
                continue
            }
        }
        sb.append(noLinks[i])
        i++
    }
    return sb.toString()
}

private fun containsSentenceTerminatingQuestionMark(probe: String): Boolean {
    for (i in probe.indices) {
        if (probe[i] != '?') continue
        val next = probe.getOrNull(i + 1)
        if (next == null || next.isWhitespace() || next == '"' || next == '\'' || next == '”' || next == '’' || next == ')' || next == ']') {
            return true
        }
    }
    return false
}
