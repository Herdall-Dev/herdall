package dev.herdall.shared

import dev.herdall.shared.a2ui.A2uiStore
import dev.herdall.shared.a2ui.AgentFunctionResponseEnvelope
import dev.herdall.shared.cloud.CloudAccessStore
import dev.herdall.shared.cloud.CloudBoard
import dev.herdall.shared.cloud.CloudBoardClient
import dev.herdall.shared.cloud.CloudItemKind
import dev.herdall.shared.cloud.CloudSessions
import dev.herdall.shared.controller.HerdallController
import dev.herdall.shared.crypto.AndroidPlatformCrypto
import dev.herdall.shared.i18n.HerdallLocale
import dev.herdall.shared.i18n.HerdallLocalization
import dev.herdall.shared.model.AnswerCapability
import dev.herdall.shared.model.CloudAccess
import dev.herdall.shared.model.CloudLeave
import dev.herdall.shared.model.ConnectionState
import dev.herdall.shared.model.HostAction
import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.HostNoReplyException
import dev.herdall.shared.model.HostProblem
import dev.herdall.shared.model.HostRefusedException
import dev.herdall.shared.model.MessageBoxKind
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PairedHostsStoreState
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.hostProblemText
import dev.herdall.shared.net.DeviceRevokedException
import dev.herdall.shared.net.DirectProbeResult
import dev.herdall.shared.net.HerdallClient
import dev.herdall.shared.net.PushTokensRequest
import dev.herdall.shared.relay.Base64Url
import dev.herdall.shared.relay.RelaySessionHandle
import dev.herdall.shared.relay.RelayStreamClient
import dev.herdall.shared.storage.InMemoryHostConfigStorage
import io.ktor.client.HttpClient
import io.ktor.client.engine.okhttp.OkHttp
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.Protocol
import okhttp3.Request
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import okio.Buffer

class CloudBoardTest {
    private val crypto = AndroidPlatformCrypto()
    private val board = CloudBoard(crypto, ByteArray(32) { 7 }, "https://relay.herdall.dev")
    private val link = "herdall://cloud?v=1&k=${Base64Url.encode(ByteArray(32) { 7 })}"
    private val host = assertNotNull(CloudBoard.hostFromUri(crypto, link, "Cloud"))
    private val now = 1_800_000_000_000L

    /** The same values as `every_platform_derives_the_same_board` in src/cloud/mod.rs. */
    @Test
    fun derivesTheSameBoardAsTheDaemon() {
        assertEquals("S_88qZywH9AQitSBUHn3pwCKPiQY1507aRm5e5ZhTpA", board.boardId)
        val slot = board.slot(CloudItemKind.SESSION, "claude:abc")
        assertEquals("TxWVn8Rxdzo3qUrTVXQmnTANkIvRRAFM0gkq2lFjFd8", slot)
        val sealed = board.seal(CloudItemKind.SESSION, slot, 42, "{\"v\":1}".encodeToByteArray(), ByteArray(12) { 9 })
        assertEquals("CQkJCQkJCQkJCQkJK7kvdtYvWqf1Mjbv8lH9jU1URaBTPmw", sealed)
        assertEquals("{\"v\":1}", board.open(CloudItemKind.SESSION, slot, 42, sealed)?.decodeToString())
        // The relay cannot pass an old state off as a new one, or a phone as a session.
        assertNull(board.open(CloudItemKind.SESSION, slot, 43, sealed))
        assertNull(board.open(CloudItemKind.DEVICE, slot, 42, sealed))
    }

    @Test
    fun aLinkBecomesAnEntryNextToTheComputers() {
        assertTrue(host.isCloud && host.hasRelay)
        assertEquals(board.roomId, host.hostId)
        assertEquals("cloud_" + host.deviceToken.take(22), host.deviceId)
        assertFalse(link.substringAfter("k=") in host.toString() + host.cloud.toString())
        val other = "&r=" + Base64Url.encode("http://evil.example".encodeToByteArray())
        val bad = listOf(
            "herdall://pair?v=1", "herdall://cloud?v=2&k=abc", link.dropLast(3), link.replace("v=1", "v=2"), link + other,
        )
        for (uri in bad) assertNull(CloudBoard.hostFromUri(crypto, uri, "Cloud"), uri)
    }

