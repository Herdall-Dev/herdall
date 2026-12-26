package dev.herdall.shared

import dev.herdall.shared.model.FilePreviewRequest
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.HostAction
import dev.herdall.shared.model.HostProblem
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.hostProblemOf
import dev.herdall.shared.net.HerdallClient
import io.ktor.client.HttpClient
import io.ktor.client.engine.okhttp.OkHttp
import kotlinx.coroutines.runBlocking
import okhttp3.Interceptor
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.Protocol
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import okio.Buffer
import java.io.File
import java.io.IOException
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** The local network as the phone sees it, without a computer. */
class LanWireTest {
    private val host = PairedHostConfig("studio-mac", listOf("192.0.2.10"), 7338, "A".repeat(43), "dev", "tok")
    private val bodies = mutableListOf<String>()

    private fun client(answer: Interceptor) = HerdallClient(
        clientFactory = { _, _, _ -> HttpClient(OkHttp) { engine { addInterceptor(answer) } } },
    )

    private fun reply(status: Int, body: String, header: Pair<String, String>? = null) = client { chain ->
        bodies += Buffer().also { chain.request().body?.writeTo(it) }.readUtf8()
        Response.Builder().request(chain.request()).protocol(Protocol.HTTP_1_1).code(status).message("x")
            .apply { header?.let { header(it.first, it.second) } }
            .body(body.toResponseBody("application/json".toMediaType())).build()
    }

    @Test
    fun aRefusedAnswerSaysWhy() = runBlocking {
        val text = "approval request already resolved or expired"
        suspend fun problem(client: HerdallClient) = hostProblemOf(
            client.decideGate(host, "192.0.2.10", "g", "d", GateDecision.ALLOW).exceptionOrNull()!!, HostAction.ANSWER,
        )
        assertEquals(HostProblem.REQUEST_EXPIRED, problem(reply(409, text, "x-herdall-error-code" to "request_expired")))
        assertEquals(HostProblem.REQUEST_CLOSED, problem(reply(409, text)))
        assertEquals(HostProblem.NOT_ALLOWED, problem(reply(403, "")))
        assertEquals(HostProblem.UNREACHABLE, problem(client { throw IOException("Failed to connect to /192.0.2.10:7338") }))
        assertEquals(HostProblem.NO_REPLY, problem(client { throw java.net.SocketTimeoutException("timeout") }))
        val old = reply(404, "").extendGate(host, "192.0.2.10", "g", "d").exceptionOrNull()!!
        assertEquals(HostProblem.OLD_COMPUTER, hostProblemOf(old, HostAction.MORE_TIME))
    }

    @Test
    fun aRefusedReplySaysWhy() = runBlocking {
        suspend fun problem(client: HerdallClient) = hostProblemOf(
            client.replyIdleSession(host, "192.0.2.10", "claude:1", "go on").exceptionOrNull()!!, HostAction.REPLY,
        )
        for ((code, wanted) in listOf(
            "text_too_long" to HostProblem.TEXT_TOO_LONG,
            "text_is_command" to HostProblem.TEXT_IS_COMMAND,
            "not_listening" to HostProblem.NOT_LISTENING,
            "reply_refused" to HostProblem.REPLY_REFUSED,
            "reply_unconfirmed" to HostProblem.REPLY_UNCONFIRMED,
        )) assertEquals(wanted, problem(reply(409, "for programs", "x-herdall-error-code" to code)))
        assertEquals(HostProblem.TEXT_TOO_LONG, problem(reply(413, "length limit exceeded")))
        // An older computer sends no code.
        assertEquals(HostProblem.SESSION_ACTIVE, problem(reply(409, "session is currently active; use Steering instead")))
    }

    /** The computer waits up to 25 s for the agent before it answers. */
    @Test
    fun aReplyWaitsLongEnoughForTheAgent() = runBlocking {
        val waits = mutableListOf<Long?>()
        HerdallClient(
            clientFactory = { _, _, readTimeoutMs ->
                waits += readTimeoutMs
                HttpClient(OkHttp) { engine { addInterceptor(Interceptor { throw IOException("Failed to connect") }) } }
            },
        ).replyIdleSession(host, "192.0.2.10", "claude:1", "go on")
        assertTrue(waits.single()!! >= 30_000L)
    }

    @Test
    fun anImagePartIsAskedForAndRead() = runBlocking {
        val client = reply(
            200,
            """{"ok":true,"path":"a.png","image":{"media_type":"image/png","total_bytes":4,"tag":"ab","offset":0,"data":"AAAAAA=="}}""",
        )
        val part = client.fetchFilePreviewPart(host, "192.0.2.10", "claude:1", FilePreviewRequest("a.png", acceptImages = true)).getOrThrow()
        assertEquals(4L, part.image?.totalBytes)
        client.fetchFilePreview(host, "192.0.2.10", "claude:1", "a.png").getOrThrow()
        assertEquals(listOf("""{"path":"a.png","mode":"auto","accept_images":true}""", """{"path":"a.png","mode":"auto"}"""), bodies)
    }

    /** Both ends of the list of codes; a new one in the daemon needs a sentence here. */
    @Test
    fun everyCodeOfTheDaemonIsKnown() {
        val source = generateSequence(File("").absoluteFile) { it.parentFile }.map { File(it, "src/phone_error.rs") }.first { it.isFile }
        val codes = Regex("""pub const \w+: &str = "(\w+)";""").findAll(source.readText()).map { it.groupValues[1] }.toSet()
        assertTrue(codes.size > 15)
        // The general sentence of the action is the right one for a request the computer did not understand.
        assertEquals(codes - "bad_request", HostProblem.entries.mapNotNull { it.code }.toSet())
    }
}
