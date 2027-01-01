package dev.herdall.android.service

import android.content.Context
import com.google.firebase.FirebaseApp
import com.google.firebase.crashlytics.FirebaseCrashlytics
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** What happens with the report of a crash. */
enum class CrashReportAnswer { SEND, ALWAYS_SEND, DELETE }

/** Where crash reports are kept and sent from. */
interface CrashReportSender {
    fun setAutomatic(enabled: Boolean)
    fun checkForUnsent(onResult: (Boolean) -> Unit)
    fun send()
    fun delete()
}

/**
 * Crash reports leave the phone only with a yes: once for each report, or for all with the switch in
 * Settings. Until then they lie in the app's own files. No user id, key or log line is ever added,
 * because those could name a session or a computer.
 */
class CrashReports internal constructor(
    private val sender: CrashReportSender?,
    isEnabled: Boolean,
    private val save: (Boolean) -> Unit,
) {
    /** False in a build without a Firebase configuration; there is nothing to offer then. */
    val isAvailable: Boolean = sender != null

    private val _enabled = MutableStateFlow(isEnabled)
    val enabled: StateFlow<Boolean> = _enabled.asStateFlow()

    /** A report of an earlier run waits for an answer. */
    private val _asks = MutableStateFlow(false)
    val asks: StateFlow<Boolean> = _asks.asStateFlow()

    init {
        sender?.setAutomatic(isEnabled)
        if (!isEnabled) sender?.checkForUnsent { found -> _asks.value = found && !_enabled.value }
    }

    fun setEnabled(enabled: Boolean) {
        _enabled.value = enabled
        save(enabled)
        sender?.setAutomatic(enabled)
        if (enabled) _asks.value = false
    }

    fun answer(answer: CrashReportAnswer) {
        _asks.value = false
        when (answer) {
            CrashReportAnswer.SEND -> sender?.send()
            CrashReportAnswer.ALWAYS_SEND -> setEnabled(true)
            CrashReportAnswer.DELETE -> sender?.delete()
        }
    }

    companion object {
        private const val KEY_ENABLED = "crash_reports_enabled"

        fun create(context: Context): CrashReports {
            val prefs = context.getSharedPreferences("herdall_prefs", Context.MODE_PRIVATE)
            return CrashReports(
                sender = firebaseSender(context),
                isEnabled = prefs.getBoolean(KEY_ENABLED, false),
                save = { prefs.edit().putBoolean(KEY_ENABLED, it).apply() },
            )
        }

        private fun firebaseSender(context: Context): CrashReportSender? = runCatching {
            if (FirebaseApp.getApps(context).isEmpty()) return null
            FirebaseSender(FirebaseCrashlytics.getInstance())
        }.getOrNull()
    }
}

private class FirebaseSender(private val crashlytics: FirebaseCrashlytics) : CrashReportSender {
    override fun setAutomatic(enabled: Boolean) = crashlytics.setCrashlyticsCollectionEnabled(enabled)

    override fun checkForUnsent(onResult: (Boolean) -> Unit) {
        crashlytics.checkForUnsentReports().addOnSuccessListener { onResult(it == true) }
    }

    override fun send() = crashlytics.sendUnsentReports()
    override fun delete() = crashlytics.deleteUnsentReports()
}
