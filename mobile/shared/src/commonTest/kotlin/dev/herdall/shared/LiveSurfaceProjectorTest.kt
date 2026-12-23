package dev.herdall.shared

import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.i18n.HerdallLocale
import dev.herdall.shared.i18n.HerdallLocalization
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.GatePromptKind
import dev.herdall.shared.model.InboxSection
import dev.herdall.shared.model.LiveSurfacePhase
import dev.herdall.shared.model.LiveSurfaceProjector
import dev.herdall.shared.model.LiveSurfaceSnapshot
import dev.herdall.shared.model.PendingGateInfo
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.WaitReason
import dev.herdall.shared.model.WaitingState
import dev.herdall.shared.model.parseSessionDeepLink
import dev.herdall.shared.model.parseSessionDeepLinkKey
import dev.herdall.shared.model.percentEncodeQueryValue
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class LiveSurfaceProjectorTest {
    private val now = 1_700_000_600_000L

    @BeforeTest
    fun pinEnglishLocale() {
        HerdallLocalization.setLocaleOverride(HerdallLocale.EN)
    }

    @AfterTest
    fun resetLocale() {
        HerdallLocalization.setLocaleOverride(null)
    }

    private fun session(
        key: String,
        status: SessionStatus,
        muted: Boolean = false,
        waiting: WaitingState? = null,
        error: String? = null,
        outcome: String? = null,
    ) = SessionSnapshot(
        sessionKey = key,
        agent = AgentKind.CLAUDE,
        projectName = "shop-api",
        agentTitle = "Task $key",
        status = status,
        muted = muted,
        startedAtMs = now - 60_000L,
        lastEventAtMs = now - 5_000L,
        waiting = waiting,
        lastError = error,
        lastOutcomePreview = outcome,
    )

    private fun editRequest(gateId: String, expiresAtMs: Long = now + 47_000L) = WaitingState(
        reason = WaitReason.PERMISSION,
        sinceMs = now - 13_000L,
        gate = PendingGateInfo(
            gateId = gateId,
            toolName = "Edit",
            kind = GatePromptKind.FILE_EDIT,
            targetPath = "src/login.ts",
            expiresAtMs = expiresAtMs,
            payloadDigest = "digest-$gateId",
            remoteAllowed = true,
        ),
    )

    private fun project(
        vararg sessions: SessionSnapshot,
        last: String? = null,
        hostId: String? = null,
        canAnswer: Boolean = true,
    ): LiveSurfaceSnapshot? = LiveSurfaceProjector.project(
        mission = MissionControlUiState(
            sessions = sessions.associateBy { it.sessionKey },
            order = sessions.map { it.sessionKey },
            isInitialLoaded = true,
        ),
        hostName = "studio-mac",
        nowMs = now,
        lastActiveSessionKey = last,
        hostId = hostId,
        canAnswer = canAnswer,
    )

    @Test
    fun whatNeedsYouComesFirstThenFailedThenWorking() {
        val working = session("c:work", SessionStatus.RUNNING)
        val failed = session("c:fail", SessionStatus.ERROR, error = "The build failed")
        val waiting = session("c:wait", SessionStatus.WAITING_INPUT, waiting = editRequest("g1"))

        val all = assertNotNull(project(working, failed, waiting))
        assertEquals(LiveSurfacePhase.WAITING, all.phase)
        assertEquals(listOf(1, 1, 1), listOf(all.needsYou, all.failed, all.working))
        assertEquals(
            listOf(InboxSection.NEEDS_YOU, InboxSection.FAILED, InboxSection.WORKING),
            all.items.map { it.section },
        )
        assertEquals("c:wait", all.first.sessionKey)

        assertEquals(LiveSurfacePhase.ERROR, project(working, failed)?.phase)
        assertEquals(LiveSurfacePhase.RUNNING, project(working)?.phase)
    }

    @Test
    fun usesTheWordsOfTheList() {
        val waiting = session("c:wait", SessionStatus.WAITING_INPUT, waiting = editRequest("g1"))
        val item = assertNotNull(project(waiting)).first
        assertEquals(waiting.displayTitle, item.title)
        assertEquals(waiting.inboxLine, item.line)
        assertTrue(item.line.contains("login.ts"))
    }

    @Test
    fun carriesTheRequestSoItCanGoBackToTheComputer() {
        val waiting = session("c:wait", SessionStatus.WAITING_INPUT, waiting = editRequest("g1"))
        val snapshot = assertNotNull(project(waiting, hostId = "room-42"))
        assertEquals("room-42", snapshot.hostId)
        assertEquals("g1", snapshot.first.gateId)
        assertEquals("digest-g1", snapshot.first.payloadDigest)
        assertEquals(now + 47_000L, snapshot.first.expiresAtMs)
        val target = assertNotNull(parseSessionDeepLink(snapshot.first.deepLinkUri))
        assertEquals("c:wait", target.sessionKey)
        assertEquals("room-42", target.hostId)
        assertEquals("g1", target.gateId)
    }

    @Test
    fun aRequestThisPhoneCannotHandBackCarriesNoAction() {
        val open = session("c:wait", SessionStatus.WAITING_INPUT, waiting = editRequest("g1"))
        val expired = session("c:wait", SessionStatus.WAITING_INPUT, waiting = editRequest("g1", expiresAtMs = now))
        val watchOnly = project(open, canAnswer = false)
        for (snapshot in listOf(watchOnly, project(expired))) {
            val item = assertNotNull(snapshot).first
            assertNull(item.gateId)
            assertNull(item.payloadDigest)
            // The link still names the request, so the app can say that it is over.
            assertEquals("g1", parseSessionDeepLink(item.deepLinkUri)?.gateId)
        }
    }

    @Test
    fun requestWithoutDeadlineShowsNoCountdown() {
        val waiting = session("c:wait", SessionStatus.WAITING_INPUT, waiting = editRequest("g1", expiresAtMs = 0L))
        assertNull(project(waiting)?.first?.expiresAtMs)
    }

    @Test
    fun mutedSessionsAreLeftOut() {
        val muted = session("c:muted", SessionStatus.WAITING_INPUT, muted = true, waiting = editRequest("g1"))
        assertNull(project(muted))
        val snapshot = assertNotNull(project(muted, session("c:work", SessionStatus.RUNNING)))
        assertEquals(0, snapshot.needsYou)
        assertEquals(LiveSurfacePhase.RUNNING, snapshot.phase)
        assertEquals(listOf("c:work"), snapshot.items.map { it.sessionKey })
    }

    @Test
    fun countsEverySessionButListsThree() {
        val waiting = (1..5).map {
            session("c:$it", SessionStatus.WAITING_INPUT, waiting = editRequest("g$it"))
        }
        val snapshot = assertNotNull(project(*waiting.toTypedArray()))
        assertEquals(5, snapshot.needsYou)
        assertEquals(3, snapshot.items.size)
    }

    @Test
    fun longTextsAreShortened() {
        val failed = session("c:fail", SessionStatus.ERROR, error = "word ".repeat(200))
        val item = assertNotNull(project(failed)).first
        assertTrue(item.line.length <= 140)
        assertTrue(item.title.length <= 80)

        // The cut would fall inside the emoji.
        val rocket = session("c:fail", SessionStatus.ERROR, error = "x".repeat(138) + "\uD83D\uDE80yy")
        assertEquals("x".repeat(138) + "\u2026", project(rocket)?.first?.line)
    }

    @Test
    fun showsTheResultOfTheLastSessionOnceAllIsQuiet() {
        val finished = session("c:done", SessionStatus.IDLE, outcome = "The export works.")
        assertNull(project(finished))
        assertNull(project(finished, last = "c:other"))

        val done = assertNotNull(project(finished, last = "c:done"))
        assertEquals(LiveSurfacePhase.COMPLETED, done.phase)
        assertEquals(listOf(0, 0, 0), listOf(done.needsYou, done.failed, done.working))
        assertEquals("The export works.", done.first.line)

        // Something else still works: that is what the surface is about.
        val both = assertNotNull(project(finished, session("c:work", SessionStatus.RUNNING), last = "c:done"))
        assertEquals("c:work", both.first.sessionKey)
    }

    @Test
    fun percentEncodeAndParseSessionDeepLinkRoundTrips() {
        val key = "antigravity:dfba8962-1234/sub agent"
        val encoded = percentEncodeQueryValue(key)
        assertTrue(!encoded.contains(':'))
        assertTrue(!encoded.contains(' '))
        assertTrue(!encoded.contains('/'))

        val uri = LiveSurfaceProjector.sessionDeepLinkUri(key)
        assertEquals("herdall://session?key=$encoded", uri)
        assertEquals(key, parseSessionDeepLinkKey(uri))
        assertNull(parseSessionDeepLink(uri)?.hostId)

        val scopedUri = LiveSurfaceProjector.sessionDeepLinkUri(key, roomId = "room_vps_42")
        assertEquals("herdall://session?key=$encoded&rid=room_vps_42", scopedUri)
        val parsedTarget = parseSessionDeepLink(scopedUri)
        assertNotNull(parsedTarget)
        assertEquals(key, parsedTarget.sessionKey)
        assertEquals("room_vps_42", parsedTarget.hostId)

        val gateUri = LiveSurfaceProjector.sessionDeepLinkUri("claude:s1", "room-42", "gate-99")
        assertEquals("herdall://session?key=claude%3As1&rid=room-42&gate=gate-99", gateUri)
        assertEquals("gate-99", parseSessionDeepLink(gateUri)?.gateId)

        assertNull(parseSessionDeepLinkKey("herdall://pair?token=abc"))
        assertNull(parseSessionDeepLinkKey("herdall://session?key="))
    }
}
