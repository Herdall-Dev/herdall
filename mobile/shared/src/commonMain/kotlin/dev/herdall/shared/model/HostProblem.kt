package dev.herdall.shared.model

import dev.herdall.shared.i18n.HerdallSharedStrings
import dev.herdall.shared.net.DeviceRevokedException
import dev.herdall.shared.net.HerdallHttpException
import io.ktor.client.network.sockets.ConnectTimeoutException
import io.ktor.client.network.sockets.SocketTimeoutException
import io.ktor.client.plugins.HttpRequestTimeoutException
import kotlinx.io.IOException

/** What the phone asked for when something went wrong. Decides the general sentence and the next step. */
enum class HostAction {
    ANSWER,
    MORE_TIME,
    REVOKE_RULE,
    NOTE,
    CLEAR_NOTES,
    PAUSE,
    SCREENSHOT,
    PLAN,
    REPLY,
    BRIEF,
    CLEAR_ERROR,
    HISTORY,
    OTHER;

    /** Doing it twice would do it twice, so an unknown result must be checked on the computer first. */
    internal val isSentOnce: Boolean
        get() = this == ANSWER || this == NOTE || this == SCREENSHOT || this == PLAN || this == REPLY
}

/** Why the computer did not do it. [code] is the daemon's word for it (`src/phone_error.rs`). */
enum class HostProblem(val code: String?) {
    NOT_ALLOWED("not_allowed"),
    PHONE_REMOVED("device_removed"),
    REQUEST_ANSWERED("request_answered"),
    REQUEST_EXPIRED("request_expired"),
    AGENT_MOVED_ON("agent_moved_on"),

    /** Not open any more, for a reason nobody knows. Also what older computers say in all these cases. */
    REQUEST_CLOSED("request_closed"),
    REQUEST_CHANGED("request_changed"),
    REQUEST_NOT_EXTENDABLE("request_not_extendable"),
    SESSION_GONE("session_not_found"),
    SESSION_ACTIVE("session_active"),
    AGENT_UNSUPPORTED("agent_unsupported"),
    TOO_MANY_NOTES("too_many_notes"),
    EMPTY_TEXT("empty_text"),
    TEXT_TOO_LONG("text_too_long"),

    /** It begins with a sign that would run it as a command of the agent. */
    TEXT_IS_COMMAND("text_is_command"),

    /** The open session takes no messages from Herdall right now. */
    NOT_LISTENING("not_listening"),

    /** The agent did not take the reply: it was busy, asked something or was stopped. */
    REPLY_REFUSED("reply_refused"),

    /** The reply went out, but nobody confirmed it. */
    REPLY_UNCONFIRMED("reply_unconfirmed"),
    BUSY("too_busy"),
    FOLDER_NOT_ALLOWED("folder_not_allowed"),
    FOLDER_MISSING("folder_missing"),
    START_FAILED("start_failed"),
    IMAGE_TOO_LARGE("image_too_large"),
    IMAGE_UNSUPPORTED("image_unsupported"),
    TRANSFER_FAILED("transfer_failed"),

    /** The computer is off, asleep or in another network. Nothing was sent. */
    UNREACHABLE(null),

    /** It was sent, but no answer came. It may have arrived. */
    NO_REPLY(null),

    /** This Herdall on the computer does not know the request yet. */
    OLD_COMPUTER(null),
    UNKNOWN("failed");
}

/** The computer said no. [code] is null for computers from before there were codes. */
internal class HostRefusedException(val code: String?, message: String) : IllegalStateException(message)

/** Nothing was sent, because there is no way to the computer. */
internal class HostUnreachableException(message: String = "Host unreachable") : IllegalStateException(message)

/** The request was sent, but no answer came. */
internal class HostNoReplyException(message: String) : IllegalStateException(message)

/** The daemon's code first, then a text it is known to say, then the HTTP status. */
internal fun hostProblemOf(error: Throwable, action: HostAction): HostProblem {
    val code = (error as? HostRefusedException)?.code ?: (error as? HerdallHttpException)?.code
    val known = HostProblem.entries.firstOrNull { it.code != null && it.code == code }
    if (known != null && known != HostProblem.UNKNOWN) return known
    return when (error) {
        is DeviceRevokedException -> HostProblem.PHONE_REMOVED
        is HostUnreachableException, is ConnectTimeoutException -> HostProblem.UNREACHABLE
        is HostNoReplyException, is SocketTimeoutException, is HttpRequestTimeoutException -> HostProblem.NO_REPLY
        is HerdallHttpException ->
            problemInText(error.message) ?: problemForStatus(error.statusCode, action) ?: HostProblem.UNKNOWN
        is IOException -> if (brokeOff(error.message)) HostProblem.NO_REPLY else HostProblem.UNREACHABLE
        else -> problemInText(error.message) ?: HostProblem.UNKNOWN
    }
}

