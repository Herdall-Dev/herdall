package dev.herdall.shared

import dev.herdall.shared.controller.HerdallController
import dev.herdall.shared.i18n.HerdallLocale
import dev.herdall.shared.i18n.HerdallLocalization
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.ConnectionState
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.AgentSurface
import dev.herdall.shared.model.HandoffResponse
import dev.herdall.shared.model.HistoryResponse
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PairedHostsStoreState
import dev.herdall.shared.model.SteeringMode
import dev.herdall.shared.net.DeviceRevokedException
import dev.herdall.shared.net.HerdallClient
import dev.herdall.shared.storage.HostConfigStorage
import dev.herdall.shared.storage.InMemoryHostConfigStorage
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** What the apps may call "arrived": only what the computer accepted. */
class DeliveryTest {
    private class FakeClient(var answer: Result<Unit> = Result.success(Unit)) : HerdallClient() {
        val uploads = mutableListOf<String?>()
        val pauses = MutableStateFlow(emptyList<String>())
        var uploadGate: CompletableDeferred<Unit>? = null
        var steeringGate: CompletableDeferred<Unit>? = null
        val briefs = mutableMapOf<AgentKind?, CompletableDeferred<Result<HandoffResponse>>>()

        fun brief(target: AgentKind?) = briefs.getOrPut(target) { CompletableDeferred() }

        override suspend fun fetchHandoff(
            config: PairedHostConfig,
            host: String,
            sessionKey: String?,
            targetAgent: AgentKind?,
        ): Result<HandoffResponse> = brief(targetAgent).await()

        val pages = mutableMapOf<Long?, CompletableDeferred<Result<HistoryResponse>>>()

        fun page(beforeMs: Long?) = pages.getOrPut(beforeMs) { CompletableDeferred() }

        override suspend fun fetchHistory(
            config: PairedHostConfig,
            host: String,
            beforeMs: Long?,
        ): Result<HistoryResponse> = page(beforeMs).await()

        override suspend fun decideGate(
            config: PairedHostConfig,
            host: String,
            gateId: String,
            payloadDigest: String,
            decision: GateDecision,
            reason: String?,
            answers: Map<String, String>?,
            rememberForSession: Boolean,
        ): Result<Unit> = answer

        override suspend fun enqueueSteering(
            config: PairedHostConfig,
            host: String,
            sessionKey: String,
            mode: SteeringMode,
            text: String,
        ): Result<Unit> {
            steeringGate?.await()
            return answer
        }

        override suspend fun replyIdleSession(
            config: PairedHostConfig,
            host: String,
            sessionKey: String,
            text: String,
        ): Result<Unit> {
            steeringGate?.await()
            return answer
        }

        override suspend fun requestSafeBrake(
            config: PairedHostConfig,
            host: String,
            sessionKey: String,
            reason: String?,
        ): Result<Unit> {
            pauses.value += sessionKey
            return answer
        }

        override suspend fun uploadInboxImage(
            config: PairedHostConfig,
            host: String,
            sessionKey: String,
            dataB64: String,
            caption: String?,
        ): Result<Unit> {
            uploads += caption
            uploadGate?.await()
            return answer
        }
    }

    private val host = PairedHostConfig(
        hostName = "studio-mac",
        hosts = listOf("192.0.2.10"),
        tlsPort = 7338,
        fingerprintB64Url = "A".repeat(43),
        deviceId = "dev",
        deviceToken = "tok",
    )

    @BeforeTest
    fun english() = HerdallLocalization.setLocaleOverride(HerdallLocale.EN)

    @AfterTest
    fun resetLocale() = HerdallLocalization.setLocaleOverride(null)

    private fun check(
        client: FakeClient,
        config: PairedHostConfig? = host,
        block: suspend (HerdallController) -> Unit,
    ) = runTest {
        val controller = HerdallController(InMemoryHostConfigStorage(config), client)
        try {
            block(controller)
        } finally {
            controller.destroy()
        }
    }

