package dev.herdall.shared.model

import dev.herdall.shared.a2ui.MissionControlUiState

enum class LiveSurfacePhase {
    RUNNING,
    WAITING,
    ERROR,
    COMPLETED;

    val wireName: String
        get() = when (this) {
            RUNNING -> "running"
            WAITING -> "waiting"
            ERROR -> "error"
            COMPLETED -> "completed"
        }
}

data class SessionDeepLinkTarget(
    val sessionKey: String,
    val hostId: String? = null,
    val gateId: String? = null,
)

/** One session on the Lock Screen or the home screen, with the same words as its row in the list. */
data class LiveSurfaceItem(
    val sessionKey: String,
    val section: InboxSection,
    val title: String,
    val line: String,
    val sinceMs: Long,
    val deepLinkUri: String,
    /** Set while a request can still be handed back to the computer. */
    val gateId: String? = null,
    val payloadDigest: String? = null,
    val expiresAtMs: Long? = null,
)

/**
 * What the Live Activity and the widgets show: how many sessions need you, failed or work, and whose
 * move is next. Built from the sections of the list, so numbers and words always agree with it.
 * Muted sessions are left out.
 */
data class LiveSurfaceSnapshot(
    val hostName: String,
    val hostId: String?,
    val phase: LiveSurfacePhase,
    val needsYou: Int,
    val failed: Int,
    val working: Int,
    /** Never empty; the first one is what the surface is about. */
    val items: List<LiveSurfaceItem>,
) {
    val first: LiveSurfaceItem
        get() = items.first()
}

object LiveSurfaceProjector {
    private const val HEX_DIGITS = "0123456789ABCDEF"
    private const val SESSION_LINK_PREFIX = "herdall://session"
    private const val MAX_ITEMS = 3

    // A Live Activity state may take 4 KB in all.
    private const val MAX_TITLE = 80
    private const val MAX_LINE = 140

    fun percentEncodeQueryValue(raw: String): String {
        val bytes = raw.encodeToByteArray()
        val sb = StringBuilder(bytes.size)
        for (b in bytes) {
            val ch = b.toInt() and 0xFF
            val isUnreserved =
                (ch in 'A'.code..'Z'.code) ||
                    (ch in 'a'.code..'z'.code) ||
                    (ch in '0'.code..'9'.code) ||
                    ch == '-'.code ||
                    ch == '_'.code ||
                    ch == '.'.code ||
                    ch == '~'.code
            if (isUnreserved) {
                sb.append(ch.toChar())
            } else {
                sb.append('%')
                sb.append(HEX_DIGITS[(ch ushr 4) and 0x0F])
                sb.append(HEX_DIGITS[ch and 0x0F])
            }
        }
        return sb.toString()
    }

    fun percentDecodeQueryValue(encoded: String): String {
        val out = ArrayList<Byte>(encoded.length)
        var i = 0
        while (i < encoded.length) {
            val c = encoded[i]
            if (c == '%' && i + 2 < encoded.length) {
                val hi = hexVal(encoded[i + 1])
                val lo = hexVal(encoded[i + 2])
                if (hi >= 0 && lo >= 0) {
                    out.add(((hi shl 4) or lo).toByte())
                    i += 3
                    continue
                }
            }
            if (c == '+') {
                out.add(' '.code.toByte())
                i += 1
            } else {
                val chBytes = c.toString().encodeToByteArray()
                for (b in chBytes) out.add(b)
                i += 1
            }
        }
        return out.toByteArray().decodeToString()
    }

    fun sessionDeepLinkUri(
        sessionKey: String,
        roomId: String? = null,
        gateId: String? = null,
    ): String {
        val sb = StringBuilder("$SESSION_LINK_PREFIX?key=${percentEncodeQueryValue(sessionKey)}")
        val cleanRid = roomId?.trim()?.takeIf { it.isNotEmpty() }
        if (cleanRid != null) {
            sb.append("&rid=").append(percentEncodeQueryValue(cleanRid))
        }
        val cleanGate = gateId?.trim()?.takeIf { it.isNotEmpty() }
        if (cleanGate != null) {
            sb.append("&gate=").append(percentEncodeQueryValue(cleanGate))
        }
        return sb.toString()
    }

