package dev.herdall.shared.model

import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.i18n.HerdallSharedStrings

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

data class LiveSurfaceStep(
    val label: String,
    val state: String, // "done", "active", "pending", "error"
)

data class SessionDeepLinkTarget(
    val sessionKey: String,
    val hostId: String? = null,
    val gateId: String? = null,
)

/**
 * One prioritized row in a multi-session Lock Screen Live Activity or Android Live Update (Phase 4).
 * Carries an explicit word-based `badgeLabel` (High/Med/Low/Question/Error/Running) so color is
 * never the sole signal.
 */
data class LiveSurfaceQueueItem(
    val sessionKey: String,
    val badgeKind: String, // "high" | "medium" | "low" | "question" | "error" | "running"
    val badgeLabel: String,
    val agentName: String,
    val summary: String,
    val expiresAtMs: Long? = null,
    val sinceMs: Long = 0L,
    val deepLinkUri: String,
)

data class LiveSurfaceSnapshot(
    val hostName: String,
    val phase: LiveSurfacePhase,
    val sessionKey: String,
    val agentBadge: String,
    val harnessName: String,
    val title: String,
    val detail: String,
    val heroMetric: String?,
    val compactChipText: String,
    val progressFraction: Float?,
    val isDeterminate: Boolean,
    val steps: List<LiveSurfaceStep>,
    val startedAtMs: Long,
    val runningCount: Int,
    val waitingCount: Int,
    val errorCount: Int,
    val isMuted: Boolean,
    val deepLinkUri: String,
    val agentRawName: String = "",
    val surfaceRawName: String? = null,
    val hostId: String? = null,
    val pendingGateId: String? = null,
    val pendingGateDigest: String? = null,
    val queueItems: List<LiveSurfaceQueueItem> = emptyList(),
)

object LiveSurfaceProjector {
    private const val HEX_DIGITS = "0123456789ABCDEF"
    private const val SESSION_LINK_PREFIX = "herdall://session"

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

    fun project(
        mission: MissionControlUiState,
        hostName: String,
        lastActiveSessionKey: String? = null,
        hostId: String? = null,
    ): LiveSurfaceSnapshot? {
        val cleanHost = hostName.trim().ifBlank { mission.host.name.ifBlank { "Mac" } }
        val running = mission.summary.running
        val waiting = mission.summary.waiting
        val errors = mission.summary.error
        val activeTotal = running + waiting + errors

        if (activeTotal > 0) {
            val primary = pickSpotlightSession(mission) ?: return null
            val phase = when (primary.status) {
                SessionStatus.ERROR -> LiveSurfacePhase.ERROR
                SessionStatus.WAITING_INPUT -> LiveSurfacePhase.WAITING
                else -> LiveSurfacePhase.RUNNING
            }
            val matchedAttention = mission.attention.firstOrNull { it.sessionKey == primary.sessionKey }
            val detail = when {
                (phase == LiveSurfacePhase.WAITING || phase == LiveSurfacePhase.ERROR) && matchedAttention != null ->
                    matchedAttention.detail?.takeIf { it.isNotBlank() }
                        ?: matchedAttention.headline.takeIf { it.isNotBlank() }
                        ?: primary.stageCaptionLine
                phase == LiveSurfacePhase.RUNNING && primary.run == null && primary.planSteps.isNotEmpty() ->
                    primary.activeStepHeadline ?: primary.stageCaptionLine
                else -> primary.stageCaptionLine
            }
            val heroMetric = primary.dialHeroValue ?: if (
                phase == LiveSurfacePhase.RUNNING && primary.run == null && primary.planSteps.isNotEmpty()
            ) {
                "${primary.completedStepsCount}/${primary.planSteps.size}"
            } else {
                null
            }
            val (steps, progressFraction, isDeterminate) = buildProgressAndSteps(primary, phase)
            val compactChipText = buildCompactChipText(
                primary = primary,
                phase = phase,
                running = running,
                waiting = waiting,
                errors = errors,
            )
            val anchorMs = primary.totalElapsedAnchorMs.takeIf { it > 0L } ?: primary.timerAnchorMs
            val primaryGateId = primary.waiting?.gate?.gateId
            val queueItems = buildQueueItems(mission, hostId)

            return LiveSurfaceSnapshot(
                hostName = cleanHost,
                phase = phase,
                sessionKey = primary.sessionKey,
                agentBadge = primary.harnessBadge,
                harnessName = primary.stageSubtitleAgent,
                title = primary.displayTitle,
                detail = detail,
                heroMetric = heroMetric,
                compactChipText = compactChipText,
                progressFraction = progressFraction,
                isDeterminate = isDeterminate,
                steps = steps,
                startedAtMs = anchorMs,
                runningCount = running,
                waitingCount = waiting,
                errorCount = errors,
                isMuted = primary.muted,
                deepLinkUri = sessionDeepLinkUri(primary.sessionKey, hostId, primaryGateId),
                agentRawName = primary.agent.wireName,
                surfaceRawName = primary.surface.name.lowercase(),
                hostId = hostId,
                pendingGateId = primaryGateId,
                pendingGateDigest = primary.waiting?.gate?.payloadDigest,
                queueItems = queueItems,
            )
        }

        val lastKey = lastActiveSessionKey?.takeIf { it.isNotBlank() } ?: return null
        val finished = mission.sessions[lastKey] ?: return null
        val eligibleForCompletion = finished.isCompletedState ||
            finished.status == SessionStatus.ENDED ||
            finished.status == SessionStatus.IDLE
        if (!eligibleForCompletion) return null

        val completedSteps = if (finished.run?.nodes?.isNotEmpty() == true) {
            finished.run.nodes.take(5).map { LiveSurfaceStep(label = it.label.take(10), state = "done") }
        } else {
            StageStep.entries.map { LiveSurfaceStep(label = it.label, state = "done") }
        }
        val caption = finished.stageCaptionLine
            .takeIf { it.isNotBlank() && !it.equals("Standing by", ignoreCase = true) }
            ?: "Completed"
        val anchorMs = finished.totalElapsedAnchorMs.takeIf { it > 0L } ?: finished.timerAnchorMs

        return LiveSurfaceSnapshot(
            hostName = cleanHost,
            phase = LiveSurfacePhase.COMPLETED,
            sessionKey = finished.sessionKey,
            agentBadge = finished.harnessBadge,
            harnessName = finished.stageSubtitleAgent,
            title = finished.displayTitle,
            detail = caption,
            heroMetric = finished.dialHeroValue,
            compactChipText = "DONE",
            progressFraction = 1.0f,
            isDeterminate = true,
            steps = completedSteps,
            startedAtMs = anchorMs,
            runningCount = 0,
            waitingCount = 0,
            errorCount = 0,
            isMuted = finished.muted,
            deepLinkUri = sessionDeepLinkUri(finished.sessionKey, hostId),
            agentRawName = finished.agent.wireName,
            surfaceRawName = finished.surface.name.lowercase(),
            hostId = hostId,
        )
    }

