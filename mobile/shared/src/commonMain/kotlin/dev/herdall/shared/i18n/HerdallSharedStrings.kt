package dev.herdall.shared.i18n

import dev.herdall.shared.model.AnswerCapability
import dev.herdall.shared.model.GateFallbackReason
import dev.herdall.shared.model.GateRiskLevel
import dev.herdall.shared.model.HostAction
import dev.herdall.shared.model.HostProblem
import dev.herdall.shared.model.InboxSection
import dev.herdall.shared.model.PairingErrorAdvice
import dev.herdall.shared.model.QuotaAutoResumeState
import dev.herdall.shared.model.SteeringMode
import dev.herdall.shared.model.WaitReason

/** Where a phone's right is switched on at the computer. */
internal enum class HostSwitch {
    /** In the Mac app. */
    APP,

    /** With a `herdall` command, on Linux. */
    COMMAND,

    /** Linux has nothing for it. */
    NONE,
}

internal object HerdallSharedStrings {
    // Reasons why a cloud link was not added, for `diagnosePairingError`. Lower case, like its input.
    const val CLOUD_LINK_CLOSED = "cloud link closed"
    const val CLOUD_LINK_INVALID = "cloud link invalid"
    const val CLOUD_LINK_UNREACHABLE = "cloud link unreachable"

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
        val lower = rawMessage?.trim().orEmpty().lowercase()
        return when (locale) {
            HerdallLocale.EN -> when {
                lower == CLOUD_LINK_CLOSED ->
                    PairingErrorAdvice(
                        title = "This cloud link is turned off",
                        guidance = "Run `herdall cloud on` on your computer and scan the new code.",
                        suggestOpenSettings = false,
                    )
                lower == CLOUD_LINK_INVALID ->
                    PairingErrorAdvice(
                        title = "This cloud link does not work",
                        guidance = "Copy or scan the whole link from `herdall cloud on`. If it still fails, update Herdall on this phone.",
                        suggestOpenSettings = false,
                    )
                lower == CLOUD_LINK_UNREACHABLE ->
                    PairingErrorAdvice(
                        title = "The cloud link could not be checked",
                        guidance = "Check this phone's internet connection and try again.",
                        suggestOpenSettings = false,
                    )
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
                        guidance = "Check that Herdall is running on your computer and try scanning again.",
                        suggestOpenSettings = false,
                    )
            }
            HerdallLocale.TR -> when {
                lower == CLOUD_LINK_CLOSED ->
                    PairingErrorAdvice(
                        title = "Bu bulut bağlantısı kapatılmış",
                        guidance = "Bilgisayarında `herdall cloud on` çalıştır ve yeni kodu tara.",
                        suggestOpenSettings = false,
                    )
                lower == CLOUD_LINK_INVALID ->
                    PairingErrorAdvice(
                        title = "Bu bulut bağlantısı çalışmıyor",
                        guidance = "`herdall cloud on` çıktısındaki bağlantının tamamını tara veya kopyala. Yine olmazsa telefondaki Herdall'ı güncelle.",
                        suggestOpenSettings = false,
                    )
                lower == CLOUD_LINK_UNREACHABLE ->
                    PairingErrorAdvice(
                        title = "Bulut bağlantısı kontrol edilemedi",
                        guidance = "Telefonun internet bağlantısını kontrol edip tekrar dene.",
                        suggestOpenSettings = false,
                    )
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
                        guidance = "Bilgisayarında Herdall'ın çalıştığını kontrol et ve tekrar dene.",
                        suggestOpenSettings = false,
                    )
            }
        }
    }

    // What went wrong between this phone and the computer: what happened, then what to do.
    fun errNotConnected(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "No computer is connected. Pair one first."
        HerdallLocale.TR -> "Bağlı bilgisayar yok. Önce bir bilgisayar eşleştir."
    }

    fun errOtherComputerPicked(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "You switched to another computer, so the screenshot was not sent."
        HerdallLocale.TR -> "Başka bir bilgisayara geçtin, bu yüzden ekran görüntüsü gönderilmedi."
    }

    fun hostProblem(problem: HostProblem, action: HostAction, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> when (problem) {
            HostProblem.NOT_ALLOWED -> "This phone may not do that. Allow it in Herdall on your computer."
            HostProblem.PHONE_REMOVED -> "This phone was removed on the computer. Pair it again."
            HostProblem.REQUEST_ANSWERED ->
                if (action == HostAction.ANSWER) "That request was already answered. Your answer was not used."
                else "That request was already answered."
            HostProblem.REQUEST_EXPIRED -> "Time ran out for this request. Answer on your computer."
            HostProblem.AGENT_MOVED_ON -> "The agent has moved on and no longer needs an answer."
            HostProblem.REQUEST_CLOSED -> "That request is no longer open."
            HostProblem.REQUEST_CHANGED -> "The request has changed. Read it again before you answer."
            HostProblem.REQUEST_NOT_EXTENDABLE -> "This request can't get more time. Answer now or on your computer."
            HostProblem.SESSION_GONE -> "Your computer no longer has this session. Go back to the list."
            HostProblem.SESSION_ACTIVE -> "The agent is working again. Send this as a note instead."
            HostProblem.AGENT_UNSUPPORTED -> "This agent can't do that from the phone. Use your computer."
            HostProblem.TOO_MANY_NOTES -> "Too many notes are waiting. Wait until the agent has read them, or clear them."
            HostProblem.EMPTY_TEXT -> "There is no text to send. Write something first."
            HostProblem.TEXT_TOO_LONG -> "The text is too long. Shorten it, then send it."
            HostProblem.TEXT_IS_COMMAND -> "Begin with a word. With this sign the agent would run it as a command."
            HostProblem.NOT_LISTENING -> "This session does not take messages from Herdall right now. Reply in its window."
            HostProblem.REPLY_REFUSED -> "The agent did not take your reply. It is busy, asks something or was stopped. Look at its window."
            HostProblem.REPLY_UNCONFIRMED -> "Your reply went out, but nobody confirmed it. Look at the session before you send it again."
            HostProblem.BUSY -> "Your computer is busy with other requests. Try again in a moment."
            HostProblem.FOLDER_NOT_ALLOWED -> "Phones may not start agents in this project folder. Add the folder in Herdall on your computer."
            HostProblem.FOLDER_MISSING -> "Your computer can't find the project folder. Check whether it was moved."
            HostProblem.START_FAILED -> "The agent did not start. Check on your computer that it is installed."
            HostProblem.IMAGE_TOO_LARGE -> "The image is too large. Send a smaller one."
            HostProblem.IMAGE_UNSUPPORTED -> "This kind of image does not work. Use PNG, JPEG or WebP."
            HostProblem.TRANSFER_FAILED -> "The image did not arrive in one piece. Send it again."
            HostProblem.UNREACHABLE -> "Your computer is off or can't be reached. Check it, then try again."
            HostProblem.NO_REPLY ->
                if (action.isSentOnce) "Your computer did not reply. Check there whether it arrived before you try again."
                else "Your computer did not reply. Try again."
            HostProblem.OLD_COMPUTER -> "Herdall on your computer is too old for this. Update it there."
            HostProblem.UNKNOWN -> when (action) {
                HostAction.ANSWER -> "Your answer was not accepted. Try again or answer on your computer."
                HostAction.MORE_TIME -> "Couldn't add time. Try again or answer on your computer."
                HostAction.REVOKE_RULE -> "Couldn't take the rule back. Try again."
                HostAction.NOTE -> "Your note was not accepted. Try again."
                HostAction.CLEAR_NOTES -> "Couldn't clear the waiting notes. Try again."
                HostAction.PAUSE -> "Couldn't pause the agent. Try again."
                HostAction.SCREENSHOT -> "The screenshot was not accepted. Try again."
                HostAction.PLAN -> "Couldn't start the plan. Try again or start it on your computer."
                HostAction.REPLY -> "Your reply was not accepted. Try again."
                HostAction.BRIEF -> "Couldn't prepare the brief. Try again."
                HostAction.CLEAR_ERROR -> "Couldn't clear the error. Try again."
                HostAction.HISTORY -> "Couldn't load the history. Try again."
                HostAction.OTHER -> "That did not work. Try again."
            }
        }
        HerdallLocale.TR -> when (problem) {
            HostProblem.NOT_ALLOWED -> "Bu telefonun buna izni yok. Bilgisayarındaki Herdall'da izin ver."
            HostProblem.PHONE_REMOVED -> "Bu telefon bilgisayardan kaldırıldı. Yeniden eşleştir."
            HostProblem.REQUEST_ANSWERED ->
                if (action == HostAction.ANSWER) "O istek zaten cevaplandı. Senin cevabın kullanılmadı."
                else "O istek zaten cevaplandı."
            HostProblem.REQUEST_EXPIRED -> "Bu isteğin süresi doldu. Bilgisayarında cevapla."
            HostProblem.AGENT_MOVED_ON -> "Ajan yoluna devam etti, artık cevap gerekmiyor."
            HostProblem.REQUEST_CLOSED -> "O istek artık açık değil."
            HostProblem.REQUEST_CHANGED -> "İstek değişti. Cevaplamadan önce yeniden oku."
            HostProblem.REQUEST_NOT_EXTENDABLE -> "Bu isteğe ek süre verilemez. Şimdi ya da bilgisayarında cevapla."
            HostProblem.SESSION_GONE -> "Bu oturum artık bilgisayarında yok. Listeye dön."
            HostProblem.SESSION_ACTIVE -> "Ajan yeniden çalışıyor. Bunu not olarak gönder."
            HostProblem.AGENT_UNSUPPORTED -> "Bu ajan bunu telefondan yapamıyor. Bilgisayarını kullan."
            HostProblem.TOO_MANY_NOTES -> "Bekleyen çok fazla not var. Ajanın okumasını bekle ya da notları temizle."
            HostProblem.EMPTY_TEXT -> "Gönderilecek metin yok. Önce bir şey yaz."
            HostProblem.TEXT_TOO_LONG -> "Metin çok uzun. Kısaltıp gönder."
            HostProblem.TEXT_IS_COMMAND -> "Bir kelimeyle başla. Bu işaretle ajan onu komut olarak çalıştırır."
            HostProblem.NOT_LISTENING -> "Bu oturum şu anda Herdall'dan mesaj almıyor. Penceresinden yanıtla."
            HostProblem.REPLY_REFUSED -> "Ajan yanıtını almadı. Meşgul, bir şey soruyor ya da durdurulmuş. Penceresine bak."
            HostProblem.REPLY_UNCONFIRMED -> "Yanıtın gönderildi ama ulaştığı doğrulanmadı. Yeniden göndermeden önce oturuma bak."
            HostProblem.BUSY -> "Bilgisayarın başka isteklerle meşgul. Biraz sonra tekrar dene."
            HostProblem.FOLDER_NOT_ALLOWED -> "Telefonlar bu proje klasöründe ajan başlatamaz. Klasörü bilgisayarındaki Herdall'a ekle."
            HostProblem.FOLDER_MISSING -> "Bilgisayarın proje klasörünü bulamıyor. Taşınıp taşınmadığına bak."
            HostProblem.START_FAILED -> "Ajan başlamadı. Bilgisayarında kurulu olduğunu kontrol et."
            HostProblem.IMAGE_TOO_LARGE -> "Görsel çok büyük. Daha küçük bir tane gönder."
            HostProblem.IMAGE_UNSUPPORTED -> "Bu görsel türü desteklenmiyor. PNG, JPEG veya WebP kullan."
            HostProblem.TRANSFER_FAILED -> "Görsel eksik ulaştı. Yeniden gönder."
            HostProblem.UNREACHABLE -> "Bilgisayarın kapalı ya da ulaşılamıyor. Kontrol et, sonra tekrar dene."
            HostProblem.NO_REPLY ->
                if (action.isSentOnce) "Bilgisayarın yanıt vermedi. Tekrar denemeden önce orada ulaşıp ulaşmadığına bak."
                else "Bilgisayarın yanıt vermedi. Tekrar dene."
            HostProblem.OLD_COMPUTER -> "Bilgisayarındaki Herdall bunun için çok eski. Orada güncelle."
            HostProblem.UNKNOWN -> when (action) {
                HostAction.ANSWER -> "Cevabın kabul edilmedi. Tekrar dene ya da bilgisayarında cevapla."
                HostAction.MORE_TIME -> "Süre uzatılamadı. Tekrar dene ya da bilgisayarında cevapla."
                HostAction.REVOKE_RULE -> "Kural geri alınamadı. Tekrar dene."
                HostAction.NOTE -> "Notun kabul edilmedi. Tekrar dene."
                HostAction.CLEAR_NOTES -> "Bekleyen notlar temizlenemedi. Tekrar dene."
                HostAction.PAUSE -> "Ajan duraklatılamadı. Tekrar dene."
                HostAction.SCREENSHOT -> "Ekran görüntüsü kabul edilmedi. Tekrar dene."
                HostAction.PLAN -> "Plan başlatılamadı. Tekrar dene ya da bilgisayarında başlat."
                HostAction.REPLY -> "Yanıtın kabul edilmedi. Tekrar dene."
                HostAction.BRIEF -> "Özet hazırlanamadı. Tekrar dene."
                HostAction.CLEAR_ERROR -> "Hata temizlenemedi. Tekrar dene."
                HostAction.HISTORY -> "Geçmiş yüklenemedi. Tekrar dene."
                HostAction.OTHER -> "Bu işlem olmadı. Tekrar dene."
            }
        }
    }

    /** The problems between this phone and the cloud link; null for one that can only come from a computer. */
    fun cloudProblem(problem: HostProblem, locale: HerdallLocale = loc()): String? = when (locale) {
        HerdallLocale.EN -> when (problem) {
            HostProblem.UNREACHABLE ->
                "Your cloud sessions can't be reached. Check this phone's internet connection, then try again."
            HostProblem.BUSY -> "Too many requests at once. Try again in a moment."
            HostProblem.NO_REPLY -> "There was no reply. Check this phone's internet connection, then try again."
            else -> null
        }
        HerdallLocale.TR -> when (problem) {
            HostProblem.UNREACHABLE ->
                "Bulut oturumlarına ulaşılamıyor. Telefonun internet bağlantısını kontrol et, sonra tekrar dene."
            HostProblem.BUSY -> "Aynı anda çok fazla istek var. Biraz sonra tekrar dene."
            HostProblem.NO_REPLY -> "Yanıt gelmedi. Telefonun internet bağlantısını kontrol et, sonra tekrar dene."
            else -> null
        }
    }

    // Pictures and notices
    fun errScreenshotTooLarge(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "The screenshot is larger than 2 MB. Send a smaller one."
        HerdallLocale.TR -> "Ekran görüntüsü 2 MB'tan büyük. Daha küçük bir tane gönder."
    }

    fun errDecodeImage(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "This image could not be read. Choose another one."
        HerdallLocale.TR -> "Bu görsel okunamadı. Başka bir tane seç."
    }

    fun noticeScreenshotSent(demo: Boolean, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> if (demo) "Sent screenshot to computer (demo)" else "Screenshot sent to computer"
        HerdallLocale.TR -> if (demo) "Ekran görüntüsü bilgisayara gönderildi (demo)" else "Ekran görüntüsü bilgisayara gönderildi"
    }

    fun replyResumedNotice(agentName: String, demo: Boolean = false, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> if (demo) "Resumed $agentName session (demo)" else "Sent reply to resume $agentName on your computer"
        HerdallLocale.TR -> if (demo) "$agentName oturumu devam ettirildi (demo)" else "$agentName oturumunu devam ettirmek için yanıt gönderildi"
    }

    // region Inbox (InboxModels.kt)

    fun inboxSectionTitle(section: InboxSection, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> when (section) {
            InboxSection.NEEDS_YOU -> "Needs you"
            InboxSection.FAILED -> "Failed"
            InboxSection.DONE -> "Done"
            InboxSection.WORKING -> "Working"
            InboxSection.EARLIER -> "Earlier"
        }
        HerdallLocale.TR -> when (section) {
            InboxSection.NEEDS_YOU -> "Seni bekliyor"
            InboxSection.FAILED -> "Başarısız"
            InboxSection.DONE -> "Bitti"
            InboxSection.WORKING -> "Çalışıyor"
            InboxSection.EARLIER -> "Daha önce"
        }
    }

    fun genericAgentName(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Agent"
        HerdallLocale.TR -> "Ajan"
    }

    fun pinnedWord(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Pinned"
        HerdallLocale.TR -> "Sabitlendi"
    }

    fun mutedWord(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Muted"
        HerdallLocale.TR -> "Sessizde"
    }

    fun wantsToEdit(path: String?, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> if (path == null) "Wants to edit a file" else "Wants to edit $path"
        HerdallLocale.TR -> if (path == null) "Bir dosyayı düzenlemek istiyor" else "$path dosyasını düzenlemek istiyor"
    }

    fun wantsToRun(command: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> if (command.isEmpty()) "Wants to run a command" else "Wants to run $command"
        HerdallLocale.TR -> if (command.isEmpty()) "Bir komut çalıştırmak istiyor" else "Çalıştırmak istiyor: $command"
    }

    fun wantsToRead(path: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Wants to read $path"
        HerdallLocale.TR -> "$path dosyasını okumak istiyor"
    }

    fun wantsToUse(tool: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Wants to use $tool"
        HerdallLocale.TR -> "$tool aracını kullanmak istiyor"
    }

    fun wantsPlanReview(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Has a plan for you to review"
        HerdallLocale.TR -> "Hazırladığı planı incelemeni bekliyor"
    }

    fun wantsReview(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Has something for you to review"
        HerdallLocale.TR -> "İncelemeni bekliyor"
    }

    fun hitUsageLimit(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Hit its usage limit"
        HerdallLocale.TR -> "Kullanım sınırına ulaştı"
    }

    fun stoppedWithError(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Stopped with an error"
        HerdallLocale.TR -> "Bir hatayla durdu"
    }

    fun finishedIn(duration: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Finished in $duration"
        HerdallLocale.TR -> "$duration içinde bitti"
    }

    fun finishedLine(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Finished"
        HerdallLocale.TR -> "Bitti"
    }

    fun idleLine(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Ready for the next task"
        HerdallLocale.TR -> "Yeni göreve hazır"
    }

    fun noNewsLine(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "No news for a while"
        HerdallLocale.TR -> "Bir süredir haber yok"
    }

    fun subagentsRunning(count: Int, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> if (count == 1) "1 subagent running" else "$count subagents running"
        HerdallLocale.TR -> "$count alt ajan çalışıyor"
    }

    fun stepOf(current: Int, total: Int, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Step $current of $total"
        HerdallLocale.TR -> "Adım $current/$total"
    }

    fun roundOf(current: Int, total: Int, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Round $current of $total"
        HerdallLocale.TR -> "Tur $current/$total"
    }

    /**
     * The daemon writes activity in English. Known phrases become plain words in both languages;
     * anything else is the agent's own text and stays as it is.
     */
    fun activityLine(raw: String, locale: HerdallLocale = loc()): String {
        val fixed = ACTIVITY_PHRASES[raw]
        return when (locale) {
            HerdallLocale.EN -> fixed?.first ?: raw
            HerdallLocale.TR -> fixed?.second
                ?: raw.withoutPrefix("Editing ")?.let { "$it düzenleniyor" }
                ?: raw.withoutPrefix("Reading ")?.let { "$it okunuyor" }
                ?: raw.withoutPrefix("Searching ")?.let { "$it içinde arıyor" }
                ?: raw.withoutPrefix("Running ")?.removeSuffix(" tests")?.takeIf { "Running $it tests" == raw }
                    ?.let { "$it testlerini çalıştırıyor" }
                ?: raw.withoutPrefix("Running ")?.let { "Çalıştırılıyor: $it" }
                ?: raw
        }
    }

    private fun String.withoutPrefix(prefix: String): String? =
        if (startsWith(prefix)) removePrefix(prefix).takeIf { it.isNotBlank() } else null

    private val ACTIVITY_PHRASES: Map<String, Pair<String, String>> = mapOf(
        "Thinking on task" to ("Planning the next step" to "Sonraki adımı planlıyor"),
        "Planning next steps" to ("Planning the next steps" to "Sonraki adımları planlıyor"),
        "Trying another way" to ("Trying another way" to "Başka bir yol deniyor"),
        "Reading your reply" to ("Reading your reply" to "Yanıtını okuyor"),
        "Working on task" to ("Working" to "Çalışıyor"),
        "Building & testing" to ("Building and testing" to "Derliyor ve test ediyor"),
        "Editing code" to ("Editing code" to "Kodu düzenliyor"),
        "Exploring codebase" to ("Reading the code" to "Kodu okuyor"),
        "Inspecting codebase" to ("Reading the code" to "Kodu okuyor"),
        "Searching codebase" to ("Searching the code" to "Kodda arıyor"),
        "Running command" to ("Running a command" to "Bir komut çalıştırıyor"),
        "Running test suite" to ("Running the tests" to "Testleri çalıştırıyor"),
        "Running subagent" to ("Running a subagent" to "Bir alt ajan çalıştırıyor"),
        "Building web bundle" to ("Building the web bundle" to "Web paketini derliyor"),
        "Installing dependencies" to ("Installing dependencies" to "Bağımlılıkları kuruyor"),
        "Committing changes" to ("Committing changes" to "Değişiklikleri kaydediyor"),
        "Staging git changes" to ("Staging changes" to "Değişiklikleri hazırlıyor"),
        "Checking git status" to ("Checking git status" to "Git durumuna bakıyor"),
        "Pushing branch" to ("Pushing to the remote" to "Uzak depoya gönderiyor"),
    )

    /** Compact age for a row's time label; [minutes] is never negative. */
    fun compactAge(minutes: Long, locale: HerdallLocale = loc()): String {
        val hours = minutes / 60L
        val days = hours / 24L
        return when (locale) {
            HerdallLocale.EN -> when {
                minutes < 1L -> "now"
                hours < 1L -> "${minutes}m"
                days < 1L -> "${hours}h"
                else -> "${days}d"
            }
            HerdallLocale.TR -> when {
                minutes < 1L -> "şimdi"
                hours < 1L -> "$minutes dk"
                days < 1L -> "$hours sa"
                else -> "$days g"
            }
        }
    }

    fun spokenAge(minutes: Long, locale: HerdallLocale = loc()): String {
        val hours = minutes / 60L
        val days = hours / 24L
        return when (locale) {
            HerdallLocale.EN -> when {
                minutes < 1L -> "just now"
                hours < 1L -> if (minutes == 1L) "1 minute" else "$minutes minutes"
                days < 1L -> if (hours == 1L) "1 hour" else "$hours hours"
                else -> if (days == 1L) "1 day" else "$days days"
            }
            HerdallLocale.TR -> when {
                minutes < 1L -> "az önce"
                hours < 1L -> "$minutes dakika"
                days < 1L -> "$hours saat"
                else -> "$days gün"
            }
        }
    }

    fun plainDuration(totalSeconds: Long, locale: HerdallLocale = loc()): String {
        val minutes = totalSeconds / 60L
        val hours = minutes / 60L
        val restMinutes = minutes % 60L
        val (sec, min, hour) = when (locale) {
            HerdallLocale.EN -> Triple("sec", "min", "h")
            HerdallLocale.TR -> Triple("sn", "dk", "sa")
        }
        return when {
            minutes < 1L -> "$totalSeconds $sec"
            hours < 1L -> "$minutes $min"
            restMinutes == 0L -> "$hours $hour"
            else -> "$hours $hour $restMinutes $min"
        }
    }

    fun agentOnHost(agent: String, host: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "$agent on $host"
        HerdallLocale.TR -> if (host == defaultComputerName(locale)) "$agent, bilgisayarında" else "$agent, $host"
    }

    /** How long something has lasted, as Turkish says it: "5 dakikadır", "2 saattir", "3 gündür". */
    private fun lastingTr(minutes: Long): String {
        val hours = minutes / 60L
        return when {
            hours < 1L -> "$minutes dakikadır"
            hours < 24L -> "$hours saattir"
            else -> "${hours / 24L} gündür"
        }
    }

    /** A session that went quiet: nobody knows whether it finished. */
    fun noNewsFor(minutes: Long, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> if (minutes < 1L) "no news" else "no news for ${compactAge(minutes, locale)}"
        HerdallLocale.TR -> if (minutes < 1L) "haber yok" else "${lastingTr(minutes)} haber yok"
    }

    /** An open session that has not done anything yet. */
    fun idleFor(minutes: Long, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> if (minutes < 1L) "idle" else "idle ${compactAge(minutes, locale)}"
        HerdallLocale.TR -> if (minutes < 1L) "boşta" else "${lastingTr(minutes)} boşta"
    }

    /** "waiting 1m", "working 22m", "failed 9m ago", "finished 12m ago". */
    fun stateWithTime(section: InboxSection, minutes: Long, locale: HerdallLocale = loc()): String {
        val time = compactAge(minutes, locale)
        val isNow = minutes < 1L
        return when (locale) {
            HerdallLocale.EN -> when (section) {
                InboxSection.NEEDS_YOU -> "waiting $time"
                InboxSection.WORKING -> "working $time"
                InboxSection.FAILED -> if (isNow) "failed just now" else "failed $time ago"
                InboxSection.DONE, InboxSection.EARLIER -> if (isNow) "finished just now" else "finished $time ago"
            }
            HerdallLocale.TR -> when (section) {
                InboxSection.NEEDS_YOU -> if (isNow) "az önce sordu" else "${lastingTr(minutes)} bekliyor"
                InboxSection.WORKING -> if (isNow) "az önce başladı" else "${lastingTr(minutes)} çalışıyor"
                InboxSection.FAILED -> if (isNow) "az önce durdu" else "$time önce durdu"
                InboxSection.DONE, InboxSection.EARLIER -> if (isNow) "az önce bitti" else "$time önce bitti"
            }
        }
    }

    /** "on studio-mac" in English, "studio-mac üzerinde" or "bilgisayarında" in Turkish. */
    private fun hostPlace(host: String, locale: HerdallLocale): String = when (locale) {
        HerdallLocale.EN -> "on $host"
        HerdallLocale.TR -> if (host == defaultComputerName(locale)) "bilgisayarında" else "$host üzerinde"
    }

    /** Where the agent asks. [host] is null on the computer itself, where naming it adds nothing. */
    private fun askingPlace(host: String?, inWindow: Boolean, locale: HerdallLocale): String = when (locale) {
        HerdallLocale.EN -> {
            val place = if (inWindow) "in its own window" else "in the terminal"
            if (host == null) place else "$place ${hostPlace(host, locale)}"
        }
        HerdallLocale.TR -> {
            val place = if (inWindow) "kendi penceresinde" else "terminalde"
            when {
                host == null -> place
                inWindow -> "${hostPlace(host, locale)} $place"
                host == defaultComputerName(locale) -> "bilgisayarındaki $place"
                else -> "$host üzerindeki $place"
            }
        }
    }

    fun answerSentence(
        capability: AnswerCapability,
        agent: String,
        host: String?,
        inWindow: Boolean,
        locale: HerdallLocale = loc(),
        switch: HostSwitch = HostSwitch.APP,
    ): String {
        val asking = askingPlace(host, inWindow, locale)
        return when (locale) {
            HerdallLocale.EN -> when (capability) {
                AnswerCapability.ANSWER_HERE -> "You can answer here."
                AnswerCapability.TIMED_OUT -> "Not answered in time. $agent is still asking $asking."
                AnswerCapability.ANSWERED_ELSEWHERE ->
                    if (host == null) "Answered $asking." else "Answered ${hostPlace(host, locale)}."
                AnswerCapability.ONLY_IN_AGENT -> "$agent only takes answers in its own window."
                AnswerCapability.OFF_FOR_THIS_DEVICE ->
                    if (host == null) {
                        "Answering from Herdall is off. You can switch it on in Settings."
                    } else {
                        "Answering from this device is off." +
                            switchHint("it", "gate", host, switch, locale)
                    }
                AnswerCapability.IN_TERMINAL -> "$agent is asking $asking."
            }
            HerdallLocale.TR -> when (capability) {
                AnswerCapability.ANSWER_HERE -> "Buradan cevaplayabilirsin."
                AnswerCapability.TIMED_OUT -> "Zamanında cevaplanmadı. $agent hâlâ $asking cevap bekliyor."
                AnswerCapability.ANSWERED_ELSEWHERE ->
                    if (host == null) {
                        "${sentenceStartTr(asking)} cevaplandı."
                    } else {
                        "${sentenceStartTr(hostPlace(host, locale))} cevaplandı."
                    }
                AnswerCapability.ONLY_IN_AGENT -> "$agent yalnızca kendi penceresinden cevap alıyor."
                AnswerCapability.OFF_FOR_THIS_DEVICE ->
                    if (host == null) {
                        "Herdall'dan cevaplama kapalı. Ayarlar'dan açabilirsin."
                    } else {
                        "Bu cihazdan cevaplama kapalı." + switchHint("it", "gate", host, switch, locale)
                    }
                AnswerCapability.IN_TERMINAL -> "$agent $asking cevap bekliyor."
            }
        }
    }

    /** Capital for our own words at the start of a sentence; a computer's name keeps its case. */
    private fun sentenceStartTr(place: String): String = when {
        place.startsWith("bilgisayarında") -> "Bilgisayarında" + place.removePrefix("bilgisayarında")
        place.startsWith("terminalde") -> "Terminalde" + place.removePrefix("terminalde")
        place.startsWith("kendi") -> "Kendi" + place.removePrefix("kendi")
        else -> place
    }

    private fun switchOnPlaceTr(host: String): String =
        if (host == defaultComputerName(HerdallLocale.TR)) {
            "Bilgisayarındaki Herdall'dan"
        } else {
            "$host üzerindeki Herdall'dan"
        }

    /** Where [what] is switched on, as a sentence after a space; empty when the computer has no switch for it. */
    private fun switchHint(what: String, command: String, host: String, switch: HostSwitch, locale: HerdallLocale) =
        when (switch) {
            HostSwitch.NONE -> ""
            HostSwitch.APP -> when (locale) {
                HerdallLocale.EN -> " You can switch $what on in Herdall ${hostPlace(host, locale)}."
                HerdallLocale.TR -> " ${switchOnPlaceTr(host)} açabilirsin."
            }
            HostSwitch.COMMAND -> when (locale) {
                HerdallLocale.EN -> " You can switch $what on with “herdall $command” ${hostPlace(host, locale)}."
                HerdallLocale.TR -> " ${sentenceStartTr(hostPlace(host, locale))} “herdall $command” komutuyla açabilirsin."
            }
        }

    fun waitsOnHost(host: String?, locale: HerdallLocale = loc()): String? {
        if (host == null) return null
        return when (locale) {
            HerdallLocale.EN -> "This one waits for you ${hostPlace(host, locale)}."
            HerdallLocale.TR -> "Bu istek ${hostPlace(host, locale)} seni bekliyor."
        }
    }

    fun answerHereFor(countdown: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Answer here for $countdown"
        HerdallLocale.TR -> "Buradan cevaplamak için $countdown kaldı"
    }

    fun continuedNotice(agent: String, denied: Boolean, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> if (denied) "Denied. $agent continued." else "$agent continued."
        HerdallLocale.TR -> if (denied) "Reddedildi. $agent devam etti." else "$agent devam etti."
    }

    fun noteBoxLabel(agent: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Note for $agent's next step"
        HerdallLocale.TR -> "Sonraki adım için not yaz"
    }

    fun replyBoxLabel(agent: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Reply to $agent"
        HerdallLocale.TR -> "Yanıtını yaz"
    }

    fun answerBoxLabel(hasOptions: Boolean, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> if (hasOptions) "Another answer" else "Your answer"
        HerdallLocale.TR -> if (hasOptions) "Başka bir cevap" else "Cevabın"
    }

    /** [inTurn] is false for an idle session, where the turn that delivers the note has yet to start. */
    fun noteConfirmation(
        agent: String,
        mode: SteeringMode,
        inTurn: Boolean,
        locale: HerdallLocale = loc(),
    ): String = when (locale) {
        HerdallLocale.EN -> when (mode) {
            SteeringMode.WHISPER -> "$agent gets it at the next step."
            SteeringMode.TURN_END -> if (inTurn) "$agent gets it when this turn ends." else "$agent gets it when its next turn ends."
        }
        HerdallLocale.TR -> when (mode) {
            SteeringMode.WHISPER -> "$agent bunu sonraki adımda alacak."
            SteeringMode.TURN_END -> if (inTurn) "$agent bunu bu tur bitince alacak." else "$agent bunu bir sonraki tur bitince alacak."
        }
    }

    fun answerRequestFirst(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Answer the request first."
        HerdallLocale.TR -> "Önce isteği cevapla."
    }

    fun answerEachQuestion(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Answer each question above."
        HerdallLocale.TR -> "Yukarıdaki her soruyu cevapla."
    }

    fun takesNoNotes(agent: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "$agent does not take notes while it works."
        HerdallLocale.TR -> "$agent çalışırken not kabul etmiyor."
    }

    fun notesOff(
        host: String?,
        locale: HerdallLocale = loc(),
        switch: HostSwitch = HostSwitch.APP,
    ): String = when (locale) {
        HerdallLocale.EN -> if (host == null) {
            "Notes are off. You can switch them on in Settings."
        } else {
            "Notes from this device are off." + switchHint("them", "", host, switch, locale)
        }
        HerdallLocale.TR -> if (host == null) {
            "Notlar kapalı. Ayarlar'dan açabilirsin."
        } else {
            "Bu cihazdan not gönderme kapalı." + switchHint("them", "", host, switch, locale)
        }
    }

    fun repliesOff(
        host: String?,
        locale: HerdallLocale = loc(),
        switch: HostSwitch = HostSwitch.APP,
    ): String = when (locale) {
        HerdallLocale.EN -> if (host == null) {
            "Replies are off. You can switch them on in Settings."
        } else {
            "Replies from this device are off." + switchHint("them", "", host, switch, locale)
        }
        HerdallLocale.TR -> if (host == null) {
            "Yanıtlar kapalı. Ayarlar'dan açabilirsin."
        } else {
            "Bu cihazdan yanıt gönderme kapalı." + switchHint("them", "", host, switch, locale)
        }
    }

    fun openRepliesOff(
        host: String?,
        locale: HerdallLocale = loc(),
        switch: HostSwitch = HostSwitch.APP,
    ): String = when (locale) {
        HerdallLocale.EN -> if (host == null) {
            "Replies to open sessions are off. You can switch them on in Settings."
        } else {
            "Replies to open sessions are off for this phone." + switchHint("them", "replies", host, switch, locale)
        }
        HerdallLocale.TR -> if (host == null) {
            "Açık oturumlara yanıt kapalı. Ayarlar'dan açabilirsin."
        } else {
            "Açık oturumlara yanıt bu telefon için kapalı." + switchHint("them", "replies", host, switch, locale)
        }
    }

    /** The agent could take replies in its open session, but that is switched off on the computer. */
    fun openReplyNeedsSwitch(
        agent: String,
        host: String?,
        locale: HerdallLocale = loc(),
        switch: HostSwitch = HostSwitch.APP,
    ): String = when (locale) {
        HerdallLocale.EN -> if (host != null && switch == HostSwitch.COMMAND) {
            "$agent is still open. To send your reply there, run “herdall replies” ${hostPlace(host, locale)} first."
        } else {
            val herdall = if (host == null) "Herdall" else "Herdall ${hostPlace(host, locale)}"
            "$agent is still open. $herdall can send your reply there once that is switched on."
        }
        HerdallLocale.TR -> if (host != null && switch == HostSwitch.COMMAND) {
            "$agent hâlâ açık. Yanıtını oraya göndermek için önce ${hostPlace(host, locale)} “herdall replies” çalıştır."
        } else {
            val feature = if (host == null) "Bu özellik" else "Bu özellik ${hostPlace(host, locale)}"
            "$agent hâlâ açık. $feature açılınca Herdall yanıtını oraya gönderebilir."
        }
    }

    fun openReplyNeedsRestart(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "This session does not take messages yet. Reply in its window, or open it again once."
        HerdallLocale.TR -> "Bu oturum henüz mesaj almıyor. Penceresinden yanıtla ya da oturumu bir kez yeniden aç."
    }

    fun stoppedByYou(agent: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "You stopped $agent. Type in its window to go on."
        HerdallLocale.TR -> "$agent durduruldu. Devam etmek için penceresine yaz."
    }

    fun cloudName(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Cloud"
        HerdallLocale.TR -> "Bulut"
    }

    fun agentInCloud(agent: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "$agent in the cloud"
        HerdallLocale.TR -> "$agent, bulutta"
    }

    fun replyInCloud(agent: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "$agent runs in the cloud. Open the session there to write to it."
        HerdallLocale.TR -> "$agent bulutta çalışıyor. Yazmak için oturumu orada aç."
    }

    fun answerInCloud(agent: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "$agent runs in the cloud. Open the session there to answer."
        HerdallLocale.TR -> "$agent bulutta çalışıyor. Cevaplamak için oturumu orada aç."
    }

    fun cloudLinkClosed(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Cloud sessions were turned off on another device, so they are gone from this phone too."
        HerdallLocale.TR -> "Bulut oturumları başka bir cihazda kapatıldı, bu yüzden bu telefondan da kalktı."
    }

    fun replyInItsWindow(agent: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "$agent is still open. Reply in its window."
        HerdallLocale.TR -> "$agent hâlâ açık. Penceresinden yanıtla."
    }

    fun cannotContinueHere(agent: String, host: String?, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> if (host == null) {
            "$agent cannot continue from here. Use its own window."
        } else {
            "$agent cannot continue from here. Use it ${hostPlace(host, locale)}."
        }
        HerdallLocale.TR -> if (host == null) {
            "$agent buradan devam edemez. Kendi penceresinden devam et."
        } else {
            "$agent buradan devam edemez. " +
                (if (host == defaultComputerName(locale)) "Bilgisayarından" else "$host üzerinden") + " devam et."
        }
    }

    fun planLaunched(agent: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "${agent.replaceFirstChar { it.uppercase() }} is writing a read-only plan on your computer."
        HerdallLocale.TR -> "$agent bilgisayarında salt okunur bir plan hazırlıyor."
    }

    fun hitUsageLimitSentence(agent: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "$agent hit its usage limit."
        HerdallLocale.TR -> "$agent kullanım sınırına ulaştı."
    }

    /** "at 16:40", "tomorrow at 09:00"; Turkish "16:40 saatinde", "yarın 09:00 saatinde". */
    private fun resetMoment(day: String?, time: String, locale: HerdallLocale): String = when (locale) {
        HerdallLocale.EN -> if (day == null) "at $time" else "$day at $time"
        HerdallLocale.TR -> if (day == null) "$time saatinde" else "$day $time saatinde"
    }

    fun limitWait(day: String?, time: String, locale: HerdallLocale = loc()): String {
        val moment = resetMoment(day, time, locale)
        return when (locale) {
            HerdallLocale.EN ->
                "The limit resets $moment. Claude usually continues by itself then if you leave it open."
            HerdallLocale.TR ->
                "Sınır $moment yenilenir. Açık bırakırsan Claude genellikle kendisi devam eder."
        }
    }

    fun limitHandOff(day: String?, time: String, locale: HerdallLocale = loc()): String {
        val moment = resetMoment(day, time, locale)
        return when (locale) {
            HerdallLocale.EN -> "The limit resets $moment."
            HerdallLocale.TR -> "Sınır $moment yenilenir."
        }
    }

    fun limitHandoffWarning(day: String?, time: String, locale: HerdallLocale = loc()): String {
        val moment = resetMoment(day, time, locale)
        return when (locale) {
            HerdallLocale.EN ->
                "Press Esc in Claude or close it first. Otherwise it continues $moment and both agents change the same files."
            HerdallLocale.TR ->
                "Önce Claude'da Esc'e bas ya da pencereyi kapat. Yoksa $moment kendisi devam eder ve iki ajan aynı dosyaları değiştirir."
        }
    }

    /** The same agent again, as a row of its own. */
    fun newSession(agent: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "New $agent session"
        HerdallLocale.TR -> "Yeni $agent oturumu"
    }

    /** Inside a sentence. Turkish keeps the capital: there the name always comes first. */
    fun newSessionInSentence(agent: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "a new $agent session"
        HerdallLocale.TR -> newSession(agent, locale)
    }

    fun continueWithAnother(agent: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "$agent hit its usage limit. Continue with another agent."
        HerdallLocale.TR -> "$agent kullanım sınırına ulaştı. Başka bir ajanla devam et."
    }

    fun percent(value: Int, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "$value%"
        HerdallLocale.TR -> "%$value"
    }

    fun percentLeft(value: Int, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "$value% left"
        HerdallLocale.TR -> "%$value kaldı"
    }

    fun updatedAgo(time: String, locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Updated $time ago"
        HerdallLocale.TR -> "$time önce güncellendi"
    }

    fun noLimitData(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "No limit data"
        HerdallLocale.TR -> "Sınır bilgisi yok"
    }

    fun limitReached(locale: HerdallLocale = loc()): String = when (locale) {
        HerdallLocale.EN -> "Limit reached"
        HerdallLocale.TR -> "Sınıra ulaştı"
    }

    fun limitWindowTitle(
        label: String,
        period: String?,
        isSpend: Boolean,
        locale: HerdallLocale = loc(),
    ): String {
        val clean = label.trim()
        val tr = locale == HerdallLocale.TR
        if (isSpend) {
            return when (period?.trim()?.lowercase()) {
                "monthly" -> if (tr) "Aylık harcama" else "Monthly spend"
                "weekly" -> if (tr) "Haftalık harcama" else "Weekly spend"
                "daily" -> if (tr) "Günlük harcama" else "Daily spend"
                else -> if (tr) "Harcama sınırı" else "Spend limit"
            }
        }
        return when (clean.lowercase()) {
            "5h" -> if (tr) "5 saatlik" else "5-hour"
            "7d" -> if (tr) "Haftalık" else "Weekly"
            "24h", "1d" -> if (tr) "Günlük" else "Daily"
            "30d" -> if (tr) "Aylık" else "Monthly"
            "", "quota" -> if (tr) "Sınır" else "Limit"
            else -> clean
        }
    }

    // endregion
}
