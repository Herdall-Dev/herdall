package dev.herdall.android.service

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import dev.herdall.android.MainActivity
import dev.herdall.android.R
import dev.herdall.android.ui.common.ClockText
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.AttentionItem
import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.LimitAlertMemory
import dev.herdall.shared.model.LiveSurfaceProjector
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.isFinishedTurnWorthAnAlert
import dev.herdall.shared.relay.AndroidFcmAlertPayload

/** What a low limit alert may call its window. */
internal enum class LimitWindowName { FIVE_HOURS, WEEK, ANY }

private const val LONGEST_FIVE_HOUR_RESET_MS = (5L * 60L + 15L) * 60_000L

/**
 * A limit read from an error message is labelled `5h` even when it resets much later. Then the alert
 * must not promise five hours.
 */
internal fun limitWindowName(window: String?, resetsAtMs: Long?, nowMs: Long): LimitWindowName = when {
    window == "7d" -> LimitWindowName.WEEK
    window == "5h" && (resetsAtMs == null || resetsAtMs - nowMs <= LONGEST_FIVE_HOUR_RESET_MS) ->
        LimitWindowName.FIVE_HOURS
    else -> LimitWindowName.ANY
}

/**
 * The [sessions] of the [active] entry that may ring while the app is open. With the cloud link on
 * this phone the cloud machines alert it themselves (`alerts_elsewhere` in src/cloud/mod.rs), so a
 * computer that lists the same sessions must not do it a second time.
 */
internal fun ringingSessions(
    sessions: Map<String, SessionSnapshot>,
    active: PairedHostConfig?,
    paired: List<PairedHostConfig>,
): Map<String, SessionSnapshot> =
    if (active?.isCloud == true || paired.none { it.isCloud }) sessions else sessions.filterValues { it.cloud == null }

/**
 * Alerts for sessions that need somebody, failed or finished, and for limits that run low. They come
 * from the live stream and from encrypted FCM and share one duplicate check. An alert opens the app,
 * leaves the answer to the computer or mutes. It never allows, denies or adds time.
 */