    private suspend fun <T> StateFlow<T>.until(wanted: (T) -> Boolean): T =
        withContext(Dispatchers.Default) { withTimeout(5_000L) { first(wanted) } }

    private suspend fun HerdallController.allow(gateId: String) {
        decideGate(gateId, "digest", GateDecision.ALLOW)
        gateBusyIds.until { gateId !in it }
    }

    @Test
    fun anAnswerCountsOnlyOnceTheComputerAcceptedIt() {
        val client = FakeClient()
        check(client) { controller ->
            controller.allow("g1")
            assertEquals(setOf("g1"), controller.deliveredGateIds.value)
            assertNull(controller.actionError.value)

            client.answer = Result.failure(IllegalStateException("approval request already resolved or expired"))
            controller.allow("g2")
            assertFalse("g2" in controller.deliveredGateIds.value)
            assertEquals("That request is no longer open.", controller.actionError.value)
            // A later error or a cleared one does not turn it into a success.
            controller.clearError()
            assertFalse("g2" in controller.deliveredGateIds.value)
        }
    }

    @Test
    fun aRemovedPhoneAndAMissingComputerLeaveAnError() {
        check(FakeClient(Result.failure(DeviceRevokedException()))) { controller ->
            controller.allow("g1")
            assertTrue(controller.deliveredGateIds.value.isEmpty())
            assertEquals("This phone was removed on the computer. Pair it again.", controller.actionError.value)
            assertEquals(ConnectionState.Revoked, controller.connectionState.value)

            controller.clearError()
            controller.enqueueSteering("claude:s1", SteeringMode.WHISPER, "note")
            controller.steeringBusy.until { !it }
            assertFalse(controller.messageDelivered.value)
            assertNotNull(controller.actionError.value)
        }
        check(FakeClient(), config = null) { controller ->
            controller.allow("g1")
            assertTrue(controller.deliveredGateIds.value.isEmpty())
            assertEquals("No computer is connected. Pair one first.", controller.actionError.value)
            controller.clearError()
            controller.replyIdleSession("claude:s1", "go on")
            assertFalse(controller.messageDelivered.value)
            assertEquals("No computer is connected. Pair one first.", controller.actionError.value)
        }
    }

    @Test
    fun aFailedNoteOrReplyOffersNoRetryBecauseTheTextIsBackInTheBox() {
        val client = FakeClient(Result.failure(IllegalStateException("timeout")))
        val sends = listOf<(HerdallController) -> Unit>(
            { it.enqueueSteering("claude:s1", SteeringMode.WHISPER, "note") },
            { it.replyIdleSession("claude:s1", "go on") },
        )
        check(client) { controller ->
            for (send in sends) {
                client.answer = Result.failure(IllegalStateException("timeout"))
                send(controller)
                controller.steeringBusy.until { !it }
                assertFalse(controller.messageDelivered.value)
                assertNotNull(controller.actionError.value)
                assertFalse(controller.canRetryActionError.value)

                client.answer = Result.success(Unit)
                send(controller)
                controller.steeringBusy.until { !it }
                assertTrue(controller.messageDelivered.value)
                assertNull(controller.actionError.value)
            }
        }
    }

    @Test
    fun aSecondScreenshotWaitsForTheFirst() {
        val client = FakeClient().apply { uploadGate = CompletableDeferred() }
        check(client) { controller ->
            controller.uploadInboxImage("claude:s1", byteArrayOf(1), "first")
            controller.inboxBusy.until { it }
            controller.uploadInboxImage("claude:s1", byteArrayOf(2), "second")
            client.uploadGate?.complete(Unit)
            withContext(Dispatchers.Default) {
                withTimeout(5_000L) { while (client.uploads.size < 2) kotlinx.coroutines.delay(5L) }
            }
            controller.inboxBusy.until { !it }
            assertEquals(listOf<String?>("first", "second"), client.uploads)
            assertNull(controller.actionError.value)
        }
    }

