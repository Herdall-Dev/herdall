package dev.herdall.shared.i18n

import dev.herdall.shared.model.GateFallbackReason
import dev.herdall.shared.model.GateRiskLevel
import dev.herdall.shared.model.PairingErrorAdvice
import dev.herdall.shared.model.QuotaAutoResumeState
import dev.herdall.shared.model.TransportKind
import dev.herdall.shared.model.WaitReason

internal object HerdallSharedStrings {
    private fun loc(): HerdallLocale = HerdallLocalization.currentLocale()

    fun defaultComputerName(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "your computer"
        HerdallLocale.TR -> "bilgisayarın"
    }

    fun deferActionLabel(isMacOs: Boolean, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> if (isMacOs) "Decide on Mac" else "Decide on computer"
        HerdallLocale.TR -> if (isMacOs) "Mac'te cevapla" else "Bilgisayarda cevapla"
    }

    fun deferActionAccessibilityLabel(host: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Decide on $host"
        HerdallLocale.TR -> "$host üzerinde cevapla"
    }

    fun gateWaitingForHost(host: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Waiting for $host\u2026"
        HerdallLocale.TR -> "$host bekleniyor\u2026"
    }

    fun gateTimeoutHint(
        resolvedHost: String,
        isDefaultComputer: Boolean,
        locale: HerdallLocale = loc(),
    ): String = when (locale) {
        HerdallLocale.EN -> "When time runs out, approval moves to $resolvedHost; the agent waits."
        HerdallLocale.TR -> if (isDefaultComputer) {
            "Süre dolarsa onay bilgisayarına geçer; ajan bekler."
        } else {
            "Süre dolarsa onay $resolvedHost üzerine geçer; ajan bekler."
        }
    }

    fun formatGateCountdown(mins: Long, secsPadded: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "$mins:$secsPadded left"
        HerdallLocale.TR -> "$mins:$secsPadded kaldı"
    }

    fun formatGateCountdownAccessibility(mins: Long, secs: Long, locale: HerdallLocale = loc()): String =
        when (locale) {
            HerdallLocale.EN -> {
                val parts = buildList {
                    if (mins > 0L) add(if (mins == 1L) "1 minute" else "$mins minutes")
                    if (secs > 0L || mins == 0L) add(if (secs == 1L) "1 second" else "$secs seconds")
                }
                "Expires in ${parts.joinToString(" ")}"
            }
            HerdallLocale.TR -> {
                val parts = buildList {
                    if (mins > 0L) add("$mins dakika")
                    if (secs > 0L || mins == 0L) add("$secs saniye")
                }
                "Sürenin dolmasına ${parts.joinToString(" ")} kaldı"
            }
        }

    fun waitingReasonLabel(reason: WaitReason, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> when (reason) {
            WaitReason.PERMISSION -> "Waiting for your approval"
            WaitReason.QUESTION -> "Waiting for your answer"
            WaitReason.UNKNOWN -> "Waiting for you"
        }
        HerdallLocale.TR -> when (reason) {
            WaitReason.PERMISSION -> "Onayını bekliyor"
            WaitReason.QUESTION -> "Cevabını bekliyor"
            WaitReason.UNKNOWN -> "Seni bekliyor"
        }
    }

    fun gateFallbackMessage(
        reason: GateFallbackReason,
        host: String,
        locale: HerdallLocale = loc(),
    ): String? = when (locale) {
        HerdallLocale.EN -> when (reason) {
            GateFallbackReason.TIMEOUT -> "Time's up. Decide on $host."
            GateFallbackReason.ANSWERED_ON_HOST -> "Answered on $host."
            GateFallbackReason.SHUTDOWN -> "Herdall restarted. Decide on $host."
            GateFallbackReason.UNKNOWN -> null
        }
        HerdallLocale.TR -> when (reason) {
            GateFallbackReason.TIMEOUT -> "Süre doldu. $host üzerinde cevapla."
            GateFallbackReason.ANSWERED_ON_HOST -> "$host üzerinde cevaplandı."
            GateFallbackReason.SHUTDOWN -> "Herdall yeniden başladı. $host üzerinde cevapla."
            GateFallbackReason.UNKNOWN -> null
        }
    }