    private fun pickSpotlightSession(mission: MissionControlUiState): SessionSnapshot? {
        val ordered = mission.orderedSessions
        if (ordered.isEmpty()) return null

        return ordered.firstOrNull { it.status == SessionStatus.WAITING_INPUT && !it.muted }
            ?: ordered.firstOrNull { it.status == SessionStatus.ERROR && !it.muted }
            ?: ordered.firstOrNull { it.status == SessionStatus.RUNNING && it.pinned }
            ?: ordered.firstOrNull { it.status == SessionStatus.RUNNING && it.run != null }
            ?: ordered.firstOrNull { it.status == SessionStatus.RUNNING }
            ?: ordered.firstOrNull { it.status == SessionStatus.WAITING_INPUT || it.status == SessionStatus.ERROR }
            ?: ordered.firstOrNull()
    }

    private fun buildQueueItems(
        mission: MissionControlUiState,
        hostId: String?,
    ): List<LiveSurfaceQueueItem> {
        val candidates = mission.orderedSessions.filter {
            it.status == SessionStatus.WAITING_INPUT ||
                it.status == SessionStatus.ERROR ||
                it.status == SessionStatus.RUNNING
        }
        if (candidates.isEmpty()) return emptyList()

        val sorted = candidates.sortedWith(
            compareBy<SessionSnapshot> { session ->
                when {
                    session.status == SessionStatus.WAITING_INPUT && !session.muted &&
                        session.waiting?.gate?.riskLevel == GateRiskLevel.HIGH -> 0
                    session.status == SessionStatus.WAITING_INPUT && !session.muted -> 1
                    session.status == SessionStatus.ERROR && !session.muted -> 2
                    session.status == SessionStatus.WAITING_INPUT -> 3
                    session.status == SessionStatus.ERROR -> 4
                    session.pinned -> 5
                    else -> 6
                }
            }
                .thenBy { s -> s.waiting?.sinceMs?.takeIf { it > 0L } ?: s.lastEventAtMs }
                .thenBy { it.sessionKey }
        )

        return sorted.take(3).map { s ->
            val gate = s.waiting?.gate
            val (badgeKind, badgeLabel) = when (s.status) {
                SessionStatus.WAITING_INPUT -> when {
                    s.waiting?.reason == WaitReason.QUESTION || gate?.kind == GatePromptKind.QUESTION ->
                        "question" to HerdallSharedStrings.liveBadgeQuestion()
                    gate?.riskLevel == GateRiskLevel.HIGH ->
                        "high" to HerdallSharedStrings.liveBadgeHigh()
                    gate?.riskLevel == GateRiskLevel.LOW ->
                        "low" to HerdallSharedStrings.liveBadgeLow()
                    else ->
                        "medium" to HerdallSharedStrings.liveBadgeMed()
                }
                SessionStatus.ERROR -> "error" to HerdallSharedStrings.liveBadgeError()
                else -> "running" to HerdallSharedStrings.liveBadgeRunning()
            }
            val rawSummary = when (s.status) {
                SessionStatus.WAITING_INPUT ->
                    gate?.commandPreview?.trim()?.takeIf { it.isNotEmpty() }
                        ?: s.waiting?.targetSummary?.trim()?.takeIf { it.isNotEmpty() }
                        ?: s.waiting?.messagePreview?.trim()?.takeIf { it.isNotEmpty() }
                        ?: gate?.toolName?.trim()?.takeIf { it.isNotEmpty() }
                        ?: s.displayTitle
                SessionStatus.ERROR ->
                    s.lastError?.trim()?.takeIf { it.isNotEmpty() } ?: s.displayTitle
                else ->
                    s.activeStepHeadline?.trim()?.takeIf { it.isNotEmpty() }
                        ?: s.stageCaptionLine.trim().takeIf { it.isNotEmpty() }
                        ?: s.displayTitle
            }
            val compactSummary = rawSummary
                .replace('\n', ' ')
                .replace(Regex("\\s+"), " ")
                .trim()
                .let { if (it.length > 48) it.take(47) + "…" else it }
            LiveSurfaceQueueItem(
                sessionKey = s.sessionKey,
                badgeKind = badgeKind,
                badgeLabel = badgeLabel,
                agentName = s.stageSubtitleAgent,
                summary = compactSummary,
                expiresAtMs = gate?.expiresAtMs,
                sinceMs = s.waiting?.sinceMs?.takeIf { it > 0L } ?: s.lastEventAtMs,
                deepLinkUri = sessionDeepLinkUri(s.sessionKey, hostId, gate?.gateId),
            )
        }
    }