    private fun session(key: String, status: String, extra: String = "") =
        """{"v":1,"url":"https://claude.ai/code/session_1","session":{"session_key":"$key","agent":"claude",
        "project_name":"app","status":"$status","last_event_at_ms":$now,"last_outcome_preview":"Done."$extra}}"""

    private fun CloudSessions.write(key: String, plain: String, atMs: Long = now, slotOf: String = key) {
        val slot = board.slot(CloudItemKind.SESSION, slotOf)
        put(slot, atMs, atMs, board.seal(CloudItemKind.SESSION, slot, atMs, plain.encodeToByteArray()))
    }

    private fun listed(sessions: CloudSessions, access: CloudAccess = CloudAccess(""), atMs: Long = now) =
        A2uiStore().apply { applyRawJson(sessions.missionMessage(access, "Cloud", atMs)) }.missionState.value

    @Test
    fun sessionsAreShownWithoutWhatNeedsTheMachine() {
        val sessions = CloudSessions(board)
        val waiting = ""","waiting":{"reason":"permission_prompt","since_ms":$now,"gate":{"gate_id":"g"}},"kept_open":true"""
        sessions.write("claude:a", session("claude:a", "waiting_input", waiting))
        sessions.write("claude:b", session("claude:b", "ended"))
        sessions.write("claude:c", session("claude:c", "running"))
        sessions.write("claude:evil", session("claude:evil", "idle"), slotOf = "claude:x")

        val state = listed(sessions, CloudAccess("", pinned = setOf("claude:b"), muted = setOf("claude:c")))
        assertTrue(state.isInitialLoaded)
        assertEquals(setOf("claude:a", "claude:b", "claude:c"), state.sessions.keys)
        val asks = state.sessions.getValue("claude:a")
        assertNull(asks.waiting?.gate)
        assertFalse("studio-mac" in asks.detailStatusLine("studio-mac", now))
        assertFalse(asks.keptOpen)
        assertEquals("https://claude.ai/code/session_1", asks.cloud?.url)
        assertEquals(AnswerCapability.IN_TERMINAL, asks.answerState(HostCapabilities(), "Cloud", now)?.capability)
        // The pause of the machine is a finished turn for the user, not an end.
        assertEquals(SessionStatus.IDLE, state.sessions.getValue("claude:b").status)
        assertTrue(state.sessions.getValue("claude:b").pinned)
        assertTrue(state.sessions.getValue("claude:c").muted)
        for (s in state.sessions.values) {
            assertEquals(MessageBoxKind.UNAVAILABLE, s.messageBox(HostCapabilities(canSteer = true), "Cloud", now, null).kind)
        }
    }

    @Test
    fun aSilentMachineIsNotAtWorkAndOldSessionsLeave() {
        val sessions = CloudSessions(board)
        sessions.write("claude:a", session("claude:a", "running"))
        assertEquals(SessionStatus.RUNNING, listed(sessions, atMs = now + 60_000).sessions.values.single().status)
        assertEquals(SessionStatus.STALE, listed(sessions, atMs = now + 7 * 60_000).sessions.values.single().status)
        val nextDay = now + 25 * 60 * 60_000L
        assertTrue(listed(sessions, atMs = nextDay).sessions.isEmpty())
        assertEquals(1, listed(sessions, CloudAccess("", pinned = setOf("claude:a")), nextDay).sessions.size)
    }