    fun remoteApprovalsOffLine(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Remote approvals are off for this session."
        HerdallLocale.TR -> "Bu oturum için uzaktan onay kapalı."
    }

    fun quotaAutoResumeLine(state: QuotaAutoResumeState?, locale: HerdallLocale = loc()): String? =
        when (locale) {
            HerdallLocale.EN -> when (state) {
                QuotaAutoResumeState.FIRED -> "Claude resumed after the usage limit."
                QuotaAutoResumeState.DISABLED -> "Auto-resume is off. Resume the session on your computer when the limit resets."
                QuotaAutoResumeState.STALE -> "Auto-resume didn't run. Continue the session on your computer."
                QuotaAutoResumeState.UNKNOWN, null -> null
            }
            HerdallLocale.TR -> when (state) {
                QuotaAutoResumeState.FIRED -> "Claude kullanım limitinden sonra devam etti."
                QuotaAutoResumeState.DISABLED -> "Otomatik devam kapalı. Limit yenilenince oturumu bilgisayarda sürdür."
                QuotaAutoResumeState.STALE -> "Otomatik devam çalışmadı. Oturumu bilgisayarda sürdür."
                QuotaAutoResumeState.UNKNOWN, null -> null
            }
        }

    fun stageWaitingFallback(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Needs your approval on your computer"
        HerdallLocale.TR -> "Bilgisayarında onayını bekliyor"
    }

    fun stageErrorFallback(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Blocked by error — inspect log or retry on your computer"
        HerdallLocale.TR -> "Hata nedeniyle durdu — günlüğü incele veya bilgisayarda tekrar dene"
    }

    fun stageStaleRunHeartbeat(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "No recent activity — check the tool running this agent on your computer."
        HerdallLocale.TR -> "Yakın zamanda etkinlik yok — ajanı çalıştıran aracı bilgisayarda kontrol et."
    }

    fun stageInactiveSession(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Inactive session"
        HerdallLocale.TR -> "Etkin olmayan oturum"
    }

    fun stageStandingBy(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Standing by"
        HerdallLocale.TR -> "Hazır bekliyor"
    }

    fun stageFilesUpdated(count: Int, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> if (count == 1) "1 file updated" else "$count files updated"
        HerdallLocale.TR -> "$count dosya güncellendi"
    }

    fun gateRiskBadgeLabel(level: GateRiskLevel, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> when (level) {
            GateRiskLevel.LOW -> "LOW RISK"
            GateRiskLevel.MEDIUM -> "MED RISK"
            GateRiskLevel.HIGH -> "HIGH RISK"
        }
        HerdallLocale.TR -> when (level) {
            GateRiskLevel.LOW -> "DÜŞÜK RİSK"
            GateRiskLevel.MEDIUM -> "ORTA RİSK"
            GateRiskLevel.HIGH -> "YÜKSEK RİSK"
        }
    }

