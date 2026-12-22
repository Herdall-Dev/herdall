package dev.herdall.shared

import dev.herdall.shared.controller.HerdallController
import dev.herdall.shared.model.ConnectionState
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PairedHostsStoreState
import dev.herdall.shared.relay.AndroidFcmAlertPayload
import dev.herdall.shared.relay.RelayEnvelopeCodec
import dev.herdall.shared.storage.InMemoryHostConfigStorage
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class MultiHostFleetTest {

    private fun makeHost(
        name: String,
        fp: String,
        roomId: String? = null,
        hosts: List<String> = listOf("192.168.1.42"),
        port: Int = 7338,
    ): PairedHostConfig = PairedHostConfig(
        hostName = name,
        hosts = hosts,
        tlsPort = port,
        fingerprintB64Url = fp,
        deviceId = "dev_$name",
        deviceToken = "tok_$name",
        e2eeKeyB64Url = if (roomId != null) "k".repeat(43) else null,
        relayUrl = if (roomId != null) "https://relay.herdall.dev" else null,
        roomId = roomId,
        clientTicket = if (roomId != null) "t.sig" else null,
    )

    @Test
    fun pairedHostEndpointDisplayAndFleetStoreStateWorkForMacAndHeadlessVps() {
        val mac = makeHost(
            name = "Alex's MacBook",
            fp = "A".repeat(43),
            roomId = "room_mac_1",
            hosts = listOf("192.168.1.42"),
            port = 7338,
        )
        val vps = makeHost(
            name = "prod-vps-01",
            fp = "B".repeat(43),
            roomId = "room_vps_2",
            hosts = emptyList(),
            port = 0,
        )

        assertFalse(mac.isRelayOnly)
        assertEquals("192.168.1.42:7338", mac.endpointDisplay)
        assertEquals("room_mac_1", mac.hostId)

        assertTrue(vps.isRelayOnly)
        assertEquals("E2EE Relay only (headless)", vps.endpointDisplay)
        assertEquals("room_vps_2", vps.hostId)

        val storage = InMemoryHostConfigStorage(mac)
        storage.save(vps)
        val fleet = storage.loadFleet()
        assertEquals(2, fleet.hosts.size)
        assertEquals(vps.hostId, fleet.activeHostId)
        assertEquals(vps.hostName, fleet.activeHost?.hostName)

        // Re-saving same fingerprint with new roomId deduplicates cleanly
        val macWithNewRoom = mac.copy(roomId = "room_mac_rotated")
        storage.save(macWithNewRoom)
        val deduped = storage.loadFleet()
        assertEquals(2, deduped.hosts.size)
        assertEquals("room_mac_rotated", deduped.activeHostId)
    }

    @Test
    fun controllerSwitchesAndUnpairsAcrossMultipleHostsCleanly() {
        val mac = makeHost("MacBook", "A".repeat(43), roomId = "room_mac_1")
        val vps = makeHost("prod-vps-01", "B".repeat(43), roomId = "room_vps_2", hosts = emptyList(), port = 0)
        val storage = InMemoryHostConfigStorage()
        storage.saveFleet(PairedHostsStoreState(hosts = listOf(mac, vps), activeHostId = mac.hostId))

        val ctrl = HerdallController(storage = storage)
        try {
            assertEquals(2, ctrl.pairedHosts.value.size)
            assertEquals(mac.hostId, ctrl.activeHostId.value)
            assertEquals("MacBook", ctrl.pairedHost.value?.hostName)

            // Switch via roomId
            assertTrue(ctrl.selectHostByIdOrRoom("room_vps_2"))
            assertEquals(vps.hostId, ctrl.activeHostId.value)
            assertEquals("prod-vps-01", ctrl.pairedHost.value?.hostName)
            assertFalse(ctrl.selectHostByIdOrRoom("room_vps_2")) // already active

            // Unpair dormant Mac -> VPS stays active
            ctrl.unpairHost(mac.hostId)
            assertEquals(1, ctrl.pairedHosts.value.size)
            assertEquals(vps.hostId, ctrl.activeHostId.value)

            // Unpair last remaining host -> Unpaired
            ctrl.unpair()
            assertTrue(ctrl.pairedHosts.value.isEmpty())
            assertNull(ctrl.activeHostId.value)
            assertNull(ctrl.pairedHost.value)
            assertEquals(ConnectionState.Unpaired, ctrl.connectionState.value)
        } finally {
            ctrl.destroy()
        }
    }

    @Test
    fun androidFcmAlertPayloadDeserializesMultiHostFieldsBackwardCompatibly() {
        val withHostJson = """
            {
              "title": "herdall · Approve",
              "body": "Run cargo test",
              "session_key": "claude:sess-1",
              "status": "waiting_input",
              "since_ms": 1795000000000,
              "host_name": "prod-vps-01",
              "room_id": "room_vps_2"
            }
        """.trimIndent()
        val parsed = RelayEnvelopeCodec.fcmJson.decodeFromString<AndroidFcmAlertPayload>(withHostJson)
        assertEquals("prod-vps-01", parsed.hostName)
        assertEquals("room_vps_2", parsed.roomId)

        val legacyJson = """
            {
              "title": "herdall · Approve",
              "body": "Run cargo test",
              "session_key": "claude:sess-1",
              "status": "waiting_input",
              "since_ms": 1795000000000
            }
        """.trimIndent()
        val legacy = Json { ignoreUnknownKeys = true }.decodeFromString<AndroidFcmAlertPayload>(legacyJson)
        assertNull(legacy.hostName)
        assertNull(legacy.roomId)
        assertNotNull(legacy.sessionKey)
    }
}