    /** With the same status and time as the push of the machine, so Android shows one alert for both. */
    @Test
    fun whoeverNeedsTheUserIsAnnounced() {
        val sessions = CloudSessions(board)
        val waiting = ""","waiting":{"reason":"permission_prompt","since_ms":${now - 5}},"digest":{"phase":"waiting_answer","headline":"Asks","detail":"Which one?"}"""
        sessions.write("claude:done", session("claude:done", "idle"))
        sessions.write("claude:quiet", session("claude:quiet", "waiting_input", waiting))
        sessions.write("claude:failed", session("claude:failed", "error", ""","status_changed_at_ms":${now - 3}"""))
        sessions.write("claude:asks", session("claude:asks", "waiting_input", waiting))

        val attention = listed(sessions, CloudAccess("", muted = setOf("claude:quiet"))).attention
        assertEquals(listOf("claude:asks", "claude:failed", "claude:quiet"), attention.map { it.sessionKey })
        assertEquals(listOf(now - 5, now - 3, now - 5), attention.map { it.sinceMs })
        assertEquals(listOf(false, false, true), attention.map { it.muted })
        assertEquals(SessionStatus.WAITING_INPUT, attention.first().status)
        assertEquals("claude", attention.first().agent)
        assertEquals("Which one?", attention.first().detail)
    }

    @Test
    fun aMachineCannotLeadTheUserToAnotherPage() {
        val sessions = CloudSessions(board)
        val pullRequest = ""","pull_request":{"number":12,"url":"https://claude-login.example/"}"""
        sessions.write("claude:a", session("claude:a", "idle", pullRequest))
        val shown = assertNotNull(listed(sessions).sessions.getValue("claude:a").pullRequest)
        assertEquals(12, shown.number)
        assertNull(shown.url)

        // The same addresses as `a_session_can_only_lead_to_the_page_of_its_agent` in src/cloud/mod.rs.
        fun page(agent: String, url: String): String? {
            val plain = session("$agent:p", "idle")
                .replace("\"agent\":\"claude\"", "\"agent\":\"$agent\"")
                .replace("https://claude.ai/code/session_1", url)
            sessions.write("$agent:p", plain)
            return listed(sessions).sessions.getValue("$agent:p").cloud?.url
        }
        val claude = "https://claude.ai/code/session_01AbC"
        val cursor = "https://cursor.com/agents/bc-01ab-CD"
        assertEquals(claude, page("claude", claude))
        assertEquals(cursor, page("grok", cursor))
        val devin = "https://app.devin.ai/sessions/01abCD"
        assertEquals(devin, page("devin", devin))
        assertNull(page("grok", claude))
        assertNull(page("claude", cursor))
        assertNull(page("codex", claude))
        val bad = listOf(
            "http://claude.ai/code/session_1", "https://claude.ai.evil.example/code/x", "https://claude.ai/code/../login",
            "https://claude.ai/code/x?next=y", "https://evil.example", "https://cursor.com/agents/",
            "https://cursor.com/agents/bc-1/../../login", "https://cursor.com.evil.example/agents/bc-1",
            "https://app.devin.ai/settings",
        )
        for (url in bad) for (agent in listOf("claude", "grok", "devin")) assertNull(page(agent, url), url)
    }

    private class Marks(var access: CloudAccess, var kept: Boolean = true) : CloudAccessStore {
        override fun isKept() = kept
        override fun read() = access
        override fun write(change: (CloudAccess) -> CloudAccess) {
            access = change(access)
        }
    }

    /** Answers like the relay does, for every board. */
    private class FakeRelay {
        class Seen(val method: String, val url: String, val body: JsonObject?, val authorization: String?) {
            val slot = url.substringAfterLast('/')
            val boardId = url.substringAfter("/v1/cloud/").substringBefore('/')
        }

        val seen = CopyOnWriteArrayList<Seen>()

        /** The number of each entry, by its address. */
        val devices = ConcurrentHashMap<String, Long>()

        @Volatile var status = 200

        @Volatile var isOffline = false

        /** Runs before the relay takes a request. */
        @Volatile var before: (Seen) -> Unit = {}

        fun client(): HttpClient = HttpClient(OkHttp) {
            engine { addInterceptor { chain -> answer(chain.request()) } }
        }

        private fun answer(request: Request): Response {
            val text = request.body?.let { body -> Buffer().also(body::writeTo).readUtf8() }?.takeIf { it.isNotEmpty() }
            val one = Seen(
                request.method, request.url.toString(), text?.let { Json.parseToJsonElement(it).jsonObject },
                request.header("Authorization"),
            )
            before(one)
            seen += one
            if (isOffline) throw IOException("offline")
            val body = if (status != 200) """{"ok":false}""" else take(one)
            return Response.Builder().request(request).protocol(Protocol.HTTP_1_1).code(status).message("x")
                .body(body.toResponseBody("application/json".toMediaType())).build()
        }