    fun diagnosePairingError(rawMessage: String?, locale: HerdallLocale = loc()): PairingErrorAdvice {
        val msg = rawMessage?.trim().orEmpty()
        val lower = msg.lowercase()
        return when (locale) {
            HerdallLocale.EN -> when {
                lower.contains("offline") || lower.contains("asleep") ->
                    PairingErrorAdvice(
                        title = "Your computer is offline",
                        guidance = "Confirm Herdall is running on your computer (Mac or Linux), then scan again.",
                        suggestOpenSettings = false,
                    )
                lower.contains("401") || lower.contains("429") || lower.contains("rejected") || lower.contains("expired") || lower.contains("too many") || lower.contains("authentication failed") ->
                    PairingErrorAdvice(
                        title = "Pairing code expired or used",
                        guidance = "Generate a fresh QR code on your computer (`herdall pair`) and scan again (codes expire after 5 minutes).",
                        suggestOpenSettings = false,
                    )
                lower.contains("fingerprint") || lower.contains("tls") || lower.contains("certificate") || lower.contains("pin") || lower.contains("ssl") ->
                    PairingErrorAdvice(
                        title = "Security certificate mismatch",
                        guidance = "This QR code doesn't match your computer's TLS identity. Generate a fresh QR code (`herdall pair`).",
                        suggestOpenSettings = false,
                    )
                lower.contains("herdall://pair") || lower.contains("unsupported pairing") || lower.contains("missing ") || lower.contains("invalid host") || lower.contains("invalid port") || lower.contains("incomplete relay") || lower.contains("invalid relay") ->
                    PairingErrorAdvice(
                        title = "Invalid pairing link",
                        guidance = "Scan the QR code from Herdall on your computer (Mac or Linux, `herdall pair`).",
                        suggestOpenSettings = false,
                    )
                lower.contains("timeout") || lower.contains("timed out") || lower.contains("unreachable") ||
                    lower.contains("connect") || lower.contains("refused") || lower.contains("network") ||
                    lower.contains("ehostunreach") || lower.contains("nsurlerrordomain") || lower.contains("socket") ->
                    PairingErrorAdvice(
                        title = "Can't reach your computer",
                        guidance = "Make sure Herdall is running on your computer (Mac or Linux) with encrypted Relay or the same Wi-Fi enabled.",
                        suggestOpenSettings = true,
                    )
                else ->
                    PairingErrorAdvice(
                        title = "Couldn't connect",
                        guidance = msg.ifBlank { "Check that Herdall is running on your computer and try scanning again." },
                        suggestOpenSettings = false,
                    )
            }
            HerdallLocale.TR -> when {
                lower.contains("offline") || lower.contains("asleep") ->
                    PairingErrorAdvice(
                        title = "Bilgisayarın çevrimdışı",
                        guidance = "Bilgisayarında (Mac veya Linux) Herdall'ın çalıştığından emin ol ve tekrar tara.",
                        suggestOpenSettings = false,
                    )
                lower.contains("401") || lower.contains("429") || lower.contains("rejected") || lower.contains("expired") || lower.contains("too many") || lower.contains("authentication failed") ->
                    PairingErrorAdvice(
                        title = "Eşleştirme kodunun süresi doldu veya kullanıldı",
                        guidance = "Bilgisayarında yeni bir QR kodu oluştur (`herdall pair`) ve tekrar tara (kodlar 5 dakika geçerlidir).",
                        suggestOpenSettings = false,
                    )
                lower.contains("fingerprint") || lower.contains("tls") || lower.contains("certificate") || lower.contains("pin") || lower.contains("ssl") ->
                    PairingErrorAdvice(
                        title = "Güvenlik sertifikası uyuşmuyor",
                        guidance = "Bu QR kodu bilgisayarının TLS kimliğiyle eşleşmiyor. Yeni bir QR kodu oluştur (`herdall pair`).",
                        suggestOpenSettings = false,
                    )
                lower.contains("herdall://pair") || lower.contains("unsupported pairing") || lower.contains("missing ") || lower.contains("invalid host") || lower.contains("invalid port") || lower.contains("incomplete relay") || lower.contains("invalid relay") ->
                    PairingErrorAdvice(
                        title = "Geçersiz eşleştirme bağlantısı",
                        guidance = "Bilgisayarındaki (Mac veya Linux) Herdall'dan aldığın QR kodunu tara (`herdall pair`).",
                        suggestOpenSettings = false,
                    )
                lower.contains("timeout") || lower.contains("timed out") || lower.contains("unreachable") ||
                    lower.contains("connect") || lower.contains("refused") || lower.contains("network") ||
                    lower.contains("ehostunreach") || lower.contains("nsurlerrordomain") || lower.contains("socket") ->
                    PairingErrorAdvice(
                        title = "Bilgisayarına ulaşılamıyor",
                        guidance = "Bilgisayarında (Mac veya Linux) Herdall'ın şifreli Relay veya aynı Wi-Fi üzerinden çalıştığından emin ol.",
                        suggestOpenSettings = true,
                    )
                else ->
                    PairingErrorAdvice(
                        title = "Bağlanılamadı",
                        guidance = msg.ifBlank { "Bilgisayarında Herdall'ın çalıştığını kontrol et ve tekrar dene." },
                        suggestOpenSettings = false,
                    )
            }
        }
    }

