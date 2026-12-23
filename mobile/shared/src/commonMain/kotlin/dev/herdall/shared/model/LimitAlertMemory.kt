package dev.herdall.shared.model

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlin.math.abs

/**
 * Two computers on one account both warn about the same limit. The first alert rings, the second only
 * replaces it. The same rule as in the iPhone's notification extension, which knows [limit] only as the
 * second part of the alert's id.
 */
class LimitAlertMemory(saved: String? = null) {
    @Serializable
    private data class Seen(val limit: String, val resetsAtMs: Long? = null, val alertedAtMs: Long)

    private var seen: List<Seen> = saved
        ?.let { runCatching { json.decodeFromString<List<Seen>>(it) }.getOrNull() }
        .orEmpty()

    /**
     * True when this alert may ring. False when one for the same limit and period already did; then it
     * replaces that one without sound or vibration. [limit] is agent and window, never the computer.
     */
    fun rings(limit: String, resetsAtMs: Long?, nowMs: Long): Boolean {
        val resets = resetsAtMs?.takeIf { it > 0L }
        seen = seen.filter { (it.resetsAtMs ?: it.alertedAtMs) + TOLERANCE_MS >= nowMs || it.alertedAtMs + TOLERANCE_MS >= nowMs }
        val known = seen.firstOrNull { it.limit == limit && it.isSamePeriod(resets, nowMs) }
        if (known == null) {
            seen = (seen + Seen(limit, resets, nowMs)).takeLast(MAX_SEEN)
            return true
        }
        if (known.resetsAtMs == null && resets != null) {
            seen = seen.map { if (it === known) it.copy(resetsAtMs = resets) else it }
        }
        return false
    }

    /** To keep across restarts; give it back to the constructor. Holds no name of a computer or project. */
    fun save(): String = json.encodeToString(seen)

    private fun Seen.isSamePeriod(resets: Long?, nowMs: Long): Boolean =
        if (resets != null && resetsAtMs != null) abs(resets - resetsAtMs) <= TOLERANCE_MS
        else abs(nowMs - alertedAtMs) <= TOLERANCE_MS

    companion object {
        /** Computers round and refresh a reset time differently, so it is never compared exactly. */
        const val TOLERANCE_MS = 30L * 60_000L
        private const val MAX_SEEN = 40
        private val json = Json { ignoreUnknownKeys = true }

        fun limitOf(agent: String?, window: String?): String =
            "${agent?.trim()?.lowercase().orEmpty()}.${window?.trim()?.lowercase().orEmpty()}"
    }
}