        private fun take(one: Seen): String {
            when (one.method) {
                "POST" -> return """{"ok":true,"handle":"hch1.c2VhbGVk"}"""
                "DELETE" -> devices.remove(one.url)
                "PUT" -> {
                    val seq = one.body!!.getValue("seq").jsonPrimitive.long
                    devices[one.url]?.let { if (it >= seq) return """{"ok":true,"stale":true,"rev":1,"seq":$it}""" }
                    devices[one.url] = seq
                }
            }
            return """{"ok":true}"""
        }
    }

    private fun client(relay: FakeRelay, nowMs: () -> Long = { now }) =
        CloudBoardClient(crypto, nowMs = nowMs) { relay.client() }

    private suspend fun until(done: () -> Boolean) = withTimeout(5_000) { while (!done()) delay(10) }

    private fun opened(request: FakeRelay.Seen): JsonObject {
        val body = request.body!!
        val plain = board.open(
            CloudItemKind.DEVICE, request.slot, body.getValue("seq").jsonPrimitive.long,
            body.getValue("e").jsonPrimitive.content,
        )
        return Json.parseToJsonElement(plain!!.decodeToString()).jsonObject
    }

    @Test
    fun theMachinesLearnWhereToSendAlertsAndWhatIsMuted() = runBlocking {
        val relay = FakeRelay()
        val marks = Marks(host.cloud!!)
        val client = client(relay)
        val handle = client.handle(host, marks)
        val tokens = PushTokensRequest(fcmToken = "fcm-secret", liveActivityToken = "live", pushToStartToken = "p")
        assertTrue(client.needsAlerts(marks.access, tokens))
        assertTrue(handle.sendPushTokens(tokens).isSuccess)
        assertFalse(client.needsAlerts(marks.access, tokens))
        assertTrue(client.needsAlerts(marks.access, tokens.copy(fcmToken = "another")))
        assertTrue(handle.sendAction(null, "mute_session", "claude:a").isSuccess)
        assertTrue(handle.sendAction(null, "pin_session", "claude:a").isSuccess)
        assertTrue(handle.sendSessionReply("claude:a", "hi").isFailure)

        assertEquals(listOf("POST", "PUT", "PUT"), relay.seen.map { it.method })
        assertTrue(relay.seen.all { it.authorization!!.startsWith("Bearer ") })
        assertEquals(listOf(host.deviceToken, host.deviceToken), relay.seen.take(2).map { it.slot })
        assertEquals("""{"platform":"android","token":"fcm-secret"}""", relay.seen[0].body.toString())
        // Every machine can open this entry, so the token itself is not in it.
        val phone = mapOf("platform" to "android", "e2ee_key" to host.e2eeKeyB64Url, "alert_handle" to "hch1.c2VhbGVk")
        assertEquals(phone, opened(relay.seen[1]).mapValues { it.value.jsonPrimitive.content })
        val muted = opened(relay.seen[2]).getValue("muted").jsonArray
        assertEquals("claude:a", muted.single().jsonPrimitive.content)
        assertEquals(setOf("claude:a"), marks.access.pinned)
    }

    @Test
    fun anIPhoneNamesTheServerOfItsToken() = runBlocking {
        val relay = FakeRelay()
        val handle = client(relay).handle(host, Marks(host.cloud!!))
        assertTrue(handle.sendPushTokens(PushTokensRequest(apnsEnv = "production", alertToken = "ab")).isSuccess)
        assertTrue(handle.sendPushTokens(PushTokensRequest(apnsEnv = "sandbox", alertToken = "ab")).isSuccess)
        val asked = relay.seen.filter { it.method == "POST" }.map { it.body.toString() }
        assertEquals("""{"platform":"ios","apns_env":"production","token":"ab"}""", asked[0])
        assertEquals("""{"platform":"ios","apns_env":"sandbox","token":"ab"}""", asked[1])
        // Without a handle there is nothing to tell the machines.
        relay.status = 503
        assertTrue(handle.sendPushTokens(PushTokensRequest(alertToken = "ab")).isFailure)
        assertEquals("POST", relay.seen.last().method)
    }