    private fun buildCompactChipText(
        primary: SessionSnapshot,
        phase: LiveSurfacePhase,
        running: Int,
        waiting: Int,
        errors: Int,
    ): String {
        if (errors > 0) {
            return if (errors > 1) "ERR $errors".take(7) else "ERR"
        }
        if (waiting > 0) {
            return if (waiting > 1) "WAIT $waiting".take(7) else "WAIT"
        }
        if (phase == LiveSurfacePhase.COMPLETED) {
            return "DONE"
        }
        val run = primary.run
        if (run != null) {
            val cur = run.iterationCurrent
            val tot = run.iterationTotal
            if (cur != null && tot != null && tot > 0) {
                return "$cur/$tot".take(7)
            }
            val pct = run.progressPct
            if (pct != null) {
                return "${pct.coerceIn(0, 100)}%"
            }
        }
        if (phase == LiveSurfacePhase.RUNNING &&
            primary.run == null &&
            primary.planSteps.isNotEmpty() &&
            (running <= 1 || primary.pinned)
        ) {
            return "${primary.completedStepsCount}/${primary.planSteps.size}".take(7)
        }
        if (running > 1) {
            return "$running LIVE".take(7)
        }
        return primary.stagePhaseLabel.take(6).ifBlank { "LIVE" }
    }

    private fun buildProgressAndSteps(
        session: SessionSnapshot,
        phase: LiveSurfacePhase,
    ): Triple<List<LiveSurfaceStep>, Float?, Boolean> {
        val run = session.run
        if (run != null && run.nodes.isNotEmpty()) {
            val steps = run.nodes.take(5).map { node ->
                val normalized = when (node.state.lowercase()) {
                    "done", "completed", "ok" -> "done"
                    "error", "failed" -> "error"
                    "active", "running" -> if (phase == LiveSurfacePhase.ERROR) "error" else "active"
                    else -> "pending"
                }
                LiveSurfaceStep(label = node.label.take(10), state = normalized)
            }
            return Triple(steps, run.effectiveProgressFraction, true)
        }
        if (run != null && run.effectiveProgressFraction != null) {
            return Triple(emptyList(), run.effectiveProgressFraction, true)
        }
        if (phase == LiveSurfacePhase.RUNNING && session.run == null && session.planSteps.isNotEmpty()) {
            return Triple(emptyList(), session.stepProgressFraction, true)
        }
        val currentIdx = session.stageStepIndex.coerceIn(0, StageStep.entries.lastIndex)
        val steps = StageStep.entries.mapIndexed { idx, step ->
            val state = when {
                idx < currentIdx -> "done"
                idx == currentIdx -> if (phase == LiveSurfacePhase.ERROR) "error" else "active"
                else -> "pending"
            }
            LiveSurfaceStep(label = step.label, state = state)
        }
        return Triple(steps, session.stageRingProgress, true)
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
