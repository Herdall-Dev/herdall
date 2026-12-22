package dev.herdall.shared.i18n

import dev.herdall.shared.util.PlatformLock

enum class HerdallLocale {
    EN,
    TR;

    companion object {
        fun fromLanguageTag(tag: String?): HerdallLocale {
            val clean = tag?.trim()?.lowercase().orEmpty()
            return if (clean == "tr" || clean.startsWith("tr-") || clean.startsWith("tr_")) {
                TR
            } else {
                EN
            }
        }
    }
}

internal expect fun systemLanguageCode(): String

object HerdallLocalization {
    private val lock = PlatformLock()
    private var overrideLocale: HerdallLocale? = null

    fun currentLocale(): HerdallLocale = lock.withLock {
        overrideLocale ?: HerdallLocale.fromLanguageTag(systemLanguageCode())
    }

    /** Optional app-level or test override (pass null to follow system locale). */
    fun setLocaleOverride(locale: HerdallLocale?) = lock.withLock {
        overrideLocale = locale
    }
}
