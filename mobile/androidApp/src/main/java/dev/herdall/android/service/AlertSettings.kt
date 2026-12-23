package dev.herdall.android.service

import android.content.Context
import android.content.SharedPreferences
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** What this phone tells its owner about. Applies to alerts from the stream and from FCM. */
data class AlertSettings(
    val needsYou: Boolean = true,
    val failed: Boolean = true,
    val done: Boolean = true,
    val limits: Boolean = true,
    /** Alerts say that something happened, but not what or where. */
    val hideDetails: Boolean = false,
)

class AlertSettingsStore(context: Context) {
    private val prefs: SharedPreferences = context.getSharedPreferences("herdall_prefs", Context.MODE_PRIVATE)
    private val _state = MutableStateFlow(
        AlertSettings(
            needsYou = prefs.getBoolean(KEY_NEEDS_YOU, true),
            failed = prefs.getBoolean(KEY_FAILED, true),
            done = prefs.getBoolean(KEY_DONE, true),
            limits = prefs.getBoolean(KEY_LIMITS, true),
            hideDetails = prefs.getBoolean(KEY_HIDE_DETAILS, false),
        ),
    )
    val state: StateFlow<AlertSettings> = _state.asStateFlow()

    fun update(change: (AlertSettings) -> AlertSettings) {
        val next = change(_state.value)
        _state.value = next
        prefs.edit()
            .putBoolean(KEY_NEEDS_YOU, next.needsYou)
            .putBoolean(KEY_FAILED, next.failed)
            .putBoolean(KEY_DONE, next.done)
            .putBoolean(KEY_LIMITS, next.limits)
            .putBoolean(KEY_HIDE_DETAILS, next.hideDetails)
            .apply()
    }

    private companion object {
        const val KEY_NEEDS_YOU = "alert_needs_you"
        const val KEY_FAILED = "alert_failed"
        const val KEY_DONE = "alert_done"
        const val KEY_LIMITS = "alert_limits"
        const val KEY_HIDE_DETAILS = "alert_hide_details"
    }
}
