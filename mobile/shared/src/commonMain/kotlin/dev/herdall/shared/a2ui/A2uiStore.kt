package dev.herdall.shared.a2ui

import dev.herdall.shared.model.AgentQuota
import dev.herdall.shared.model.AttentionItem
import dev.herdall.shared.model.CanonicalEvent
import dev.herdall.shared.model.DailyFlightLog
import dev.herdall.shared.model.HostInfo
import dev.herdall.shared.model.InboxItem
import dev.herdall.shared.model.InboxTier
import dev.herdall.shared.model.Milestone
import dev.herdall.shared.model.MissionSummary
import dev.herdall.shared.model.ProjectSessionGroup
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.hasUnseenOutcome
import dev.herdall.shared.model.isLowRiskInlineEligible
import dev.herdall.shared.util.PlatformLock
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.longOrNull

data class MissionControlUiState(
    val host: HostInfo = HostInfo(),
    val summary: MissionSummary = MissionSummary(),
    val attention: List<AttentionItem> = emptyList(),
    val sessions: Map<String, SessionSnapshot> = emptyMap(),
    val order: List<String> = emptyList(),
    val quotas: List<AgentQuota> = emptyList(),
    val flightLog: DailyFlightLog = DailyFlightLog(),
    val isInitialLoaded: Boolean = false,
) {
    fun visibleQuotas(nowMs: Long): List<AgentQuota> =
        quotas.mapNotNull { q ->
            val active = q.visibleWindows(nowMs)
            if (active.isEmpty()) null else q.copy(windows = active)
        }
    val orderedSessions: List<SessionSnapshot>
        get() {
            val byOrder = order.mapNotNull { sessions[it] }
            val seen = order.toHashSet()
            val remainder = sessions.values
                .filter { it.sessionKey !in seen }
                .sortedWith(
                    compareByDescending<SessionSnapshot> { it.pinned }
                        .thenBy { it.status.priority }
                        .thenByDescending { it.lastEventAtMs }
                )
            return byOrder + remainder
        }

    /**
     * Sessions grouped by repository (`repo_root` ?: `project_root` ?: `project_name`), so linked
     * worktrees of one repo share a group and unrelated repos with the same folder name do not.
     * Within a group, sessions are ordered by branch (stable, so ties keep [orderedSessions] order).
     */
    val groupedByProject: List<ProjectSessionGroup>
        get() {
            val grouped = orderedSessions.groupBy { it.repoGroupKey }
            return grouped.entries
                .map { (key, list) ->
                    ProjectSessionGroup(
                        projectName = list.first().repoGroupTitle,
                        sessions = list.sortedWith(
                            compareBy(nullsLast()) { s: SessionSnapshot -> s.branchLabel?.lowercase() }
                        ),
                        groupKey = key,
                    )
                }
                .sortedWith(
                    compareByDescending<ProjectSessionGroup> { g -> g.sessions.any { it.pinned } }
                        .thenBy { g -> g.sessions.minOfOrNull { it.status.priority } ?: 99 }
                        .thenByDescending { g -> g.sessions.maxOfOrNull { it.lastEventAtMs } ?: 0L }
                )
        }

    val stageSessions: List<SessionSnapshot>
        get() {
            val live = orderedSessions.filter {
                it.status == SessionStatus.WAITING_INPUT ||
                    it.status == SessionStatus.RUNNING ||
                    it.status == SessionStatus.IDLE ||
                    (it.status == SessionStatus.ENDED && it.run != null) ||
                    it.pinned
            }
            val pool = if (live.isNotEmpty()) live else orderedSessions
            return pool.sortedWith(
                compareByDescending<SessionSnapshot> { it.status == SessionStatus.WAITING_INPUT && !it.muted }
                    .thenByDescending { it.pinned }
                    .thenByDescending { it.status == SessionStatus.RUNNING }
                    .thenBy { it.status.priority }
                    .thenByDescending { it.lastEventAtMs }
            )
        }

    val alertSessions: List<SessionSnapshot>
        get() = orderedSessions
            .filter { it.status == SessionStatus.WAITING_INPUT || it.status == SessionStatus.ERROR }
            .sortedWith(
                compareBy<SessionSnapshot> { if (it.status == SessionStatus.WAITING_INPUT) 0 else 1 }
                    .thenByDescending { it.lastEventAtMs }
            )

    val dismissibleErrorSessions: List<SessionSnapshot>
        get() = alertSessions.filter { it.canDismiss }

    val hasUnmutedWaitingAlert: Boolean
        get() = alertSessions.any { it.status == SessionStatus.WAITING_INPUT && !it.muted }

    /**
     * Phase 2 Decision Inbox projection (single active host):
     * Tier 1: [SessionStatus.WAITING_INPUT]
     * Tier 2: [SessionStatus.ERROR] or active proactive handoff signal (fixes F02 drop bug)
     * Tier 3: Completed/idle sessions with unseen outcome ([hasUnseenOutcome])
     *
     * Stably ordered by tier -> pinned -> oldest waiting/event timestamp -> sessionKey so cards
     * never jump under the user's thumb when newer requests arrive.
     */
    fun inboxItems(
        seenOutcomes: Map<String, Long> = emptyMap(),
        nowMs: Long = 0L,
    ): List<InboxItem> {
        val items = ArrayList<InboxItem>()
        val claimed = HashSet<String>()

        for (session in orderedSessions) {
            if (session.status == SessionStatus.WAITING_INPUT) {
                items += InboxItem(
                    session = session,
                    tier = InboxTier.WAITING_DECISION,
                    inlineLowRiskEligible = isLowRiskInlineEligible(session),
                )
                claimed += session.sessionKey
            }
        }

        for (session in orderedSessions) {
            if (session.sessionKey in claimed) continue
            val isErrorOrHandoff = session.status == SessionStatus.ERROR ||
                (nowMs > 0L && session.proactiveHandoffSignal(quotas, nowMs) != null) ||
                (nowMs == 0L && session.isQuotaLimitError)
            if (isErrorOrHandoff) {
                items += InboxItem(
                    session = session,
                    tier = InboxTier.ERROR_OR_HANDOFF,
                    inlineLowRiskEligible = false,
                )
                claimed += session.sessionKey
            }
        }

        for (session in orderedSessions) {
            if (session.sessionKey in claimed) continue
            if (hasUnseenOutcome(session, seenOutcomes)) {
                items += InboxItem(
                    session = session,
                    tier = InboxTier.UNSEEN_OUTCOME,
                    inlineLowRiskEligible = false,
                )
                claimed += session.sessionKey
            }
        }

        return items.sortedWith(
            compareBy<InboxItem> { it.tier.ordinal }
                .thenByDescending { it.session.pinned }
                .thenBy { item ->
                    item.session.waiting?.sinceMs?.takeIf { it > 0L } ?: item.session.lastEventAtMs
                }
                .thenBy { it.session.sessionKey }
        )
    }

    val runningSessions: List<SessionSnapshot>
        get() = orderedSessions
            .filter { it.status == SessionStatus.RUNNING }
            .sortedWith(
                compareByDescending<SessionSnapshot> { it.pinned }
                    .thenByDescending { it.lastEventAtMs }
                    .thenBy { it.sessionKey }
            )

    fun recentCompletedSessions(seenOutcomes: Map<String, Long> = emptyMap()): List<SessionSnapshot> =
        orderedSessions
            .filter {
                (it.isCompletedState || it.status == SessionStatus.IDLE || it.status == SessionStatus.ENDED) &&
                    !hasUnseenOutcome(it, seenOutcomes)
            }
            .sortedWith(
                compareByDescending<SessionSnapshot> { it.lastEventAtMs }
                    .thenBy { it.sessionKey }
            )

    /** Pending decision queue stably ordered for cross-session "Next request" stepping. */
    val pendingDecisionSessions: List<SessionSnapshot>
        get() = orderedSessions
            .filter { it.status == SessionStatus.WAITING_INPUT }
            .sortedWith(
                compareByDescending<SessionSnapshot> { it.pinned }
                    .thenBy { s -> s.waiting?.sinceMs?.takeIf { it > 0L } ?: s.lastEventAtMs }
                    .thenBy { it.sessionKey }
            )

    fun projectLiveSurface(
        hostName: String,
        lastActiveSessionKey: String? = null,
        hostId: String? = null,
    ): dev.herdall.shared.model.LiveSurfaceSnapshot? =
        dev.herdall.shared.model.LiveSurfaceProjector.project(
            mission = this,
            hostName = hostName,
            lastActiveSessionKey = lastActiveSessionKey,
            hostId = hostId,
        )
}