    @Test
    fun aMessageThatHadToWaitIsNotReportedAsSent() {
        val client = FakeClient().apply { steeringGate = CompletableDeferred() }
        check(client) { controller ->
            assertTrue(controller.enqueueSteering("claude:s1", SteeringMode.WHISPER, "first"))
            assertFalse(controller.enqueueSteering("claude:s1", SteeringMode.WHISPER, "second"))
            assertFalse(controller.replyIdleSession("claude:s1", "third"))
            client.steeringGate?.complete(Unit)
            controller.steeringBusy.until { !it }
            assertTrue(controller.messageDelivered.value)
            assertTrue(controller.replyIdleSession("claude:s1", "third"))
        }
    }

    private fun brief(suggested: AgentKind?, text: String) = Result.success(
        HandoffResponse(
            sessionKey = "claude:s1",
            sourceAgent = AgentKind.CLAUDE,
            recommendedTarget = suggested,
            briefMarkdown = text,
        ),
    )

    @Test
    fun aBriefIsOnlyForTheAgentItNames() {
        val client = FakeClient()
        check(client) { controller ->
            client.brief(null).complete(brief(AgentKind.CODEX, "to Codex"))
            controller.requestHandoff("claude:s1")
            val first = assertNotNull(controller.handoffState.until { it != null })
            assertTrue(first.isBriefFor(AgentKind.CODEX))
            assertFalse(first.isBriefFor(AgentKind.GEMINI))

            // The computer keeps suggesting Codex, also when the brief is for the agent that was picked.
            client.brief(AgentKind.GEMINI).complete(brief(AgentKind.CODEX, "to Gemini"))
            controller.requestHandoff("claude:s1", AgentKind.GEMINI)
            val second = assertNotNull(controller.handoffState.until { it?.briefMarkdown == "to Gemini" })
            assertTrue(second.isBriefFor(AgentKind.GEMINI))
            assertFalse(second.isBriefFor(AgentKind.CODEX))

            // A failed load leaves the old brief, which stays the brief of the old agent.
            client.brief(AgentKind.OPENCODE).complete(Result.failure(IllegalStateException("timeout")))
            controller.requestHandoff("claude:s1", AgentKind.OPENCODE)
            assertEquals("Your computer did not reply. Try again.", controller.handoffError.until { it != null })
            assertFalse(assertNotNull(controller.handoffState.value).isBriefFor(AgentKind.OPENCODE))
        }
        // Nobody can take over, so the brief names nobody and fits everyone.
        assertTrue(brief(null, "for anyone").getOrThrow().isBriefFor(AgentKind.CODEX))
        assertFalse(brief(null, "").getOrThrow().isBriefFor(AgentKind.CODEX))
    }

    @Test
    fun aLateBriefForTheAgentPickedBeforeChangesNothing() {
        val client = FakeClient()
        check(client) { controller ->
            controller.requestHandoff("claude:s1", AgentKind.CODEX)
            controller.requestHandoff("claude:s1", AgentKind.GEMINI)
            client.brief(AgentKind.CODEX).complete(brief(AgentKind.CODEX, "to Codex"))
            withContext(Dispatchers.Default) { kotlinx.coroutines.delay(100L) }
            assertNull(controller.handoffState.value)
            assertTrue(controller.handoffBusy.value)

            client.brief(AgentKind.GEMINI).complete(brief(AgentKind.CODEX, "to Gemini"))
            controller.handoffBusy.until { !it }
            assertEquals("to Gemini", controller.handoffState.value?.briefMarkdown)
        }
    }

    @Test
    fun aLockedKeychainIsNotAPhoneWithoutAComputer() = runTest {
        val saved = PairedHostsStoreState(hosts = listOf(host), activeHostId = host.hostId)
        val storage = object : HostConfigStorage {
            var isLocked = true
            override fun load(): PairedHostConfig? = saved.activeHost
            override fun save(config: PairedHostConfig) = Unit
            override fun clear() = Unit
            override fun loadFleetOrNull(): PairedHostsStoreState? = saved.takeUnless { isLocked }
        }
        val controller = HerdallController(storage, FakeClient())
        try {
            assertTrue(controller.connectionState.value is ConnectionState.Connecting)
            controller.start()
            controller.onAppForeground()
            assertTrue(controller.connectionState.value is ConnectionState.Connecting)
            assertNull(controller.pairedHost.value)

            storage.isLocked = false
            controller.onAppForeground()
            assertEquals(host, controller.pairedHost.value)
            assertEquals(listOf(host), controller.pairedHosts.value)
        } finally {
            controller.destroy()
        }
        val empty = HerdallController(InMemoryHostConfigStorage(), FakeClient())
        assertEquals(ConnectionState.Unpaired, empty.connectionState.value)
        empty.destroy()
    }