    @Test
    fun aClockThatWasSetBackDoesNotKeepAnOldEntry() = runBlocking {
        val relay = FakeRelay()
        val marks = Marks(host.cloud!!)
        var clock = now + 3_600_000
        val handle = client(relay) { clock }.handle(host, marks)
        assertTrue(handle.sendAction(null, "mute_session", "claude:a").isSuccess)
        clock = now
        assertTrue(handle.sendAction(null, "unmute_session", "claude:a").isSuccess)
        assertEquals(now + 3_600_001, relay.devices.values.single())
        assertTrue(opened(relay.seen.last()).getValue("muted").jsonArray.isEmpty())
    }

    @Test
    fun aRegistrationOnItsWayDoesNotPutThePhoneBack() = runBlocking {
        val relay = FakeRelay()
        val marks = Marks(host.cloud!!)
        val client = client(relay)
        val handle = client.handle(host, marks)
        val isWriting = CompletableDeferred<Unit>()
        val arrives = CountDownLatch(1)
        relay.before = {
            if (it.method == "PUT") {
                isWriting.complete(Unit)
                arrives.await(5, TimeUnit.SECONDS)
            }
        }
        val write = launch(Dispatchers.Default) { handle.sendPushTokens(PushTokensRequest(alertToken = "ab")) }
        isWriting.await()
        marks.kept = false
        val leave = async(Dispatchers.Default) { client.leave(leaveOf(host)) }
        delay(100)
        assertFalse(relay.seen.any { it.method == "DELETE" })
        arrives.countDown()
        assertTrue(leave.await())
        write.join()
        assertTrue(relay.devices.isEmpty())
        // One that comes later finds the board removed.
        val asked = relay.seen.size
        assertTrue(handle.sendPushTokens(PushTokensRequest(alertToken = "ab")).isSuccess)
        assertEquals(asked, relay.seen.size)
    }

    private fun leaveOf(host: PairedHostConfig) =
        CloudLeave(host.cloud!!.key, host.relayUrl!!, host.deviceToken, System.currentTimeMillis())

    private val computer = PairedHostConfig(
        hostName = "Studio", hosts = listOf("192.0.2.1"), tlsPort = 7338, fingerprintB64Url = "f", deviceId = "d",
        deviceToken = "t",
    )

    /** A computer that is never there, except for the answer to an action. */
    private open class AwayComputer : HerdallClient() {
        override suspend fun probeHealth(config: PairedHostConfig, host: String, timeoutMs: Long): DirectProbeResult =
            DirectProbeResult.Unreachable("away")
    }

    private fun stored(vararg hosts: PairedHostConfig, active: PairedHostConfig = hosts.first()) =
        InMemoryHostConfigStorage().apply { saveFleet(PairedHostsStoreState(hosts.toList(), active.hostId)) }

    private fun controller(
        storage: InMemoryHostConfigStorage,
        cloud: CloudBoardClient,
        computers: HerdallClient = AwayComputer(),
        relay: RelayStreamClient? = null,
    ) = HerdallController(storage, computers, A2uiStore(), crypto, relay, cloud)

    @Test
    fun aRemovedBoardIsLeftAlsoAfterARestart() = runBlocking {
        val relay = FakeRelay().apply { isOffline = true }
        val storage = stored(host)
        val first = controller(storage, client(relay))
        first.unpairHost(host.hostId)
        assertTrue(first.pairedHosts.value.isEmpty())
        until { relay.seen.any { it.method == "DELETE" } }
        first.destroy()

        val json = Json { ignoreUnknownKeys = true }
        val saved = json.encodeToString(PairedHostsStoreState.serializer(), storage.loadFleet())
        val read = json.decodeFromString(PairedHostsStoreState.serializer(), saved)
        assertEquals(host.deviceToken, read.cloudLeaves.single().slot)
        assertFalse(host.cloud!!.key in read.toString())
        val restored = InMemoryHostConfigStorage().apply { saveFleet(read) }
        relay.isOffline = false
        relay.seen.clear()
        val second = controller(restored, client(relay))
        assertEquals(ConnectionState.Unpaired, second.connectionState.value)
        assertTrue(second.pairedHosts.value.isEmpty())
        second.start()
        until { restored.loadFleet().cloudLeaves.isEmpty() }
        assertEquals(listOf("DELETE", "DELETE"), relay.seen.map { it.method })
        assertEquals(host.deviceToken, relay.seen.first().slot)
        second.destroy()
    }

