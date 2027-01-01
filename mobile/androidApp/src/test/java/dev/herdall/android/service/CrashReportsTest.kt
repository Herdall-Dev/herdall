package dev.herdall.android.service

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class CrashReportsTest {
    private class FakeSender(private val hasUnsent: Boolean) : CrashReportSender {
        val calls = mutableListOf<String>()
        override fun setAutomatic(enabled: Boolean) { calls += "automatic=$enabled" }
        override fun checkForUnsent(onResult: (Boolean) -> Unit) { calls += "check"; onResult(hasUnsent) }
        override fun send() { calls += "send" }
        override fun delete() { calls += "delete" }
    }

    private val saved = mutableListOf<Boolean>()
    private fun reports(sender: CrashReportSender?, enabled: Boolean = false) =
        CrashReports(sender, enabled) { saved += it }

    @Test
    fun nothingIsSentWithoutAnAnswer() {
        val sender = FakeSender(hasUnsent = true)
        val reports = reports(sender)
        assertTrue(reports.asks.value)
        assertEquals(listOf("automatic=false", "check"), sender.calls)
    }

    @Test
    fun noCrashNoQuestion() {
        assertFalse(reports(FakeSender(hasUnsent = false)).asks.value)
    }

    @Test
    fun sendingOnceDoesNotTurnItOn() {
        val sender = FakeSender(hasUnsent = true)
        val reports = reports(sender)
        reports.answer(CrashReportAnswer.SEND)
        assertEquals("send", sender.calls.last())
        assertFalse(reports.enabled.value)
        assertFalse(reports.asks.value)
        assertEquals(emptyList(), saved)
    }

    @Test
    fun alwaysSendTurnsItOnAndIsRemembered() {
        val sender = FakeSender(hasUnsent = true)
        val reports = reports(sender)
        reports.answer(CrashReportAnswer.ALWAYS_SEND)
        assertTrue(reports.enabled.value)
        assertEquals("automatic=true", sender.calls.last())
        assertEquals(listOf(true), saved)
    }

    @Test
    fun deletingSendsNothing() {
        val sender = FakeSender(hasUnsent = true)
        reports(sender).answer(CrashReportAnswer.DELETE)
        assertEquals(listOf("automatic=false", "check", "delete"), sender.calls)
    }

    @Test
    fun whoSaidYesIsNotAskedAgainAndCanTurnItOff() {
        val sender = FakeSender(hasUnsent = true)
        val reports = reports(sender, enabled = true)
        assertFalse(reports.asks.value)
        reports.setEnabled(false)
        assertEquals(listOf("automatic=true", "automatic=false"), sender.calls)
        assertEquals(listOf(false), saved)
    }

    @Test
    fun aBuildWithoutFirebaseOffersNothing() {
        val reports = reports(sender = null)
        assertFalse(reports.isAvailable)
        assertFalse(reports.asks.value)
    }
}
