package dev.herdall.android

import dev.herdall.android.service.isMuted
import dev.herdall.android.service.ringingSessions
import dev.herdall.android.ui.common.canPause
import dev.herdall.android.ui.common.canPreview
import dev.herdall.android.ui.common.cloudPage
import dev.herdall.android.ui.common.forSession
import dev.herdall.android.ui.pairing.isPairingLink
import dev.herdall.android.ui.session.canBeWatched
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.CloudAccess
import dev.herdall.shared.model.CloudOrigin
import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.relay.AndroidFcmAlertPayload
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class CloudSessionTest {
    private val local = SessionSnapshot(
        sessionKey = "local",
        agent = AgentKind.CLAUDE,
        projectName = "shop",
        status = SessionStatus.RUNNING,
    )
    private val remote = local.copy(sessionKey = "remote", cloud = CloudOrigin("https://claude.ai/code/session_1"))
    private val computer = PairedHostConfig(
        hostName = "Studio",
        hosts = emptyList(),
        tlsPort = 0,
        fingerprintB64Url = "f",
        deviceId = "d",
        deviceToken = "t",
    )
    private val cloud = computer.copy(hostName = "Cloud", roomId = "room", cloud = CloudAccess("k", muted = setOf("remote")))

    @Test
    fun aComputerCanDoNothingWithACloudSessionItLists() {
        val computer = HostCapabilities(
            canApprove = true, steeringEnabled = true, canSteer = true, inboxEnabled = true, filePreviewMode = "on",
        )
        assertEquals(computer, computer.forSession(local))
        val left = computer.forSession(remote)
        assertFalse(left.canPause || left.inboxEnabled || left.canPreview || left.canApprove)
        assertTrue(local.canBeWatched)
        assertFalse(remote.canBeWatched)
    }

    @Test
    fun onlyASafeAddressIsOpened() {
        fun page(url: String?) = local.copy(cloud = CloudOrigin(url)).cloudPage
        assertEquals("https://claude.ai/code/session_1", remote.cloudPage)
        assertNull(local.cloudPage)
        assertNull(page(null))
        assertNull(page("http://claude.ai/code/session_1"))
        assertNull(page("intent://claude.ai#Intent;end"))
        assertNull(page("https://claude.ai/code/a b"))
    }

    @Test
    fun bothKindsOfLinksCanBeScanned() {
        assertTrue(isPairingLink("herdall://pair?v=2"))
        assertTrue(isPairingLink("herdall://cloud?v=1"))
        assertFalse(isPairingLink("herdall://session?key=a"))
        assertFalse(isPairingLink("https://herdall.dev/cloud?v=1"))
    }

    @Test
    fun aMutedCloudSessionStaysQuietBeforeItsMachineKnows() {
        fun alert(key: String) =
            AndroidFcmAlertPayload(title = "shop", body = "", sessionKey = key, status = "error", sinceMs = 1L)
        assertTrue(cloud.isMuted(alert("remote")))
        assertFalse(cloud.isMuted(alert("other")))
        assertFalse(computer.isMuted(alert("remote")))
    }

    @Test
    fun aCloudSessionRingsOnceAlsoWhenAComputerListsIt() {
        val sessions = listOf(local, remote).associateBy { it.sessionKey }
        assertEquals(sessions, ringingSessions(sessions, computer, listOf(computer)), "nobody else tells this phone")
        assertEquals(setOf("local"), ringingSessions(sessions, computer, listOf(computer, cloud)).keys)
        assertEquals(sessions, ringingSessions(sessions, cloud, listOf(computer, cloud)))
    }
}
