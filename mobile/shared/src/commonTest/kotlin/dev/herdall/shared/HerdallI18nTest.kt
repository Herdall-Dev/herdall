package dev.herdall.shared

import dev.herdall.shared.i18n.HerdallLocale
import dev.herdall.shared.i18n.HerdallLocalization
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.GateFallbackInfo
import dev.herdall.shared.model.GateRiskLevel
import dev.herdall.shared.model.QuotaAutoResumeInfo
import dev.herdall.shared.model.RunMetadata
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.TransportKind
import dev.herdall.shared.model.WaitReason
import dev.herdall.shared.model.deferActionAccessibilityLabel
import dev.herdall.shared.model.deferActionLabel
import dev.herdall.shared.model.diagnosePairingError
import dev.herdall.shared.model.formatGateCountdown
import dev.herdall.shared.model.formatGateCountdownAccessibility
import dev.herdall.shared.model.gateTimeoutHint
import dev.herdall.shared.model.gateWaitingForHostLabel
import dev.herdall.shared.model.hostDisplayName
import dev.herdall.shared.model.waitingReasonLabel
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class HerdallI18nTest {
    @AfterTest
    fun resetLocale() {
        HerdallLocalization.setLocaleOverride(null)
    }

    @Test
    fun parsesLanguageTagsCleanly() {
        assertEquals(HerdallLocale.TR, HerdallLocale.fromLanguageTag("tr"))
        assertEquals(HerdallLocale.TR, HerdallLocale.fromLanguageTag("tr-TR"))
        assertEquals(HerdallLocale.TR, HerdallLocale.fromLanguageTag("TR_tr"))
        assertEquals(HerdallLocale.EN, HerdallLocale.fromLanguageTag("en-US"))
        assertEquals(HerdallLocale.EN, HerdallLocale.fromLanguageTag("de-DE"))
        assertEquals(HerdallLocale.EN, HerdallLocale.fromLanguageTag(null))
    }

    @Test
    fun turkishLocaleLocalizesAllSharedHelpers() {
        HerdallLocalization.setLocaleOverride(HerdallLocale.TR)
        val now = 1_800_000_000_000L

        assertEquals("bilgisayarın", hostDisplayName(null))
        assertEquals("Studio", hostDisplayName("Studio"))
        assertEquals("Bilgisayarda cevapla", deferActionLabel())
        assertEquals("Mac'te cevapla", deferActionLabel("macOS"))
        assertEquals("Studio üzerinde cevapla", deferActionAccessibilityLabel("Studio"))
        assertEquals("Studio bekleniyor\u2026", gateWaitingForHostLabel("Studio"))
        assertEquals("Süre dolarsa onay bilgisayarına geçer; ajan bekler.", gateTimeoutHint(null))
        assertEquals("Süre dolarsa onay Studio üzerine geçer; ajan bekler.", gateTimeoutHint("Studio"))
        assertEquals("2:05 kaldı", formatGateCountdown(now + 125_000L, now))
        assertEquals("Sürenin dolmasına 2 dakika 5 saniye kaldı", formatGateCountdownAccessibility(now + 125_000L, now))

        assertEquals("Onayını bekliyor", waitingReasonLabel(WaitReason.PERMISSION))
        assertEquals("Cevabını bekliyor", waitingReasonLabel(WaitReason.QUESTION))
        assertEquals("Seni bekliyor", waitingReasonLabel(WaitReason.UNKNOWN))

        assertEquals("DÜŞÜK RİSK", GateRiskLevel.LOW.badgeLabel)
        assertEquals("ORTA RİSK", GateRiskLevel.MEDIUM.badgeLabel)
        assertEquals("YÜKSEK RİSK", GateRiskLevel.HIGH.badgeLabel)

        val base = SessionSnapshot(
            sessionKey = "claude:tr1",
            agent = AgentKind.CLAUDE,
            projectName = "herdall",
            status = SessionStatus.STALE,
            run = RunMetadata(),
            lastGateFallback = GateFallbackInfo("g1", "timeout", now - 30_000L),
            quotaAutoResume = QuotaAutoResumeInfo("stale", null, now - 30_000L),
        )
        assertEquals("Süre doldu. Studio üzerinde cevapla.", base.gateFallbackMessage("Studio", now))
        assertEquals("Otomatik devam çalışmadı. Oturumu bilgisayarda sürdür.", base.quotaAutoResumeLine(now))
        assertEquals(
            "Yakın zamanda etkinlik yok — ajanı çalıştıran aracı bilgisayarda kontrol et.",
            base.stageCaptionLine,
        )

        val advice = diagnosePairingError("HTTP 401: pairing expired")
        assertTrue(advice.title.contains("süresi doldu"))
        assertTrue(advice.guidance.contains("herdall pair"))

        assertEquals("Yerel ağ", TransportKind.LAN.plainDisplayLabel)
        assertEquals("Tailscale", TransportKind.TAILSCALE.plainDisplayLabel)
        assertEquals("Şifreli aktarım", TransportKind.RELAY.plainDisplayLabel)
        assertEquals("Yerel", TransportKind.LOOPBACK.plainDisplayLabel)

        HerdallLocalization.setLocaleOverride(HerdallLocale.EN)
        assertEquals("Local Wi-Fi", TransportKind.LAN.plainDisplayLabel)
        assertEquals("Tailscale", TransportKind.TAILSCALE.plainDisplayLabel)
        assertEquals("Encrypted relay", TransportKind.RELAY.plainDisplayLabel)
        assertEquals("Local", TransportKind.LOOPBACK.plainDisplayLabel)
    }
}
