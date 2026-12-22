package dev.herdall.shared.i18n

import java.util.Locale

internal actual fun systemLanguageCode(): String = Locale.getDefault().toLanguageTag()