    // Controller fallback error / notice strings
    fun errNotConnected(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Not connected"
        HerdallLocale.TR -> "Bağlı değil"
    }

    fun errHostOffline(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Computer is offline"
        HerdallLocale.TR -> "Bilgisayar çevrimdışı"
    }

    fun errQueueNote(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Could not queue note"
        HerdallLocale.TR -> "Not sıraya eklenemedi"
    }

    fun errClearNotes(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Could not clear queued notes"
        HerdallLocale.TR -> "Sıradaki notlar temizlenemedi"
    }

    fun errPauseTurn(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Could not pause turn"
        HerdallLocale.TR -> "Tur duraklatılamadı"
    }

    fun errScreenshotTooLarge(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Screenshot exceeds 2 MB limit"
        HerdallLocale.TR -> "Ekran görüntüsü 2 MB sınırını aşıyor"
    }

    fun errScreenshotUpload(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Screenshot upload failed"
        HerdallLocale.TR -> "Ekran görüntüsü gönderilemedi"
    }

    fun errDecodeImage(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Could not decode image data"
        HerdallLocale.TR -> "Görsel verisi okunamadı"
    }

    fun errApprovalFailed(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Approval decision failed"
        HerdallLocale.TR -> "Onay kararı gönderilemedi"
    }

    fun errExtendFailed(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Couldn't add time"
        HerdallLocale.TR -> "Süre uzatılamadı"
    }

    fun errClearError(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Failed to clear error"
        HerdallLocale.TR -> "Hata temizlenemedi"
    }

    fun errActionFailed(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Action failed"
        HerdallLocale.TR -> "İşlem başarısız oldu"
    }

    fun noticeScreenshotSent(demo: Boolean, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> if (demo) "Sent screenshot to computer (demo)" else "Screenshot sent to computer"
        HerdallLocale.TR -> if (demo) "Ekran görüntüsü bilgisayara gönderildi (demo)" else "Ekran görüntüsü bilgisayara gönderildi"
    }

    fun transportDisplayLabel(transport: TransportKind, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> when (transport) {
            TransportKind.LAN -> "Local Wi-Fi"
            TransportKind.TAILSCALE -> "Tailscale"
            TransportKind.RELAY -> "Encrypted relay"
            TransportKind.LOOPBACK -> "Local"
        }
        HerdallLocale.TR -> when (transport) {
            TransportKind.LAN -> "Yerel ağ"
            TransportKind.TAILSCALE -> "Tailscale"
            TransportKind.RELAY -> "Şifreli aktarım"
            TransportKind.LOOPBACK -> "Yerel"
        }
    }

    fun liveBadgeHigh(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "High"
        HerdallLocale.TR -> "Yüksek"
    }

    fun liveBadgeMed(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Med"
        HerdallLocale.TR -> "Orta"
    }

    fun liveBadgeLow(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Low"
        HerdallLocale.TR -> "Düşük"
    }

    fun liveBadgeQuestion(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Question"
        HerdallLocale.TR -> "Soru"
    }

    fun liveBadgeError(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Error"
        HerdallLocale.TR -> "Hata"
    }

    fun liveBadgeRunning(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Running"
        HerdallLocale.TR -> "Çalışıyor"
    }

    fun errRuleRevokeFailed(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Could not revoke session rule. Try again."
        HerdallLocale.TR -> "Oturum kuralı geri alınamadı. Tekrar dene."
    }

    fun replyResumedNotice(agentName: String, demo: Boolean = false, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> if (demo) "Resumed $agentName session (demo)" else "Sent reply to resume $agentName on your computer"
        HerdallLocale.TR -> if (demo) "$agentName oturumu devam ettirildi (demo)" else "$agentName oturumunu devam ettirmek için yanıt gönderildi"
    }

    fun errIdleReplyFailed(detail: String?, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> detail?.takeIf { it.isNotBlank() } ?: "Could not send reply to idle session. Try again."
        HerdallLocale.TR -> detail?.takeIf { it.isNotBlank() } ?: "Boştaki oturuma yanıt gönderilemedi. Tekrar dene."
    }
}