class HerdallNotifier(
    private val context: Context,
    private val settings: () -> AlertSettings = { AlertSettingsStore(context).state.value },
) {
    /** Open requests and failures that already made a sound. */
    private val alertedIds = mutableSetOf<String>()

    /** Finished turns. They have no end, so the oldest are forgotten. */
    private val alertedOnce = LinkedHashSet<String>()

    /** Never cleared by [reset]: a limit is about the account, whichever computer is open. */
    private val limitAlerts by lazy { LimitAlerts.of(context) }
    private val deliveredSessions = mutableSetOf<String>()

    /** The request each open alert can hand back to the computer, null when it cannot. */
    private val offeredDigests = mutableMapOf<String, String?>()
    private var lastSessions: Map<String, SessionSnapshot> = emptyMap()
    private var lastScope: String? = null
    private var seeded = false

    init {
        ensureChannels()
    }

    private fun ensureChannels() {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        fun channel(id: String, name: Int, importance: Int) =
            NotificationChannel(id, context.getString(name), importance)
        manager.createNotificationChannels(
            listOf(
                channel(CHANNEL_ATTENTION, R.string.channel_attention, NotificationManager.IMPORTANCE_HIGH),
                channel(CHANNEL_COMPLETION, R.string.channel_done, NotificationManager.IMPORTANCE_DEFAULT),
                channel(CHANNEL_LIMITS, R.string.channel_limits, NotificationManager.IMPORTANCE_DEFAULT),
            ),
        )
        manager.deleteNotificationChannel(OLD_CHANNEL_COMPLETED)
    }

    /** One text of an alert. [detail] and [place] are left out when details are hidden. */
    private data class AlertText(val title: String, val detail: String?, val place: String?)

    /** [capabilities] are those of the computer the [items] are from. */
    @Synchronized
    fun syncAttentionAlerts(
        items: List<AttentionItem>,
        sessions: Map<String, SessionSnapshot> = emptyMap(),
        hostId: String? = null,
        hostName: String? = null,
        showHostBadge: Boolean = false,
        capabilities: HostCapabilities = HostCapabilities(),
    ) {
        val scope = scopeOf(hostId)
        // Lowercase status as in Rust `SessionStatus::as_str()` and in the FCM payload.
        val activeKeys = items.map { "$scope:${it.sessionKey}:${it.status.name.lowercase()}:${it.sinceMs}" }.toSet()
        val unmuted = items.filter { !it.muted }.map { "$scope:${it.sessionKey}" }.toSet()

        if (!seeded) deliveredSessions.addAll(shownSessions())
        // Answered, solved or muted: the alert of this computer goes away.
        deliveredSessions.filter { it.startsWith("$scope:") && it !in unmuted }.forEach(::withdraw)
        alertedIds.removeAll { it.startsWith("$scope:") && it !in activeKeys }

        val before = lastSessions.takeIf { lastScope == scope }.orEmpty()
        lastSessions = sessions
        lastScope = scope

        // What was already open when the app started is in the list; no storm of alerts.
        if (!seeded) {
            seeded = true
            alertedIds.addAll(activeKeys)
            return
        }

        val host = hostName?.takeIf { showHostBadge && it.isNotBlank() }
        for (item in items) {
            if (item.muted) continue
            val session = sessions[item.sessionKey]
            val gate = session?.waiting?.gate
            // As in a push: a phone that may not answer cannot hand the request back either.
            val digest = gate?.takeIf { capabilities.canApprove && it.remoteAllowed }?.payloadDigest
            val isNew = alertedIds.add("$scope:${item.sessionKey}:${item.status.name.lowercase()}:${item.sinceMs}")
            if (!isNew) {
                // The request often follows a moment after the alert, and the permission can change.
                val scopedId = "$scope:${item.sessionKey}"
                if (scopedId in offeredDigests && offeredDigests[scopedId] == digest) continue
                offeredDigests[scopedId] = digest
                if (scopedId !in shownSessions()) continue
            }
            postSession(
                sessionKey = item.sessionKey,
                hostId = hostId,
                kind = kindOf(item.status.name.lowercase(), isCompletion = false),
                agentName = session?.plainAgentName ?: agentName(item.agent, null),
                detail = session?.inboxLine ?: item.detail?.takeIf { it.isNotBlank() } ?: item.headline,
                place = listOfNotNull(session?.displayTitle ?: item.projectName, host).joinToString(" \u00b7 "),
                gateId = gate?.gateId,
                payloadDigest = digest,
                isUpdate = !isNew,
            )
        }

        for (session in sessions.values) {
            val previous = before[session.sessionKey] ?: continue
            if (!isFinishedTurnWorthAnAlert(previous, session, capabilities.announcesTurnsAfterSecs)) continue
            val status = session.status.name.lowercase()
            if (!addOnce("$scope:${session.sessionKey}:$status:${session.statusChangedAtMs}")) continue
            postSession(
                sessionKey = session.sessionKey,
                hostId = hostId,
                kind = AlertKind.DONE,
                agentName = session.plainAgentName,
                detail = session.outcomeCollapsedLead ?: session.inboxLine,
                place = listOfNotNull(session.displayTitle, host).joinToString(" \u00b7 "),
            )
        }
    }

    /**
     * Shows an alert that arrived over encrypted FCM and was opened on this phone, also when the app
     * was not running. The key is the same as for the live stream, so nothing is shown twice.
     */
    @Synchronized
    fun notifyFromFcm(
        payload: AndroidFcmAlertPayload,
        hostId: String? = null,
        fallbackHostName: String? = null,
        showHostBadge: Boolean = false,
    ) {
        val room = hostId?.trim()?.takeIf { it.isNotEmpty() } ?: payload.roomId?.trim()?.takeIf { it.isNotEmpty() }
        val key = "${scopeOf(room)}:${payload.sessionKey}:${payload.status.lowercase()}:${payload.sinceMs}"
        val host = (payload.hostName?.trim()?.takeIf { it.isNotEmpty() } ?: fallbackHostName?.trim())
            ?.takeIf { showHostBadge && it.isNotEmpty() }
        if (payload.kind == KIND_QUOTA_LOW) {
            postLimit(payload, key, room, host)
            return
        }
        val isNew = if (payload.isCompletion) addOnce(key) else alertedIds.add(key)
        if (!isNew) return
        // Only the last part of the title is fixed English ("Approve", "Done (12m)"); the word for
        // the state comes from this phone instead.
        val title = payload.title.substringBeforeLast(" \u00b7 ").trim()
        postSession(
            sessionKey = payload.sessionKey,
            hostId = room,
            kind = kindOf(payload.status.lowercase(), payload.isCompletion),
            agentName = agentName(payload.agent, payload.harnessName),
            detail = payload.body,
            place = listOfNotNull(title.takeIf { it.isNotEmpty() }, host).joinToString(" \u00b7 "),
            gateId = payload.gateId,
            payloadDigest = payload.payloadDigest,
        )
    }

    @Synchronized
    fun reset() {
        deliveredSessions.toList().forEach(::withdraw)
        alertedIds.clear()
        alertedOnce.clear()
        offeredDigests.clear()
        lastSessions = emptyMap()
        lastScope = null
        seeded = false
    }

    // region Posting

    private enum class AlertKind { NEEDS_YOU, FAILED, WARNING, DONE }

    private fun kindOf(status: String, isCompletion: Boolean): AlertKind = when {
        isCompletion -> AlertKind.DONE
        status == "error" -> AlertKind.FAILED
        status == "waiting_input" -> AlertKind.NEEDS_YOU
        else -> AlertKind.WARNING
    }

    private fun postSession(
        sessionKey: String,
        hostId: String?,
        kind: AlertKind,
        agentName: String,
        detail: String?,
        place: String?,
        gateId: String? = null,
        payloadDigest: String? = null,
        isUpdate: Boolean = false,
    ) {
        val settings = settings()
        val isWanted = when (kind) {
            AlertKind.NEEDS_YOU, AlertKind.WARNING -> settings.needsYou
            AlertKind.FAILED -> settings.failed
            AlertKind.DONE -> settings.done
        }
        if (!isWanted) return
        val isDone = kind == AlertKind.DONE
        val scopedId = "${scopeOf(hostId)}:$sessionKey"
        val id = scopedId.hashCode()
        val hidden = settings.hideDetails
        val title = when (kind) {
            AlertKind.NEEDS_YOU -> if (hidden) R.string.alert_needs_you_hidden else R.string.alert_needs_you
            AlertKind.FAILED -> if (hidden) R.string.alert_failed_hidden else R.string.alert_failed
            AlertKind.WARNING -> if (hidden) R.string.alert_warning_hidden else R.string.alert_warning
            AlertKind.DONE -> if (hidden) R.string.alert_done_hidden else R.string.alert_done
        }
        val open = Intent(
            Intent.ACTION_VIEW,
            Uri.parse(LiveSurfaceProjector.sessionDeepLinkUri(sessionKey, hostId, gateId)),
            context,
            MainActivity::class.java,
        )
        val builder = builder(
            channel = if (isDone) CHANNEL_COMPLETION else CHANNEL_ATTENTION,
            text = AlertText(context.getString(title, agentName), detail, place),
            open = open,
            requestCode = id xor if (isDone) 0x1111 else 0,
        )
            .setPriority(if (isDone) NotificationCompat.PRIORITY_DEFAULT else NotificationCompat.PRIORITY_HIGH)
            .setCategory(if (isDone) NotificationCompat.CATEGORY_STATUS else NotificationCompat.CATEGORY_ALARM)
            .setOnlyAlertOnce(isUpdate)
            .addExtras(Bundle().apply { putString(EXTRA_SCOPED_ID, scopedId) })
        if (!isDone) {
            if (!gateId.isNullOrBlank() && !payloadDigest.isNullOrBlank()) {
                builder.addAction(
                    0,
                    context.getString(R.string.alert_answer_on_computer),
                    HerdallLiveActionReceiver.deferIntent(context, id xor 0x5A5A, sessionKey, gateId, payloadDigest, hostId),
                )
            }
            builder.addAction(
                0,
                context.getString(R.string.menu_mute),
                HerdallLiveActionReceiver.muteIntent(context, id xor 0x3C3C, sessionKey, hostId),
            )
        }
        val isShown = show(if (isDone) TAG_COMPLETION else TAG_ATTENTION, id, builder)
        if (isShown && !isDone) {
            deliveredSessions.add(scopedId)
            offeredDigests[scopedId] = payloadDigest
        }
    }

    private fun postLimit(payload: AndroidFcmAlertPayload, alertId: String, hostId: String?, host: String?) {
        // An alert nobody can hear must not keep the next one quiet.
        if (!settings().limits || !NotificationManagerCompat.from(context).areNotificationsEnabled()) return
        val now = System.currentTimeMillis()
        val limit = LimitAlertMemory.limitOf(payload.agent, payload.quotaWindow)
        val effect = limitAlerts.effectOf(alertId, limit, payload.resetsAtMs, now)
        if (effect == LimitAlertEffect.NONE) return
        val agent = agentName(payload.agent, payload.harnessName)
        val left = payload.remainingPct
        val resetsAt = payload.resetsAtMs?.takeIf { it > now }
        val title = when {
            settings().hideDetails -> context.getString(R.string.alert_limit_hidden)
            left == null || left <= 0 -> context.getString(R.string.alert_limit_reached, agent)
            else -> context.getString(R.string.alert_limit_low, agent, left)
        }
        val window = context.getString(
            when (limitWindowName(payload.quotaWindow, resetsAt, now)) {
                LimitWindowName.FIVE_HOURS -> R.string.alert_limit_5h
                LimitWindowName.WEEK -> R.string.alert_limit_week
                LimitWindowName.ANY -> R.string.alert_limit_any
            },
        )
        val resets = resetsAt?.let { "${ClockText.resetLine(context, it, now)}." }
        // Without the computer, so there is one entry for a limit: the newest text and computer.
        val id = "limit:$limit".hashCode()
        val open = Intent(context, MainActivity::class.java).apply {
            action = MainActivity.ACTION_OPEN_LIMITS
            putExtra(MainActivity.EXTRA_HOST_ID, hostId)
        }
        show(
            TAG_LIMIT,
            id,
            builder(CHANNEL_LIMITS, AlertText(title, listOfNotNull(window, resets).joinToString(" "), host), open, id)
                .setPriority(NotificationCompat.PRIORITY_DEFAULT)
                .setCategory(NotificationCompat.CATEGORY_STATUS)
                .setSilent(effect == LimitAlertEffect.REPLACE_QUIETLY),
        )
    }

    private fun builder(
        channel: String,
        text: AlertText,
        open: Intent,
        requestCode: Int,
    ): NotificationCompat.Builder {
        open.flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        val builder = NotificationCompat.Builder(context, channel)
            .setSmallIcon(R.drawable.ic_stat_herdall)
            .setColor(ContextCompat.getColor(context, R.color.brand))
            .setContentTitle(text.title)
            .setAutoCancel(true)
            .setContentIntent(
                PendingIntent.getActivity(
                    context,
                    requestCode,
                    open,
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
                ),
            )
        // Android 16 groups alerts without a group by itself and takes their sound away.
        if (Build.VERSION.SDK_INT >= 36) builder.setGroup(channel)
        if (!settings().hideDetails) {
            text.detail?.takeIf { it.isNotBlank() }?.let {
                builder.setContentText(it).setStyle(NotificationCompat.BigTextStyle().bigText(it))
            }
            text.place?.takeIf { it.isNotBlank() }?.let(builder::setSubText)
        }
        return builder
    }

    private fun show(tag: String, id: Int, builder: NotificationCompat.Builder): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            return false
        }
        return try {
            NotificationManagerCompat.from(context).notify(tag, id, builder.build())
            true
        } catch (_: SecurityException) {
            // Taken away in this moment.
            false
        }
    }

    // endregion

    /** Alerts from before the app was closed, so an answered one does not stay forever. */
    private fun shownSessions(): List<String> = runCatching {
        context.getSystemService(NotificationManager::class.java).activeNotifications
            .filter { it.tag == TAG_ATTENTION }
            .mapNotNull { it.notification.extras.getString(EXTRA_SCOPED_ID) }
    }.getOrDefault(emptyList())

    private fun withdraw(scopedId: String) {
        runCatching { NotificationManagerCompat.from(context).cancel(TAG_ATTENTION, scopedId.hashCode()) }
        deliveredSessions.remove(scopedId)
        offeredDigests.remove(scopedId)
    }

    private fun addOnce(key: String): Boolean {
        if (!alertedOnce.add(key)) return false
        if (alertedOnce.size > 200) alertedOnce.remove(alertedOnce.first())
        return true
    }

    private fun scopeOf(hostId: String?): String = hostId?.trim()?.takeIf { it.isNotEmpty() } ?: "default"

    /** "Claude", "Codex", or the name of a custom run. */
    private fun agentName(raw: String?, harness: String?): String {
        val kind = AgentKind.entries.firstOrNull { it.wireName.equals(raw?.trim(), ignoreCase = true) }
        val name = harness?.trim()?.takeIf { it.isNotEmpty() && it != kind?.displayName }
        return name ?: kind?.plainName ?: raw?.trim()?.takeIf { it.isNotEmpty() } ?: context.getString(R.string.alert_agent)
    }

    companion object {
        private const val CHANNEL_ATTENTION = "herdall_attention"
        private const val CHANNEL_COMPLETION = "herdall_completion"
        private const val CHANNEL_LIMITS = "herdall_limits"
        private const val OLD_CHANNEL_COMPLETED = "herdall_completed"
        internal const val TAG_ATTENTION = "herdall_attention"
        private const val TAG_COMPLETION = "herdall_completion"
        private const val TAG_LIMIT = "herdall_limit"
        private const val KIND_QUOTA_LOW = "quota_low"
        private const val EXTRA_SCOPED_ID = "dev.herdall.android.scoped_id"
    }
}