    /** A reply can take half a minute until the agent confirms it. */
    @Test
    fun pauseDoesNotWaitForAReplyOnItsWay() {
        val client = FakeClient().apply { steeringGate = CompletableDeferred() }
        check(client) { controller ->
            assertTrue(controller.replyIdleSession("claude:s1", "go on"))
            controller.requestSafeBrake("codex:s2")
            client.pauses.until { it == listOf("codex:s2") }
            assertTrue(controller.steeringBusy.value)
            client.steeringGate!!.complete(Unit)
            controller.steeringBusy.until { !it }
        }
    }

    private fun ended(key: String, at: Long) = SessionSnapshot(
        sessionKey = key,
        agent = AgentKind.CLAUDE,
        surface = AgentSurface.CLI,
        projectName = "demo",
        status = SessionStatus.ENDED,
        lastEventAtMs = at,
    )

    @Test
    fun olderHistoryIsAddedAndAProblemKeepsWhatIsThere() {
        val client = FakeClient()
        check(client) { controller ->
            suspend fun settled() = withContext(Dispatchers.Default) {
                withTimeout(5_000) { controller.historyState.first { !it.isBusy } }
            }
            client.page(null).complete(Result.success(HistoryResponse(listOf(ended("a", 90), ended("b", 80)), true)))
            controller.loadHistory()
            assertEquals(listOf("a", "b"), settled().sessions.map { it.sessionKey })

            client.page(80).complete(Result.failure(IllegalStateException("x")))
            controller.loadOlderHistory()
            val failed = settled()
            assertEquals("Couldn't load the history. Try again.", failed.error)
            assertEquals(listOf("a", "b"), failed.sessions.map { it.sessionKey })
            assertTrue(failed.hasMore)

            client.pages.remove(80)
            client.page(80).complete(Result.success(HistoryResponse(listOf(ended("b", 80), ended("c", 70)))))
            controller.retryHistory()
            val all = settled()
            assertEquals(listOf("a", "b", "c"), all.sessions.map { it.sessionKey })
            assertFalse(all.hasMore)
            assertNull(all.error)
        }
    }

    @Test
    fun aHistorySessionInTheSampleStoryCanBeAnsweredAndHandedOff() = check(FakeClient(), config = null) { controller ->
        controller.enterDemoMode()
        controller.loadHistory()
        val key = controller.historyState.value.sessions.first().sessionKey
        controller.requestHandoff(key)
        assertEquals(key, controller.handoffState.value?.sessionKey)
        controller.replyIdleSession(key, "Go on")
        val answered = withContext(Dispatchers.Default) {
            withTimeout(5_000) { controller.missionState.first { key in it.sessions } }
        }.sessions.getValue(key)
        assertEquals(SessionStatus.RUNNING, answered.status)
        assertFalse(answered.keptOpen)
    }

    @Test
    fun theComputerIsToldThatOldNewsIsUnderstood() {
        assertEquals("include_ended=false&kept_open=true", dev.herdall.shared.net.a2uiStreamQuery(false, null))
        assertEquals(
            "include_ended=false&kept_open=true&detail_session=claude%3A1",
            dev.herdall.shared.net.a2uiStreamQuery(false, "claude:1"),
        )
        assertEquals(
            """{"t":"hello","device_token":"x","include_ended":false,"kept_open":true,"detail_session":null}""",
            dev.herdall.shared.relay.relayHello("x", includeEnded = false, detailSession = null).toString(),
        )
    }
}
