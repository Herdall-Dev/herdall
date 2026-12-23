package dev.herdall.android.service

import dev.herdall.shared.demo.DemoMissionData
import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.InboxSection
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.isFinishedTurnWorthAnAlert
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class AlertRulesTest {
    private val now = 1_800_000_000_000L
    private val hour = 3_600_000L

    @Test
    fun aLateResetIsNotCalledAFiveHourLimit() {
        assertEquals(LimitWindowName.FIVE_HOURS, limitWindowName("5h", now + 2 * hour, now))
        assertEquals(LimitWindowName.FIVE_HOURS, limitWindowName("5h", null, now))
        assertEquals(LimitWindowName.ANY, limitWindowName("5h", now + 20 * hour, now))
        assertEquals(LimitWindowName.WEEK, limitWindowName("7d", now + 90 * hour, now))
        assertEquals(LimitWindowName.ANY, limitWindowName(null, null, now))
        assertEquals(LimitWindowName.ANY, limitWindowName("30d", null, now))
    }

    /** Like the preferences on the disk: it outlives every [LimitAlerts], which ends with the process. */
    private class Disk {
        val values = mutableMapOf<String, String>()
        fun start() = LimitAlerts(read = values::get, write = values::putAll)
    }

    @Test
    fun theSecondComputerReplacesTheAlertQuietlyAndTheNextPeriodRings() {
        val alerts = Disk().start()
        val minute = 60_000L
        fun arrive(id: String, reset: Long?, at: Long, limit: String = "claude.5h") = alerts.effectOf(id, limit, reset, at)

        assertEquals(LimitAlertEffect.RING, arrive("studio:1", now + hour, now))
        assertEquals(LimitAlertEffect.REPLACE_QUIETLY, arrive("box:1", now + hour + 4 * minute, now + minute))
        assertEquals(LimitAlertEffect.NONE, arrive("studio:1", now + hour, now + 2 * minute), "the same push twice")
        assertEquals(LimitAlertEffect.RING, arrive("studio:1b", now + hour, now, limit = "claude.7d"))
        assertEquals(LimitAlertEffect.RING, arrive("studio:2", now + 6 * hour, now + 2 * hour))
    }

    @Test
    fun limitAlertsAreRememberedWhenTheProcessWasKilled() {
        val disk = Disk()
        assertEquals(LimitAlertEffect.RING, disk.start().effectOf("studio:1", "claude.5h", now + hour, now))
        assertEquals(LimitAlertEffect.NONE, disk.start().effectOf("studio:1", "claude.5h", now + hour, now))
        assertEquals(LimitAlertEffect.REPLACE_QUIETLY, disk.start().effectOf("box:1", "claude.5h", now + hour, now))
        assertEquals(LimitAlertEffect.RING, disk.start().effectOf("box:2", "claude.5h", now + 6 * hour, now + 2 * hour))

        repeat(100) { disk.start().effectOf("studio:x$it", "claude.7d", now + it * 24 * hour, now + it * 24 * hour) }
        assertEquals(LimitAlerts.MAX_IDS, disk.values.getValue(LimitAlerts.KEY_IDS).lines().size)
        assertTrue(disk.values.getValue(LimitAlerts.KEY_LIMITS).length < 1_000, "old periods are forgotten")
    }

    @Test
    fun aTurnIsAnnouncedAfterTheTimeSetOnTheComputer() {
        val finished = DemoMissionData.buildInitialMissionState(now).sessions.getValue(DemoMissionData.DOCS_KEY)
            .copy(status = SessionStatus.IDLE, muted = false, watched = false, lastTurnDurationMs = 90_000L)
        val working = finished.copy(status = SessionStatus.RUNNING)
        fun rings(computer: HostCapabilities, before: SessionSnapshot = working, after: SessionSnapshot = finished) =
            isFinishedTurnWorthAnAlert(before, after, computer.announcesTurnsAfterSecs)

        assertTrue(rings(HostCapabilities()), "an older computer means one minute")
        assertFalse(rings(HostCapabilities(longTurnNotifySecs = 300)))
        assertTrue(rings(HostCapabilities(longTurnNotifySecs = 90)))
        assertFalse(rings(HostCapabilities(longTurnNotifySecs = 0)))
        assertTrue(rings(HostCapabilities(longTurnNotifySecs = 0), before = working.copy(watched = true)))
        assertFalse(rings(HostCapabilities(), after = finished.copy(muted = true)))
        assertFalse(rings(HostCapabilities(), before = finished), "nothing changed")
    }

    @Test
    fun theGlanceCountsLikeTheListAndLeavesMutedSessionsOut() {
        val mission = DemoMissionData.buildInitialMissionState(now)
        val glance = AgentsGlance.of(mission, now)
        assertEquals(mission.needsYouCount, glance.needsYou)
        assertEquals(1, glance.failed)
        assertEquals(2, glance.working)
        assertEquals(InboxSection.NEEDS_YOU, glance.section)
        assertEquals(InboxSection.NEEDS_YOU, glance.rows.first().section)
        assertTrue(glance.rows.none { it.section == InboxSection.DONE || it.section == InboxSection.EARLIER })
        assertEquals(glance.needsYou + glance.failed, glance.urgentKeys.size)

        val muted = mission.copy(sessions = mission.sessions.mapValues { it.value.copy(muted = true) })
        assertTrue(AgentsGlance.of(muted, now).isEmpty)
    }
}
