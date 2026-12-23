package dev.herdall.shared

import dev.herdall.shared.a2ui.AgentFunctionResponseEnvelope
import dev.herdall.shared.i18n.HerdallLocale
import dev.herdall.shared.i18n.HerdallLocalization
import dev.herdall.shared.i18n.HerdallSharedStrings
import dev.herdall.shared.model.HostAction
import dev.herdall.shared.model.HostNoReplyException
import dev.herdall.shared.model.HostProblem
import dev.herdall.shared.model.HostRefusedException
import dev.herdall.shared.model.HostUnreachableException
import dev.herdall.shared.model.diagnosePairingError
import dev.herdall.shared.model.hostProblemOf
import dev.herdall.shared.model.hostProblemText
import dev.herdall.shared.model.requestNoLongerOpenText
import dev.herdall.shared.net.DeviceRevokedException
import dev.herdall.shared.net.HerdallHttpException
import kotlinx.io.IOException
import kotlinx.serialization.json.Json
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** What the computer says in English for programs becomes a sentence in the phone's language. */
class HostProblemTest {
    @AfterTest
    fun resetLocale() = HerdallLocalization.setLocaleOverride(null)

    /** Every text a daemon sends to a phone, with or without a code. */
    private val texts = listOf(
        Triple("remote LAN approval is not enabled for this device", HostAction.ANSWER, HostProblem.NOT_ALLOWED),
        Triple("remote relay approval is not enabled for this device", HostAction.MORE_TIME, HostProblem.NOT_ALLOWED),
        Triple("remote LAN steering is not enabled for this device", HostAction.NOTE, HostProblem.NOT_ALLOWED),
        Triple("remote relay steering is not enabled for this device", HostAction.PAUSE, HostProblem.NOT_ALLOWED),
        Triple("remote Plan-Mode handoff is not enabled for this device", HostAction.PLAN, HostProblem.NOT_ALLOWED),
        Triple("remote idle session reply is not enabled for this device", HostAction.REPLY, HostProblem.NOT_ALLOWED),
        Triple("approval request already resolved or expired", HostAction.ANSWER, HostProblem.REQUEST_CLOSED),
        Triple("approval payload digest mismatch", HostAction.ANSWER, HostProblem.REQUEST_CHANGED),
        Triple("approval request cannot be extended", HostAction.MORE_TIME, HostProblem.REQUEST_NOT_EXTENDABLE),
        Triple("session not found", HostAction.NOTE, HostProblem.SESSION_GONE),
        Triple("session not found: claude:abc", HostAction.OTHER, HostProblem.SESSION_GONE),
        Triple("handoff unavailable (HTTP 404)", HostAction.BRIEF, HostProblem.SESSION_GONE),
        Triple("handoff unavailable (HTTP 500)", HostAction.BRIEF, HostProblem.UNKNOWN),
        Triple("session is currently active; use Steering instead", HostAction.REPLY, HostProblem.SESSION_ACTIVE),
        Triple("idle session reply only supports Tier-1 CLI agents (claude, codex, gemini); got cursor", HostAction.REPLY, HostProblem.AGENT_UNSUPPORTED),
        Triple("remote Plan-Mode handoff only supports Tier-1 CLI agents (claude, codex, gemini); got cline", HostAction.PLAN, HostProblem.AGENT_UNSUPPORTED),
        Triple("session already has maximum 3 queued steering notes", HostAction.NOTE, HostProblem.TOO_MANY_NOTES),
        Triple("steering note is empty after sanitization", HostAction.NOTE, HostProblem.EMPTY_TEXT),
        Triple("reply prompt cannot be empty", HostAction.REPLY, HostProblem.EMPTY_TEXT),
        Triple("too many concurrent Plan-Mode handoffs (max 2 active); wait for an existing handoff to finish", HostAction.PLAN, HostProblem.BUSY),
        Triple("too many concurrent inbox transfers", HostAction.SCREENSHOT, HostProblem.BUSY),
        Triple("repository is not in the Mac Baton Pass 2.0 allowed_repo_roots whitelist", HostAction.PLAN, HostProblem.FOLDER_NOT_ALLOWED),
        Triple("target repository directory does not exist", HostAction.PLAN, HostProblem.FOLDER_MISSING),
        Triple("target path is not a directory", HostAction.PLAN, HostProblem.FOLDER_MISSING),
        Triple("session has no workspace directory", HostAction.REPLY, HostProblem.FOLDER_MISSING),
        Triple("failed to resume claude session (is `claude` installed?): No such file or directory (os error 2)", HostAction.REPLY, HostProblem.START_FAILED),
        Triple("failed to launch codex in Plan Mode (is `codex` installed?): Permission denied", HostAction.PLAN, HostProblem.START_FAILED),
        Triple("image exceeds maximum size of 2097152 bytes", HostAction.SCREENSHOT, HostProblem.IMAGE_TOO_LARGE),
        Triple("assembled image exceeds 2097152 byte limit", HostAction.SCREENSHOT, HostProblem.IMAGE_TOO_LARGE),
        Triple("chunk exceeds 16384 byte limit", HostAction.SCREENSHOT, HostProblem.IMAGE_TOO_LARGE),
        Triple("invalid total_chunks (must be 1..=160)", HostAction.SCREENSHOT, HostProblem.IMAGE_TOO_LARGE),
        Triple("unsupported image format (only PNG, JPEG, and WebP magic bytes are accepted)", HostAction.SCREENSHOT, HostProblem.IMAGE_UNSUPPORTED),
        Triple("empty image payload", HostAction.SCREENSHOT, HostProblem.IMAGE_UNSUPPORTED),
        Triple("invalid base64 image payload", HostAction.SCREENSHOT, HostProblem.TRANSFER_FAILED),
        Triple("chunk_index out of bounds", HostAction.SCREENSHOT, HostProblem.TRANSFER_FAILED),
        Triple("transfer metadata mismatch", HostAction.SCREENSHOT, HostProblem.TRANSFER_FAILED),
        Triple("missing session_key", HostAction.NOTE, HostProblem.UNKNOWN),
        Triple("session_key is required", HostAction.REVOKE_RULE, HostProblem.UNKNOWN),
        Triple("invalid gate decision", HostAction.ANSWER, HostProblem.UNKNOWN),
        Triple("missing target_agent", HostAction.PLAN, HostProblem.UNKNOWN),
        Triple("invalid transfer_id", HostAction.SCREENSHOT, HostProblem.UNKNOWN),
        Triple("unsupported or disallowed action 'watch_turn'", HostAction.OTHER, HostProblem.UNKNOWN),
        Triple("action failed: database is locked", HostAction.CLEAR_ERROR, HostProblem.UNKNOWN),
        Triple("failed to synthesize handoff brief", HostAction.PLAN, HostProblem.UNKNOWN),
        Triple("Relay RPC failed", HostAction.NOTE, HostProblem.UNKNOWN),
    )

