package dev.herdall.shared

import dev.herdall.shared.controller.HerdallController
import dev.herdall.shared.model.HealthResponse
import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.LimitAlertMemory
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PairedHostsStoreState
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.isFinishedTurnWorthAnAlert
import dev.herdall.shared.net.DirectProbeResult
import dev.herdall.shared.net.HerdallClient
import dev.herdall.shared.net.SseFrame
import dev.herdall.shared.storage.InMemoryHostConfigStorage
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** What a computer tells about itself: its setting for long turns and its name in limit alerts. */
class ComputerSettingsTest {
    /** As both phone stores read it. */
    private val storeJson = Json { ignoreUnknownKeys = true }

    @Test
    fun oldComputersAnnounceTurnsFromAMinuteOn() {
        val old = storeJson.decodeFromString<HealthResponse>("""{"ok":true,"gate_enabled":true}""").toHostCapabilities()
        assertNull(old.alertHostTag)
        assertEquals(60L, old.announcesTurnsAfterSecs)
        val new = storeJson.decodeFromString<HealthResponse>(
            """{"ok":true,"long_turn_notify_secs":0,"alert_host_tag":"cd3e173db37abb78","history_enabled":true}""",
        ).toHostCapabilities()
        assertEquals(0L, new.announcesTurnsAfterSecs)
        assertTrue(new.historyEnabled)
        assertFalse(old.historyEnabled)
        assertEquals("cd3e173db37abb78", new.alertHostTag)
        val relay = storeJson.decodeFromString<HostCapabilities>("""{"long_turn_notify_secs":300,"alert_host_tag":"cd"}""")
        assertEquals(300L, relay.announcesTurnsAfterSecs)
    }

    @Test
    fun aFinishedTurnFollowsTheSettingOfTheComputer() {
        fun session(status: SessionStatus, ms: Long? = null, watched: Boolean = false, result: String? = "Done.") = SessionSnapshot(
            sessionKey = "claude:1", agent = AgentKind.CLAUDE, projectName = "app", status = status, lastTurnDurationMs = ms,
            watched = watched, lastOutcomePreview = result,
        )
        val before = session(SessionStatus.RUNNING)
        fun worth(now: SessionSnapshot, secs: Long) = isFinishedTurnWorthAnAlert(before, now, secs)
        val minute = session(SessionStatus.IDLE, 60_000L)
        assertTrue(worth(minute, 60L))
        assertFalse(worth(session(SessionStatus.IDLE, 59_999L), 60L))
        assertFalse(worth(minute, 300L))
        assertFalse(worth(minute, 0L))
        assertTrue(worth(session(SessionStatus.IDLE, 5L, watched = true), 0L))
        assertFalse(worth(session(SessionStatus.IDLE, 90_000L, result = null), 60L))
        assertFalse(worth(minute.copy(muted = true), 60L))
        assertFalse(isFinishedTurnWorthAnAlert(minute, minute, 60L))
    }

    @Test
    fun computersStoredByAnOlderAppStillLoadAndLearnTheirTag() = runBlocking {
        val stored = storeJson.decodeFromString<PairedHostsStoreState>(
            """{"hosts":[{"hostName":"studio-mac","hosts":["192.0.2.10"],"tlsPort":7338,"fingerprintB64Url":"${"A".repeat(43)}",
            "deviceId":"d1","deviceToken":"t"},{"hostName":"build-box","hosts":["192.0.2.11"],"tlsPort":7338,
            "fingerprintB64Url":"${"B".repeat(43)}","deviceId":"d2","deviceToken":"t"}],"activeHostId":"${"A".repeat(43)}"}""",
        )
        assertEquals(listOf<String?>(null, null), stored.hosts.map(PairedHostConfig::alertHostTag))
        val storage = InMemoryHostConfigStorage().apply { saveFleet(stored) }
        val connected = CompletableDeferred<Unit>()
        val client = object : HerdallClient() {
            override suspend fun probeHealth(config: PairedHostConfig, host: String, timeoutMs: Long): DirectProbeResult =
                DirectProbeResult.Reachable(host, HostCapabilities(alertHostTag = "cd3e173db37abb78"))

            override suspend fun streamA2ui(
                config: PairedHostConfig, host: String, includeEnded: Boolean, detailSession: String?, lastEventId: String?,
                connectWatchdogMs: Long, onConnected: () -> Unit, onFrame: suspend (SseFrame) -> Unit,
            ) {
                onConnected()
                connected.complete(Unit)
                awaitCancellation()
            }
        }
        val id = "herdall.quota.cd3e173db37abb78.0011223344556677.29967000"
        val controller = HerdallController(storage, client)
        assertNull(controller.hostIdForLimitAlert(id))
        controller.start()
        connected.await()
        // This phone only knows the local network: no room, no name to go by.
        assertEquals("A".repeat(43), controller.hostIdForLimitAlert(id))
        controller.destroy()

        // Still known after a restart, and written in a form the store reads back.
        val saved = storeJson.decodeFromString<PairedHostsStoreState>(storeJson.encodeToString(storage.loadFleet()))
        assertEquals(listOf("cd3e173db37abb78", null), saved.hosts.map(PairedHostConfig::alertHostTag))
        val restarted = HerdallController(InMemoryHostConfigStorage().apply { saveFleet(saved) }, client)
        assertEquals("A".repeat(43), restarted.hostIdForLimitAlert(id))
        assertNull(restarted.hostIdForLimitAlert("herdall.quota..x"))
        restarted.destroy()
    }

    @Test
    fun theSecondComputerOnTheSameAccountStaysQuiet() {
        val minute = 60_000L
        val now = 1_798_020_000_000L
        val reset = now + 200 * minute
        val claude = LimitAlertMemory.limitOf("Claude", "5h")
        assertEquals("claude.5h", claude)
        val memory = LimitAlertMemory()
        assertTrue(memory.rings(claude, reset, now))
        assertFalse(memory.rings(claude, reset + 2 * minute, now + minute))
        assertFalse(memory.rings(claude, reset - 30 * minute, now + 90 * minute))
        assertTrue(memory.rings("claude.7d", reset, now))
        assertTrue(memory.rings("codex.5h", reset, now))
        // The next period rings again, also right after a restart of the app.
        val restarted = LimitAlertMemory(memory.save())
        assertFalse(restarted.rings(claude, reset, now + 100 * minute))
        assertTrue(restarted.rings(claude, reset + 300 * minute, now + 210 * minute))

        // Without a period, half an hour counts as one alert, from the one that rang.
        val unknown = LimitAlertMemory()
        assertTrue(unknown.rings(claude, null, now))
        assertFalse(unknown.rings(claude, null, now + 29 * minute))
        assertTrue(unknown.rings(claude, null, now + 31 * minute))
        assertFalse(unknown.rings(claude, reset, now + 40 * minute))
        assertFalse(unknown.rings(claude, reset, now + 90 * minute))
        // A broken memory is an empty one.
        assertTrue(LimitAlertMemory("{oops").rings(claude, reset, now))
    }
}