/** With [isCloud] no computer is involved, so the text must not send the user to one. */
internal fun hostProblemText(error: Throwable, action: HostAction, isCloud: Boolean = false): String {
    val problem = hostProblemOf(error, action)
    return (if (isCloud) HerdallSharedStrings.cloudProblem(problem) else null)
        ?: HerdallSharedStrings.hostProblem(problem, action)
}

/**
 * "That request is no longer open." for screens that find out by themselves that a request is gone.
 * The same words in both apps.
 */
fun requestNoLongerOpenText(): String =
    HerdallSharedStrings.hostProblem(HostProblem.REQUEST_CLOSED, HostAction.ANSWER)

private fun problemForStatus(status: Int, action: HostAction): HostProblem? = when (status) {
    401 -> HostProblem.PHONE_REMOVED
    403 -> HostProblem.NOT_ALLOWED
    // A missing session says so in its text, except for the brief. Otherwise the address is unknown.
    404 -> if (action == HostAction.BRIEF) HostProblem.SESSION_GONE else HostProblem.OLD_COMPUTER
    405 -> HostProblem.OLD_COMPUTER
    409 -> when (action) {
        HostAction.ANSWER, HostAction.MORE_TIME -> HostProblem.REQUEST_CLOSED
        HostAction.REPLY -> HostProblem.SESSION_ACTIVE
        else -> null
    }
    413 -> when (action) {
        HostAction.SCREENSHOT -> HostProblem.IMAGE_TOO_LARGE
        HostAction.REPLY -> HostProblem.TEXT_TOO_LONG
        else -> null
    }
    422 -> if (action == HostAction.MORE_TIME) HostProblem.REQUEST_NOT_EXTENDABLE else null
    429 -> HostProblem.BUSY
    else -> null
}

/**
 * The connection ended after the request may have gone out. iOS says it in the phone's language, so there
 * only the number counts: -1001 timed out, -1005 connection lost, -1017 half an answer.
 */
private fun brokeOff(text: String?): Boolean {
    val lower = text.orEmpty().lowercase()
    return listOf(
        "timed out", "timeout", "reset", "unexpected end", "closed", "connection abort", "broken pipe",
        "code=-1001", "code=-1005", "code=-1017",
    ).any { it in lower }
}

/** What daemons without codes say, and what every daemon says over the local network. */
private val KNOWN_TEXTS = listOf(
    "not enabled for this device" to HostProblem.NOT_ALLOWED,
    "approvals are disabled" to HostProblem.NOT_ALLOWED,
    "steering is disabled" to HostProblem.NOT_ALLOWED,
    "device_revoked" to HostProblem.PHONE_REMOVED,
    "already resolved or expired" to HostProblem.REQUEST_CLOSED,
    "digest mismatch" to HostProblem.REQUEST_CHANGED,
    "request cannot be extended" to HostProblem.REQUEST_NOT_EXTENDABLE,
    "session not found" to HostProblem.SESSION_GONE,
    "session_not_found" to HostProblem.SESSION_GONE,
    "handoff unavailable (http 404)" to HostProblem.SESSION_GONE,
    "session is currently active" to HostProblem.SESSION_ACTIVE,
    "only supports tier-1" to HostProblem.AGENT_UNSUPPORTED,
    "queued steering notes" to HostProblem.TOO_MANY_NOTES,
    "empty after sanitization" to HostProblem.EMPTY_TEXT,
    "prompt cannot be empty" to HostProblem.EMPTY_TEXT,
    "too many concurrent" to HostProblem.BUSY,
    "too_many_requests" to HostProblem.BUSY,
    "allowed_repo_roots" to HostProblem.FOLDER_NOT_ALLOWED,
    "repository directory does not exist" to HostProblem.FOLDER_MISSING,
    "target path is not a directory" to HostProblem.FOLDER_MISSING,
    "workspace directory" to HostProblem.FOLDER_MISSING,
    "` installed?" to HostProblem.START_FAILED,
    "image exceeds" to HostProblem.IMAGE_TOO_LARGE,
    "byte limit" to HostProblem.IMAGE_TOO_LARGE,
    "invalid total_chunks" to HostProblem.IMAGE_TOO_LARGE,
    "unsupported image format" to HostProblem.IMAGE_UNSUPPORTED,
    "empty image payload" to HostProblem.IMAGE_UNSUPPORTED,
    "empty base64 payload" to HostProblem.IMAGE_UNSUPPORTED,
    "invalid base64 image" to HostProblem.TRANSFER_FAILED,
    "chunk_index out of bounds" to HostProblem.TRANSFER_FAILED,
    "transfer metadata mismatch" to HostProblem.TRANSFER_FAILED,
    "timed out" to HostProblem.NO_REPLY,
    "timeout" to HostProblem.NO_REPLY,
)

private fun problemInText(text: String?): HostProblem? {
    val lower = text?.lowercase() ?: return null
    return KNOWN_TEXTS.firstOrNull { it.first in lower }?.second
}