    @Test
    fun everyTextOfADaemonBecomesASentenceInBothLanguages() {
        for (locale in HerdallLocale.entries) {
            HerdallLocalization.setLocaleOverride(locale)
            for ((text, action, problem) in texts) {
                val error = HostRefusedException(null, text)
                assertEquals(problem, hostProblemOf(error, action), text)
                val shown = hostProblemText(error, action)
                assertEquals(HerdallSharedStrings.hostProblem(problem, action, locale), shown)
                assertFalse(text in shown, text)
            }
        }
    }

    @Test
    fun theCodeWinsOverTheTextAndTheStatus() {
        for (problem in HostProblem.entries.filter { it.code != null && it != HostProblem.UNKNOWN }) {
            assertEquals(problem, hostProblemOf(HostRefusedException(problem.code, "session not found"), HostAction.ANSWER))
            assertEquals(problem, hostProblemOf(HerdallHttpException(409, "session not found", problem.code), HostAction.ANSWER))
        }
        // A code from a newer computer or a general one says nothing; the text still does.
        for (code in listOf("brand_new", "failed", "bad_request")) {
            assertEquals(HostProblem.SESSION_GONE, hostProblemOf(HostRefusedException(code, "session not found"), HostAction.NOTE))
        }
    }

    @Test
    fun aPlainStatusIsEnough() {
        fun of(status: Int, action: HostAction) = hostProblemOf(HerdallHttpException(status, ""), action)
        assertEquals(HostProblem.NOT_ALLOWED, of(403, HostAction.ANSWER))
        assertEquals(HostProblem.REQUEST_CLOSED, of(409, HostAction.ANSWER))
        assertEquals(HostProblem.SESSION_ACTIVE, of(409, HostAction.REPLY))
        assertEquals(HostProblem.REQUEST_NOT_EXTENDABLE, of(422, HostAction.MORE_TIME))
        assertEquals(HostProblem.BUSY, of(429, HostAction.PLAN))
        assertEquals(HostProblem.OLD_COMPUTER, of(404, HostAction.MORE_TIME))
        assertEquals(HostProblem.OLD_COMPUTER, of(405, HostAction.REVOKE_RULE))
        assertEquals(HostProblem.SESSION_GONE, of(404, HostAction.BRIEF))
        assertEquals(HostProblem.IMAGE_TOO_LARGE, of(413, HostAction.SCREENSHOT))
        assertEquals(HostProblem.UNKNOWN, of(500, HostAction.NOTE))
    }

