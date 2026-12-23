package dev.herdall.android.service

import android.content.Context
import androidx.core.content.edit
import dev.herdall.shared.model.LimitAlertMemory

internal enum class LimitAlertEffect { RING, REPLACE_QUIETLY, NONE }

/**
 * Which limit alerts this phone already had, also after its process was killed. Two computers on one
 * account both warn about the same limit: the first alert rings, the second quietly takes its place.
 */
internal class LimitAlerts(
    private val read: (key: String) -> String?,
    private val write: (Map<String, String>) -> Unit,
) {
    private val memory by lazy { LimitAlertMemory(read(KEY_LIMITS)) }
    private var arrived: List<String>? = null

    /** [id] is the same only when one alert arrives twice; [limit] is the same on every computer. */
    fun effectOf(id: String, limit: String, resetsAtMs: Long?, nowMs: Long): LimitAlertEffect {
        val known = arrived ?: read(KEY_IDS).orEmpty().split('\n').filter { it.isNotEmpty() }
        if (id in known) return LimitAlertEffect.NONE
        val next = (known + id).takeLast(MAX_IDS)
        arrived = next
        val rings = memory.rings(limit, resetsAtMs, nowMs)
        write(mapOf(KEY_IDS to next.joinToString("\n"), KEY_LIMITS to memory.save()))
        return if (rings) LimitAlertEffect.RING else LimitAlertEffect.REPLACE_QUIETLY
    }

    companion object {
        const val KEY_IDS = "limit_alert_ids"
        const val KEY_LIMITS = "limit_alerts"
        const val MAX_IDS = 20

        fun of(context: Context): LimitAlerts {
            val prefs = context.getSharedPreferences("herdall_prefs", Context.MODE_PRIVATE)
            return LimitAlerts(
                read = { prefs.getString(it, null) },
                // On disk before it returns: Android may end the process as soon as the push is handled.
                write = { values -> prefs.edit(commit = true) { values.forEach { (key, value) -> putString(key, value) } } },
            )
        }
    }
}
