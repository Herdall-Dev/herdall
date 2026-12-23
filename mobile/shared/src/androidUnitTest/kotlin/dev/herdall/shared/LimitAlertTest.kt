package dev.herdall.shared

import dev.herdall.shared.controller.HerdallController
import dev.herdall.shared.crypto.AndroidPlatformCrypto
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PairedHostsStoreState
import dev.herdall.shared.net.HerdallClient
import dev.herdall.shared.storage.InMemoryHostConfigStorage
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/** A low-limit alert says in its identifier which computer it is from, and nowhere else. */
class LimitAlertTest {
    private fun host(name: String, room: String?) = PairedHostConfig(
        hostName = name,
        hosts = listOf("192.0.2.10"),
        tlsPort = 7338,
        fingerprintB64Url = name.padEnd(43, 'A'),
        deviceId = "dev-$name",
        deviceToken = "tok",
        roomId = room,
    )

    @Test
    fun findsTheComputerByTheHashOfItsRoomOrName() {
        val studio = host("studio-mac", "WCkVgpux2Dv2ar9WVJ89h2yDIgkiFSu_5KOt19DCCN0")
        val box = host("build-box", null)
        val storage = InMemoryHostConfigStorage().apply {
            saveFleet(PairedHostsStoreState(hosts = listOf(studio, box), activeHostId = box.hostId))
        }
        val controller = HerdallController(storage, HerdallClient(), crypto = AndroidPlatformCrypto())
        // printf %s <room or name> | shasum -a 256 | cut -c1-16, the same as `short_sha256` in src/apns.rs.
        assertEquals(studio.hostId, controller.hostIdForLimitAlert("herdall.quota.cd3e173db37abb78.0011223344556677"))
        assertEquals(box.hostId, controller.hostIdForLimitAlert("herdall.quota.8ae84a3bb8d6b65c.0011223344556677"))
        assertNull(controller.hostIdForLimitAlert("herdall.quota.0000000000000000.0011223344556677"))
        assertNull(controller.hostIdForLimitAlert("sample.session"))
        controller.destroy()
    }
}