    /** "Nothing was sent, try again" would deliver a note twice when only the answer got lost. */
    @Test
    fun aLostConnectionIsToldFromNoConnectionInEveryLanguage() {
        fun ios(code: Int, text: String) =
            IOException("Exception in http request: Error Domain=NSURLErrorDomain Code=$code \"$text\" UserInfo={}")
        for (error in listOf(
            ios(-1005, "The network connection was lost."),
            ios(-1005, "Ağ bağlantısı kesildi."),
            ios(-1001, "İstek zaman aşımına uğradı."),
            ios(-1017, "Yanıt ayrıştırılamıyor."),
            IOException("unexpected end of stream on https://192.0.2.10:7338/..."),
            IOException("Software caused connection abort"),
            IOException("Broken pipe"),
            IOException("Connection reset"),
        )) assertEquals(HostProblem.NO_REPLY, hostProblemOf(error, HostAction.NOTE), error.message)
        for (error in listOf(
            ios(-1004, "Sunucuya bağlanılamadı."),
            ios(-1009, "İnternet bağlantısı çevrimdışı görünüyor."),
            IOException("Failed to connect to /192.0.2.10:7338"),
        )) assertEquals(HostProblem.UNREACHABLE, hostProblemOf(error, HostAction.NOTE), error.message)
    }

    @Test
    fun whatMattersStaysDistinct() {
        val errors = listOf(
            HostRefusedException("request_answered", "x"),
            HostRefusedException("request_expired", "x"),
            HostRefusedException("agent_moved_on", "x"),
            HostRefusedException("not_allowed", "x"),
            DeviceRevokedException(),
            HostUnreachableException(),
            HostNoReplyException("Relay approval request timed out"),
            IllegalStateException("something nobody knows"),
        )
        for (locale in HerdallLocale.entries) {
            HerdallLocalization.setLocaleOverride(locale)
            val shown = errors.map { hostProblemText(it, HostAction.ANSWER) }
            assertEquals(shown.size, shown.toSet().size, shown.toString())
            assertTrue(shown.none { "nobody knows" in it })
        }
    }

    @Test
    fun allSentencesArePlain() {
        for (problem in HostProblem.entries) for (action in HostAction.entries) {
            val (en, tr) = HerdallLocale.entries.map { HerdallSharedStrings.hostProblem(problem, action, it) }
            assertTrue(en != tr)
            for (text in listOf(en, tr)) {
                assertTrue(text.endsWith("."), text)
                assertFalse('\u2014' in text || '_' in text, text)
            }
        }
        assertEquals("That request is no longer open.", HerdallSharedStrings.hostProblem(HostProblem.REQUEST_CLOSED, HostAction.ANSWER, HerdallLocale.EN))
        HerdallLocalization.setLocaleOverride(HerdallLocale.TR)
        assertEquals("O istek artık açık değil.", requestNoLongerOpenText())
        // Pairing showed an unknown text as it came.
        assertFalse("xyz" in diagnosePairingError("xyz").guidance)
    }

    @Test
    fun anActionReplyDecodesWithAndWithoutACode() {
        fun decode(extra: String) = Json { ignoreUnknownKeys = true }.decodeFromString<AgentFunctionResponseEnvelope>(
            """{"version":"v1.0","agentFunctionResponse":{"callId":"c","ok":false,"error":"session not found: x"$extra}}""",
        ).agentFunctionResponse.errorCode
        assertNull(decode(""))
        assertEquals("session_not_found", decode(""","errorCode":"session_not_found""""))
    }
}