    @Test
    fun whatAnOlderAppStoredStillLoads() {
        val json = Json { ignoreUnknownKeys = true }
        val old = """{"hosts":[{"hostName":"Cloud","hosts":[],"tlsPort":0,"fingerprintB64Url":"","deviceId":"c",
            "deviceToken":"s","roomId":"r","cloud":{"key":"k","muted":["a"]}}],"activeHostId":"r"}"""
        val fleet = json.decodeFromString(PairedHostsStoreState.serializer(), old)
        assertEquals(setOf("a"), fleet.activeHost?.cloud?.muted)
        assertNull(fleet.activeHost?.cloud?.alertsFor)
        assertTrue(fleet.cloudLeaves.isEmpty())
    }

    @Test
    fun aReplacedLinkIsOnlyLeft() = runBlocking {
        val relay = FakeRelay()
        val storage = stored(host)
        val ctrl = controller(storage, client(relay), relay = RelayStreamClient(crypto) { relay.client() })
        ctrl.registerPushTokens(apnsEnv = "production", alertToken = "ab")
        val other = "herdall://cloud?v=1&k=${Base64Url.encode(ByteArray(32) { 8 })}"
        assertTrue(ctrl.pairWithUri(other, "Phone", "ios").isSuccess)
        until { storage.loadFleet().cloudLeaves.isEmpty() && relay.seen.count { it.method == "DELETE" } == 2 }
        delay(100)
        val old = relay.seen.filter { it.boardId == board.boardId }
        assertEquals(listOf("DELETE", "DELETE"), old.map { it.method })
        assertTrue(ctrl.pairedHosts.value.single().hostId != host.hostId)
        ctrl.destroy()
    }

    /** A grant would let a machine alert this phone also after the link was turned off. */
    @Test
    fun aBoardGetsAHandleAndNoGrant() = runBlocking {
        val relay = FakeRelay()
        val storage = stored(computer, host)
        val ctrl = controller(storage, client(relay), relay = RelayStreamClient(crypto) { relay.client() })
        ctrl.registerPushTokens(apnsEnv = "production", alertToken = "ab")
        until { storage.loadFleet().hosts.last().cloud?.alertsFor != null }
        assertEquals(listOf("POST", "PUT"), relay.seen.map { it.method })
        assertTrue(relay.seen.all { it.boardId == board.boardId })
        // Known by now, so opening the app again asks for nothing.
        ctrl.onAppForeground()
        delay(200)
        assertEquals(2, relay.seen.size)
        ctrl.destroy()
    }

    @Test
    fun aLateRefusalOnlyConcernsWhoeverRefused() = runBlocking {
        val answer = CompletableDeferred<Unit>()
        val asked = CompletableDeferred<Unit>()
        val computers = object : AwayComputer() {
            override suspend fun sendAction(
                config: PairedHostConfig, host: String, surfaceId: String, function: String, sessionKey: String,
            ): Result<AgentFunctionResponseEnvelope> {
                asked.complete(Unit)
                answer.await()
                return Result.failure(DeviceRevokedException())
            }
        }
        val storage = stored(computer, host)
        val ctrl = controller(storage, client(FakeRelay()), computers)
        ctrl.pinSession("claude:a", true)
        asked.await()
        ctrl.switchHost(host.hostId)
        answer.complete(Unit)
        delay(200)
        assertEquals(listOf(computer.hostId, host.hostId), ctrl.pairedHosts.value.map { it.hostId })
        assertEquals(host.hostId, ctrl.activeHostId.value)
        assertNull(ctrl.actionError.value)
        ctrl.destroy()
    }

