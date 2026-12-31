package dev.herdall.shared.cloud

import dev.herdall.shared.a2ui.CreateSurfacePayload
import dev.herdall.shared.a2ui.A2uiMessage
import dev.herdall.shared.a2ui.MISSION_CONTROL_SURFACE_ID
import dev.herdall.shared.a2ui.SESSION_DETAIL_SURFACE_PREFIX
import dev.herdall.shared.model.AttentionItem
import dev.herdall.shared.model.CloudAccess
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.longOrNull

/** A machine repeats a working session every 2 minutes, so a longer silence means it is gone (`SILENT_MS`). */
internal const val CLOUD_SILENT_MS = 6 * 60_000L

/** `CLOUD_VISIBLE_MS` in src/engine.rs. */
internal const val CLOUD_VISIBLE_MS = 24 * 60 * 60_000L

/**
 * Where the maker of an agent shows its cloud sessions, as `session_pages` in src/cloud/mod.rs has it.
 * The machine writes the address and the user is asked to open it in the session's agent, so it can
 * only lead there.
 */
private val SESSION_PAGES = mapOf(
    "claude" to Regex("https://claude\\.ai/code/[A-Za-z0-9_-]+"),
    "grok" to Regex("https://cursor\\.com/agents/[A-Za-z0-9_-]+"),
    "devin" to Regex("https://app\\.devin\\.ai/sessions/[A-Za-z0-9_-]+"),
)

/**
 * The sessions of one cloud board as this phone lists them. Does for the phone what the daemon does
 * for the computer (`adopt_session` and `mark_silent` in src/cloud/mod.rs).
 */
internal class CloudSessions(private val board: CloudBoard) {
    private class Entry(val key: String, val atMs: Long, val session: JsonObject)

    private val entries = mutableMapOf<String, Entry>()

    /** Takes one sealed item. An unreadable one changes nothing, so a newer machine cannot break the list. */
    fun put(slot: String, seq: Long, atMs: Long, sealed: String) {
        val plain = board.open(CloudItemKind.SESSION, slot, seq, sealed) ?: return
        val item = runCatching { json.parseToJsonElement(plain.decodeToString()) as JsonObject }.getOrNull() ?: return
        val session = item["session"] as? JsonObject
        if (session == null) {
            entries.remove(slot)
            return
        }
        val key = session.text("session_key") ?: return
        // A machine may only write under the session's own name, so it can never cover another one.
        if (board.slot(CloudItemKind.SESSION, key) != slot) return
        entries[slot] = Entry(key, atMs, adopt(session, item.text("url")))
    }

    fun remove(slot: String) {
        entries.remove(slot)
    }

    fun removeSession(sessionKey: String) = remove(board.slot(CloudItemKind.SESSION, sessionKey))

    fun keepOnly(slots: Set<String>) {
        entries.keys.retainAll(slots)
    }

    /** The list, as the message a computer would send. */
    fun missionMessage(access: CloudAccess, hostName: String, nowMs: Long): String {
        val sessions = entries.values
            .map { it.key to shown(it, access, nowMs) }
            .filter { (key, session) ->
                key in access.pinned || nowMs - (session.number("last_event_at_ms") ?: 0L) <= CLOUD_VISIBLE_MS
            }
        val model = mapOf(
            "host" to JsonObject(mapOf("name" to JsonPrimitive(hostName))),
            "attention" to attention(sessions.map { (_, session) -> session }),
            "sessions" to JsonObject(sessions.toMap()),
        )
        return message(MISSION_CONTROL_SURFACE_ID, model)
    }

    /**
     * Who needs the user, as `compute_attention` in src/a2ui/projector.rs lists it. Status and time have
     * to be those of the machine's push (`alert_since_ms`), or the phone would alert twice.
     */
    private fun attention(sessions: List<JsonObject>): JsonElement {
        val items = sessions
            .mapNotNull { runCatching { json.decodeFromJsonElement(SessionSnapshot.serializer(), it) }.getOrNull() }
            .filter { it.status.isAttentionRequired }
            .map { s ->
                AttentionItem(
                    sessionKey = s.sessionKey,
                    agent = s.agent.wireName,
                    projectName = s.projectName,
                    status = s.status,
                    headline = s.stageCaptionLine,
                    detail = s.digest?.detail ?: s.waiting?.messagePreview,
                    sinceMs = s.waiting?.sinceMs ?: s.statusChangedAtMs,
                    muted = s.muted,
                )
            }
            .sortedWith(
                compareBy<AttentionItem> { it.muted }
                    .thenBy { it.status != SessionStatus.WAITING_INPUT }
                    .thenByDescending { it.sinceMs }
                    .thenBy { it.sessionKey },
            )
        return json.encodeToJsonElement(ListSerializer(AttentionItem.serializer()), items)
    }

    /** The page of one session. The board keeps no events, only the last state. */
    fun detailMessage(sessionKey: String, access: CloudAccess, nowMs: Long): String? {
        val entry = entries.values.firstOrNull { it.key == sessionKey } ?: return null
        return message("$SESSION_DETAIL_SURFACE_PREFIX$sessionKey", mapOf("session" to shown(entry, access, nowMs)))
    }

    private fun shown(entry: Entry, access: CloudAccess, nowMs: Long): JsonObject {
        val fields = entry.session.toMutableMap()
        fields["pinned"] = JsonPrimitive(entry.key in access.pinned)
        fields["muted"] = JsonPrimitive(entry.key in access.muted)
        // One that waits for the user still does: a machine pauses while nobody answers.
        if (entry.session.text("status") == "running" && nowMs - entry.atMs > CLOUD_SILENT_MS) {
            fields["status"] = JsonPrimitive("stale")
            fields -= listOf("active_tools", "active_subagents")
        }
        return JsonObject(fields)
    }

    /** Takes out everything that would need the machine: nobody can answer, reply or open files there. */
    private fun adopt(session: JsonObject, url: String?): JsonObject {
        val fields = (session - DROPPED).toMutableMap()
        (session["waiting"] as? JsonObject)?.let { fields["waiting"] = JsonObject(it - "gate") }
        // An honest machine leaves the address out. One that is there could lead anywhere.
        (session["pull_request"] as? JsonObject)?.let { fields["pull_request"] = JsonObject(it - "url") }
        fields["reply_route"] = JsonPrimitive("cloud")
        fields["cloud"] = JsonObject(
            url?.takeIf { it.length <= 300 && SESSION_PAGES[session.text("agent")]?.matches(it) == true }
                ?.let { mapOf("url" to JsonPrimitive(it)) }.orEmpty(),
        )
        // The machine pauses a few minutes after a turn, and that ends the session there. The next
        // message brings it back, so for the user it is a finished turn.
        if (session.text("status") == "ended") fields["status"] = JsonPrimitive("idle")
        return JsonObject(fields)
    }

    private fun message(surfaceId: String, model: Map<String, JsonElement>): String = json.encodeToString(
        A2uiMessage.serializer(),
        A2uiMessage(createSurface = CreateSurfacePayload(surfaceId, "herdall", dataModel = JsonObject(model))),
    )

    companion object {
        val json = Json {
            ignoreUnknownKeys = true
            encodeDefaults = true
            coerceInputValues = true
        }
        private val DROPPED = setOf(
            "active_allow_rules", "last_gate_fallback", "pending_steering_count", "brake_pending", "watched", "kept_open",
        )
    }
}

internal fun JsonObject.text(name: String): String? = (get(name) as? JsonPrimitive)?.contentOrNull
internal fun JsonObject.number(name: String): Long? = (get(name) as? JsonPrimitive)?.longOrNull
