package dev.herdall.shared.i18n

import platform.Foundation.NSLocale
import platform.Foundation.preferredLanguages

internal actual fun systemLanguageCode(): String =
    (NSLocale.preferredLanguages.firstOrNull() as? String) ?: "en"