    fun parseSessionDeepLink(rawUri: String): SessionDeepLinkTarget? {
        val trimmed = rawUri.trim()
        if (!trimmed.startsWith(SESSION_LINK_PREFIX, ignoreCase = true)) return null
        val qIndex = trimmed.indexOf('?')
        if (qIndex < 0 || qIndex + 1 >= trimmed.length) return null
        val query = trimmed.substring(qIndex + 1).substringBefore('#')
        var key: String? = null
        var hostId: String? = null
        var gateId: String? = null
        for (part in query.split('&')) {
            val eq = part.indexOf('=')
            if (eq <= 0) continue
            val name = part.substring(0, eq)
            val decoded = percentDecodeQueryValue(part.substring(eq + 1)).trim()
            if (decoded.isEmpty()) continue
            when (name) {
                "key" -> key = decoded
                "rid", "host_id" -> if (hostId == null) hostId = decoded
                "gate", "gate_id" -> if (gateId == null) gateId = decoded
            }
        }
        val resolvedKey = key ?: return null
        return SessionDeepLinkTarget(sessionKey = resolvedKey, hostId = hostId, gateId = gateId)
    }

    fun parseSessionDeepLinkKey(rawUri: String): String? =
        parseSessionDeepLink(rawUri)?.sessionKey

    /**
     * Null when nothing needs attention or works. [lastActiveSessionKey] is the session the surface was
     * about before: once everything is quiet, its result is shown as [LiveSurfacePhase.COMPLETED].
     * [canAnswer] is `HostCapabilities.canApprove`; the computer takes a request back only from a phone
     * that may answer.
     */
    fun project(
        mission: MissionControlUiState,
        hostName: String,
        nowMs: Long,
        lastActiveSessionKey: String? = null,
        hostId: String? = null,
        canAnswer: Boolean = false,
    ): LiveSurfaceSnapshot? {
        // Seen results only move finished sessions, and those are not counted here.
        val groups = mission.inboxSections(emptyMap(), nowMs)
        fun rows(section: InboxSection) =
            groups.firstOrNull { it.section == section }?.rows.orEmpty().filterNot { it.isMuted }

        val needsYou = rows(InboxSection.NEEDS_YOU)
        val failed = rows(InboxSection.FAILED)
        val working = rows(InboxSection.WORKING)
        val active = needsYou + failed + working
        val shown = active.ifEmpty {
            (rows(InboxSection.DONE) + rows(InboxSection.EARLIER))
                .filter { it.sessionKey == lastActiveSessionKey && !it.session.keptOpen }
        }
        if (shown.isEmpty()) return null

        return LiveSurfaceSnapshot(
            hostName = hostDisplayName(hostName, mission.host.name),
            hostId = hostId,
            phase = when (shown.first().section) {
                InboxSection.NEEDS_YOU -> LiveSurfacePhase.WAITING
                InboxSection.FAILED -> LiveSurfacePhase.ERROR
                InboxSection.WORKING -> LiveSurfacePhase.RUNNING
                InboxSection.DONE, InboxSection.EARLIER -> LiveSurfacePhase.COMPLETED
            },
            needsYou = needsYou.size,
            failed = failed.size,
            working = working.size,
            items = shown.take(MAX_ITEMS).map { item(it, hostId, nowMs, canAnswer) },
        )
    }

    private fun item(row: InboxRow, hostId: String?, nowMs: Long, canAnswer: Boolean): LiveSurfaceItem {
        val gate = row.session.waiting?.gate
        val open = gate?.takeIf { canAnswer && it.remoteAllowed && it.expiresAtMs !in 1L..nowMs }
        return LiveSurfaceItem(
            sessionKey = row.sessionKey,
            section = row.section,
            title = row.title.shortenedTo(MAX_TITLE),
            line = row.line.shortenedTo(MAX_LINE),
            sinceMs = row.sinceMs,
            deepLinkUri = sessionDeepLinkUri(row.sessionKey, hostId, gate?.gateId),
            gateId = open?.gateId,
            payloadDigest = open?.payloadDigest,
            expiresAtMs = gate?.expiresAtMs?.takeIf { it > 0L },
        )
    }

    private fun hexVal(c: Char): Int = when (c) {
        in '0'..'9' -> c.code - '0'.code
        in 'a'..'f' -> c.code - 'a'.code + 10
        in 'A'..'F' -> c.code - 'A'.code + 10
        else -> -1
    }
}

fun percentEncodeQueryValue(raw: String): String =
    LiveSurfaceProjector.percentEncodeQueryValue(raw)

fun parseSessionDeepLinkKey(rawUri: String): String? =
    LiveSurfaceProjector.parseSessionDeepLinkKey(rawUri)

fun parseSessionDeepLink(rawUri: String): SessionDeepLinkTarget? =
    LiveSurfaceProjector.parseSessionDeepLink(rawUri)