data class SessionDetailUiState(
    val surfaceId: String,
    val session: SessionSnapshot,
    val events: List<CanonicalEvent> = emptyList(),
    val milestones: List<Milestone> = emptyList(),
)

/**
 * Reactive A2UI v1.0 surface & JSON Pointer (RFC 6901) data-model store shared across iOS & Android.
 */
class A2uiStore(
    private val json: Json = Json {
        ignoreUnknownKeys = true
        isLenient = true
        coerceInputValues = true
    },
) {
    private val lock = PlatformLock()
    private val surfaces = mutableMapOf<String, JsonObject>()
    private var activeDetailSurfaceId: String? = null

    private val _missionState = MutableStateFlow(MissionControlUiState())
    val missionState: StateFlow<MissionControlUiState> = _missionState.asStateFlow()

    private val _detailState = MutableStateFlow<SessionDetailUiState?>(null)
    val detailState: StateFlow<SessionDetailUiState?> = _detailState.asStateFlow()

    fun setWatchedDetailSession(sessionKey: String?) = lock.withLock {
        activeDetailSurfaceId = sessionKey?.let { "$SESSION_DETAIL_SURFACE_PREFIX$it" }
        if (activeDetailSurfaceId == null) {
            _detailState.value = null
        } else {
            projectDetail(activeDetailSurfaceId!!)
        }
    }

    fun reset() = lock.withLock {
        surfaces.clear()
        _missionState.value = MissionControlUiState()
        _detailState.value = null
    }

    internal fun setDirectMissionState(state: MissionControlUiState) = lock.withLock {
        _missionState.value = state
    }

    internal fun setDirectDetailState(state: SessionDetailUiState?) = lock.withLock {
        _detailState.value = state
    }

    /**
     * Applies a "More time" response right away, before the daemon's snapshot broadcast lands.
     * Patches the raw surface data models (`sessions/<key>/waiting/gate` on mission control and
     * `session/waiting/gate` on the watched detail surface) and re-projects, so a later unrelated
     * `updateDataModel` keeps the extended deadline instead of restoring the old one. Only moves a
     * deadline forward, so a late or stale response never shortens it; the next update from the
     * daemon's data model is authoritative. Mirrors the Mac `A2uiStore.applyGateExpiry`.
     */
    internal fun applyGateExpiry(gateId: String, expiresAtMs: Long, maxExpiresAtMs: Long?): Boolean {
        return lock.withLock { applyGateExpiryLocked(gateId, expiresAtMs, maxExpiresAtMs) }
    }

    private fun applyGateExpiryLocked(gateId: String, expiresAtMs: Long, maxExpiresAtMs: Long?): Boolean {
        fun patch(raw: JsonElement?): JsonObject? {
            val session = raw as? JsonObject ?: return null
            val waiting = session["waiting"] as? JsonObject ?: return null
            val gate = waiting["gate"] as? JsonObject ?: return null
            if ((gate["gate_id"] as? JsonPrimitive)?.contentOrNull != gateId) return null
            val current = (gate["expires_at_ms"] as? JsonPrimitive)?.longOrNull ?: 0L
            if (expiresAtMs <= current) return null
            val nextGate = gate.toMutableMap().apply {
                put("expires_at_ms", JsonPrimitive(expiresAtMs))
                if (maxExpiresAtMs != null) put("max_expires_at_ms", JsonPrimitive(maxExpiresAtMs))
            }
            val nextWaiting = waiting.toMutableMap().apply { put("gate", JsonObject(nextGate)) }
            return JsonObject(session.toMutableMap().apply { put("waiting", JsonObject(nextWaiting)) })
        }

        var changed = false
        val mission = surfaces[MISSION_CONTROL_SURFACE_ID]
        val sessions = mission?.get("sessions") as? JsonObject
        if (mission != null && sessions != null) {
            var missionChanged = false
            val nextSessions = sessions.mapValues { (_, raw) ->
                patch(raw)?.also { missionChanged = true } ?: raw
            }
            if (missionChanged) {
                surfaces[MISSION_CONTROL_SURFACE_ID] =
                    JsonObject(mission.toMutableMap().apply { put("sessions", JsonObject(nextSessions)) })
                projectMissionControl()
                changed = true
            }
        }
        val active = activeDetailSurfaceId
        val detail = active?.let { surfaces[it] }
        if (active != null && detail != null) {
            patch(detail["session"])?.let { patched ->
                surfaces[active] = JsonObject(detail.toMutableMap().apply { put("session", patched) })
                projectDetail(active)
                changed = true
            }
        }
        return changed
    }

    fun applyRawJson(rawJson: String) {
        val msg = runCatching { json.decodeFromString<A2uiMessage>(rawJson) }.getOrNull() ?: return
        applyMessage(msg)
    }

    fun applyMessage(msg: A2uiMessage) = lock.withLock {
        if (msg.version != A2UI_VERSION) return@withLock

        msg.createSurface?.let { create ->
            surfaces[create.surfaceId] = create.dataModel ?: JsonObject(emptyMap())
            reprojectSurface(create.surfaceId)
        }

        msg.updateDataModel?.let { update ->
            val current = surfaces[update.surfaceId] ?: JsonObject(emptyMap())
            val next = applyPointerUpdate(current, update.path, update.value)
            surfaces[update.surfaceId] = next
            reprojectSurface(update.surfaceId)
        }

        msg.deleteSurface?.let { del ->
            surfaces.remove(del.surfaceId)
            if (del.surfaceId == MISSION_CONTROL_SURFACE_ID) {
                _missionState.value = MissionControlUiState()
            } else if (del.surfaceId == activeDetailSurfaceId) {
                _detailState.value = null
            }
        }
    }

    private fun reprojectSurface(surfaceId: String) {
        when {
            surfaceId == MISSION_CONTROL_SURFACE_ID -> projectMissionControl()
            surfaceId == activeDetailSurfaceId -> projectDetail(surfaceId)
        }
    }

    private fun projectMissionControl() {
        val root = surfaces[MISSION_CONTROL_SURFACE_ID] ?: return
        val host = root["host"]?.let { runCatching { json.decodeFromJsonElement<HostInfo>(it) }.getOrNull() }
            ?: HostInfo()
        val summary = root["summary"]?.let { runCatching { json.decodeFromJsonElement<MissionSummary>(it) }.getOrNull() }
            ?: MissionSummary()
        val attention = root["attention"]?.let {
            runCatching { json.decodeFromJsonElement<List<AttentionItem>>(it) }.getOrNull()
        } ?: emptyList()
        val order = root["order"]?.let {
            runCatching { json.decodeFromJsonElement<List<String>>(it) }.getOrNull()
        } ?: emptyList()
        val sessionsObj = root["sessions"] as? JsonObject
        val sessions = buildMap<String, SessionSnapshot> {
            sessionsObj?.forEach { (k, v) ->
                if (v !is JsonNull) {
                    runCatching { json.decodeFromJsonElement<SessionSnapshot>(v) }
                        .getOrNull()
                        ?.let { put(k, it) }
                }
            }
        }
        val quotasArr = root["quotas"] as? JsonArray
        val quotas = buildList<AgentQuota> {
            quotasArr?.forEach { elem ->
                if (elem !is JsonNull) {
                    runCatching { json.decodeFromJsonElement<AgentQuota>(elem) }
                        .getOrNull()
                        ?.let { add(it) }
                }
            }
        }

        val flightLog = root["flight_log"]?.let {
            runCatching { json.decodeFromJsonElement<DailyFlightLog>(it) }.getOrNull()
        } ?: DailyFlightLog()

        _missionState.value = MissionControlUiState(
            host = host,
            summary = summary,
            attention = attention,
            sessions = sessions,
            order = order,
            quotas = quotas,
            flightLog = flightLog,
            isInitialLoaded = true,
        )
    }

    private fun projectDetail(surfaceId: String) {
        val root = surfaces[surfaceId] ?: return
        val session = root["session"]?.let {
            runCatching { json.decodeFromJsonElement<SessionSnapshot>(it) }.getOrNull()
        } ?: return
        val events = root["events"]?.let {
            runCatching { json.decodeFromJsonElement<List<CanonicalEvent>>(it) }.getOrNull()
        } ?: emptyList()
        val milestones = root["milestones"]?.let {
            runCatching { json.decodeFromJsonElement<List<Milestone>>(it) }.getOrNull()
        } ?: emptyList()
        _detailState.value = SessionDetailUiState(
            surfaceId = surfaceId,
            session = session,
            events = events,
            milestones = milestones,
        )
    }

    companion object {
        fun unescapePointerToken(token: String): String =
            token.replace("~1", "/").replace("~0", "~")

        /**
         * Applies an A2UI v1.0 RFC 6901 JSON Pointer update:
         * - `""` or `"/"` replaces the entire root object (if `value` is a `JsonObject`).
         * - Missing intermediate objects are upserted automatically.
         * - `JsonNull` explicitly deletes the leaf key per A2UI v1.0 spec.
         */
        fun applyPointerUpdate(root: JsonObject, path: String, value: JsonElement): JsonObject {
            val trimmed = path.trim()
            if (trimmed.isEmpty() || trimmed == "/") {
                return (value as? JsonObject) ?: JsonObject(emptyMap())
            }
            val segments = trimmed.removePrefix("/").split('/').map(::unescapePointerToken)
            return setNested(root, segments, 0, value)
        }

        private fun setNested(
            obj: JsonObject,
            segments: List<String>,
            idx: Int,
            value: JsonElement,
        ): JsonObject {
            val key = segments[idx]
            val mutable = obj.toMutableMap()
            if (idx == segments.lastIndex) {
                if (value is JsonNull) {
                    mutable.remove(key)
                } else {
                    mutable[key] = value
                }
            } else {
                val child = (mutable[key] as? JsonObject) ?: JsonObject(emptyMap())
                mutable[key] = setNested(child, segments, idx + 1, value)
            }
            return JsonObject(mutable)
        }
    }
}