    @Test
    fun aClosedBoardLeavesTheComputerThatIsOpenAlone() = runBlocking {
        val relay = FakeRelay().apply { status = 410 }
        val ctrl = controller(stored(computer, host), client(relay), relay = RelayStreamClient(crypto) { relay.client() })
        assertFalse(ctrl.muteSessionBackground("claude:a", true, host.hostId))
        assertEquals(listOf(computer.hostId), ctrl.pairedHosts.value.map { it.hostId })
        assertFalse(ctrl.connectionState.value is ConnectionState.Revoked)
        ctrl.destroy()
    }

    @Test
    fun aFailureInTheCloudDoesNotBlameTheComputer() = runBlocking {
        try {
            for ((locale, computerWord) in listOf(HerdallLocale.EN to "computer", HerdallLocale.TR to "ilgisayar")) {
                HerdallLocalization.setLocaleOverride(locale)
                val cloud = controller(stored(host), client(FakeRelay()))
                cloud.muteSession("claude:a", true)
                until { cloud.actionError.value != null }
                assertFalse(computerWord in cloud.actionError.value!!, cloud.actionError.value)
                cloud.destroy()
                for (error in listOf(HostNoReplyException("x"), HostRefusedException(HostProblem.BUSY.code, "x"))) {
                    assertFalse(computerWord in hostProblemText(error, HostAction.OTHER, isCloud = true))
                    assertTrue(computerWord in hostProblemText(error, HostAction.OTHER))
                }
            }
        } finally {
            HerdallLocalization.setLocaleOverride(null)
        }
    }

    @Test
    fun aLinkThatWasTurnedOffElsewhereDisappears() = runBlocking {
        assertTrue(client(FakeRelay().apply { status = 410 }).open(link).isFailure)
        val cloud = object : CloudBoardClient(crypto) {
            override suspend fun stream(
                config: PairedHostConfig,
                store: CloudAccessStore,
                getDetailSession: () -> String?,
                onSessionReady: (RelaySessionHandle) -> Unit,
                onA2uiRawJson: (String) -> Unit,
            ) = throw DeviceRevokedException()

            override suspend fun leave(place: CloudLeave) = true
        }
        val storage = InMemoryHostConfigStorage(host)
        val ctrl = HerdallController(storage, HerdallClient(), A2uiStore(), crypto, null, cloud)
        ctrl.start()
        until { ctrl.pairedHosts.value.isEmpty() && ctrl.actionError.value != null }
        assertTrue(storage.loadFleet().hosts.isEmpty())
        ctrl.destroy()
    }

    @Test
    fun theAppShowsAndMarksCloudSessions() = runBlocking {
        val sessions = CloudSessions(board).apply { write("claude:a", session("claude:a", "idle")) }
        val cloud = object : CloudBoardClient(crypto) {
            override suspend fun stream(
                config: PairedHostConfig,
                store: CloudAccessStore,
                getDetailSession: () -> String?,
                onSessionReady: (RelaySessionHandle) -> Unit,
                onA2uiRawJson: (String) -> Unit,
            ) {
                fun show() {
                    onA2uiRawJson(sessions.missionMessage(store.read(), config.hostName, now))
                    getDetailSession()?.let { sessions.detailMessage(it, store.read(), now) }?.let(onA2uiRawJson)
                }
                onSessionReady(handle(config, store) { show() })
                show()
                awaitCancellation()
            }
        }
        val storage = InMemoryHostConfigStorage(host)
        val ctrl = HerdallController(storage, HerdallClient(), A2uiStore(), crypto, null, cloud)
        ctrl.start()
        until { "claude:a" in ctrl.missionState.value.sessions }
        ctrl.openSessionDetail("claude:a")
        until { ctrl.detailState.value?.session?.sessionKey == "claude:a" }
        ctrl.pinSession("claude:a", true)
        until { ctrl.missionState.value.sessions.getValue("claude:a").pinned }
        assertEquals(setOf("claude:a"), storage.loadFleet().hosts.single().cloud?.pinned)
        ctrl.destroy()
    }
}
