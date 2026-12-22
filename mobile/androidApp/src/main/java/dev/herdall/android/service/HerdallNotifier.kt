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
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import dev.herdall.android.MainActivity
import dev.herdall.android.R
import dev.herdall.shared.model.AttentionItem
import dev.herdall.shared.model.LiveSurfaceProjector
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.WaitReason
import dev.herdall.shared.model.formatAgentDisplayName
import dev.herdall.shared.relay.AndroidFcmAlertPayload

class HerdallNotifier(private val context: Context) {
    private val alertedIds = mutableSetOf<String>()
    private val deliveredSessions = mutableSetOf<String>()
    private var seeded = false

    init {
        ensureChannels()
    }

    private fun ensureChannels() {
        val mgr = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
            ?: return
        val attention = NotificationChannel(
            CHANNEL_ATTENTION,
            "Agent Attention Alerts",
            NotificationManager.IMPORTANCE_HIGH,
        ).apply {
            description = "Alerts when a coding agent awaits approval/input or hits an error"
        }
        val completion = NotificationChannel(
            CHANNEL_COMPLETION,
            "Completed Turns",
            NotificationManager.IMPORTANCE_DEFAULT,
        ).apply {
            description = "Alerts when a long-running agent turn completes"
        }
        mgr.createNotificationChannel(attention)
        mgr.createNotificationChannel(completion)
    }

    @Synchronized
    fun syncAttentionAlerts(
        items: List<AttentionItem>,
        sessions: Map<String, SessionSnapshot> = emptyMap(),
        hostId: String? = null,
        hostName: String? = null,
        showHostBadge: Boolean = false,
    ) {
        val scope = hostId?.trim()?.takeIf { it.isNotEmpty() } ?: "default"
        // Canonical lowercase status matches Rust `SessionStatus::as_str()` and Android FCM payloads!
        val activeKeys = items.map { "$scope:${it.sessionKey}:${it.status.name.lowercase()}:${it.sinceMs}" }.toSet()
        val unmutedScopedIds = items.filter { !it.muted }.map { "$scope:${it.sessionKey}" }.toSet()

        // Cancel notifications for resolved or newly muted sessions in this host scope only.
        val toCancel = deliveredSessions.filter { it.startsWith("$scope:") && it !in unmutedScopedIds }
        if (toCancel.isNotEmpty()) {
            val nm = NotificationManagerCompat.from(context)
            for (scopedId in toCancel) {
                runCatching { nm.cancel(TAG_ATTENTION, scopedId.hashCode()) }
                deliveredSessions.remove(scopedId)
            }
        }

        alertedIds.removeAll { it.startsWith("$scope:") && it !in activeKeys }

        // Seed existing alerts silently on first snapshot to avoid a cold-launch alert storm.
        if (!seeded) {
            seeded = true
            alertedIds.addAll(activeKeys)
            return
        }

        if (!hasNotificationPermission()) return

        for (item in items) {
            if (item.muted) continue
            val dedupKey = "$scope:${item.sessionKey}:${item.status.name.lowercase()}:${item.sinceMs}"
            if (!alertedIds.add(dedupKey)) continue

            val session = sessions[item.sessionKey]
            val title = when (item.status) {
                SessionStatus.ERROR -> "${item.projectName} · ${context.getString(R.string.notif_verb_error)}"
                SessionStatus.WAITING_INPUT -> {
                    val verb = when (session?.waiting?.reason) {
                        WaitReason.QUESTION -> context.getString(R.string.notif_verb_question)
                        WaitReason.PERMISSION -> context.getString(R.string.notif_verb_approve)
                        else -> context.getString(R.string.notif_verb_attention)
                    }
                    "${item.projectName} · $verb"
                }
                else -> item.projectName
            }
            val body = item.detail?.takeIf { it.isNotBlank() } ?: item.headline
            val pendingGate = session?.waiting?.gate
            val displayHarness = session?.stageSubtitleAgent
                ?: formatAgentDisplayName(item.agent, session?.surface, session?.run?.harness)
            val resolvedSubText = if (showHostBadge && !hostName.isNullOrBlank()) {
                "$hostName · $displayHarness"
            } else {
                displayHarness
            }
            postNotification(
                sessionKey = item.sessionKey,
                title = title,
                body = body,
                isCompletion = false,
                gateId = pendingGate?.gateId,
                payloadDigest = pendingGate?.payloadDigest,
                agentRaw = session?.agent?.wireName ?: item.agent,
                surfaceRaw = session?.surface?.name?.lowercase(),
                harnessName = displayHarness,
                subText = resolvedSubText,
                hostId = hostId,
            )
        }
    }

    /**
     * Posts a locally decrypted E2EE FCM alert even during cold-start (`seeded == false`),
     * deduplicating seamlessly with live stream `AttentionItem`s via canonical `(hostScope, sessionKey, status, sinceMs)`.
     */
    @Synchronized
    fun notifyFromFcm(
        payload: AndroidFcmAlertPayload,
        hostId: String? = null,
        fallbackHostName: String? = null,
        showHostBadge: Boolean = false,
    ) {
        if (!hasNotificationPermission()) return
        val resolvedHostId = hostId?.trim()?.takeIf { it.isNotEmpty() }
            ?: payload.roomId?.trim()?.takeIf { it.isNotEmpty() }
        val scope = resolvedHostId ?: "default"
        val dedupKey = "$scope:${payload.sessionKey}:${payload.status.lowercase()}:${payload.sinceMs}"
        if (!alertedIds.add(dedupKey)) return
        val surface = AgentIconBitmapRenderer.parseSurface(payload.surface)
        val displayHarness = payload.subtitle?.trim()?.takeIf { it.isNotEmpty() }
            ?: payload.harnessName?.trim()?.takeIf { it.isNotEmpty() }
            ?: payload.agent?.trim()?.takeIf { it.isNotEmpty() }?.let {
                formatAgentDisplayName(it, surface, payload.harnessName)
            }
        val resolvedHostName = payload.hostName?.trim()?.takeIf { it.isNotEmpty() }
            ?: fallbackHostName?.trim()?.takeIf { it.isNotEmpty() }
        val resolvedSubText = when {
            showHostBadge && !resolvedHostName.isNullOrBlank() && !displayHarness.isNullOrBlank() ->
                "$resolvedHostName · $displayHarness"
            showHostBadge && !resolvedHostName.isNullOrBlank() -> resolvedHostName
            else -> displayHarness
        }
        postNotification(
            sessionKey = payload.sessionKey,
            title = payload.title,
            body = payload.body,
            isCompletion = payload.isCompletion,
            gateId = payload.gateId,
            payloadDigest = payload.payloadDigest,
            agentRaw = payload.agent,
            surfaceRaw = payload.surface,
            harnessName = displayHarness ?: payload.harnessName,
            subText = resolvedSubText,
            hostId = resolvedHostId,
        )
    }

    @Synchronized
    fun reset() {
        val nm = NotificationManagerCompat.from(context)
        for (scopedId in deliveredSessions.toList()) {
            runCatching { nm.cancel(TAG_ATTENTION, scopedId.hashCode()) }
        }
        deliveredSessions.clear()
        alertedIds.clear()
        seeded = false
    }

    private fun hasNotificationPermission(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return true
        return ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) ==
            PackageManager.PERMISSION_GRANTED
    }

    private fun postNotification(
        sessionKey: String,
        title: String,
        body: String,
        isCompletion: Boolean,
        gateId: String? = null,
        payloadDigest: String? = null,
        agentRaw: String? = null,
        surfaceRaw: String? = null,
        harnessName: String? = null,
        subText: String? = null,
        hostId: String? = null,
    ) {
        val scope = hostId?.trim()?.takeIf { it.isNotEmpty() } ?: "default"
        val scopedId = "$scope:$sessionKey"
        val notifId = scopedId.hashCode()
        val deepLinkUri = LiveSurfaceProjector.sessionDeepLinkUri(sessionKey, hostId, gateId)
        val openIntent = PendingIntent.getActivity(
            context,
            notifId xor if (isCompletion) 0x1111 else 0,
            Intent(Intent.ACTION_VIEW, Uri.parse(deepLinkUri), context, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val displayBody = if (!isCompletion && !gateId.isNullOrBlank()) {
            "$body\n${context.getString(R.string.lock_open_to_approve)}"
        } else {
            body
        }
        val builder = NotificationCompat.Builder(
            context,
            if (isCompletion) CHANNEL_COMPLETION else CHANNEL_ATTENTION,
        )
            .setSmallIcon(R.drawable.ic_stat_herdall)
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(displayBody))
            .setPriority(if (isCompletion) NotificationCompat.PRIORITY_DEFAULT else NotificationCompat.PRIORITY_HIGH)
            .setCategory(if (isCompletion) NotificationCompat.CATEGORY_STATUS else NotificationCompat.CATEGORY_ALARM)
            .setAutoCancel(true)
            .setContentIntent(openIntent)

        if (!subText.isNullOrBlank()) {
            builder.setSubText(subText)
        }
        AgentIconBitmapRenderer.render(
            context = context,
            agentRaw = agentRaw,
            surfaceRaw = surfaceRaw,
            harnessName = harnessName,
        )?.let { iconBitmap ->
            builder.setLargeIcon(iconBitmap)
        }

        // Safe lock-screen triage actions ONLY: Decide on computer (Defer) + Mute. NEVER 1-tap Allow!
        if (!isCompletion) {
            if (!gateId.isNullOrBlank() && !payloadDigest.isNullOrBlank()) {
                val deferIntent = PendingIntent.getBroadcast(
                    context,
                    notifId xor 0x5A5A,
                    Intent(context, HerdallLiveActionReceiver::class.java).apply {
                        action = HerdallLiveActionReceiver.ACTION_DEFER_GATE
                        putExtra(HerdallLiveActionReceiver.EXTRA_SESSION_KEY, sessionKey)
                        putExtra(HerdallLiveActionReceiver.EXTRA_GATE_ID, gateId)
                        putExtra(HerdallLiveActionReceiver.EXTRA_PAYLOAD_DIGEST, payloadDigest)
                        if (!hostId.isNullOrBlank()) {
                            putExtra(HerdallLiveActionReceiver.EXTRA_HOST_ID, hostId)
                        }
                    },
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
                )
                builder.addAction(0, context.getString(R.string.lock_decide_on_computer), deferIntent)
            }
            val muteIntent = PendingIntent.getBroadcast(
                context,
                notifId xor 0x3C3C,
                Intent(context, HerdallLiveActionReceiver::class.java).apply {
                    action = HerdallLiveActionReceiver.ACTION_MUTE_SESSION
                    putExtra(HerdallLiveActionReceiver.EXTRA_SESSION_KEY, sessionKey)
                    if (!hostId.isNullOrBlank()) {
                        putExtra(HerdallLiveActionReceiver.EXTRA_HOST_ID, hostId)
                    }
                },
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            builder.addAction(0, context.getString(R.string.lock_mute), muteIntent)
        }

        val tag = if (isCompletion) TAG_COMPLETION else TAG_ATTENTION
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            return
        }
        try {
            NotificationManagerCompat.from(context).notify(
                tag,
                notifId,
                builder.build(),
            )
            if (!isCompletion) {
                deliveredSessions.add(scopedId)
            }
        } catch (_: SecurityException) {
            // Permission revoked mid-flight; ignore safely
        }
    }

    companion object {
        private const val CHANNEL_ATTENTION = "herdall_attention"
        private const val CHANNEL_COMPLETION = "herdall_completion"
        internal const val TAG_ATTENTION = "herdall_attention"
        private const val TAG_COMPLETION = "herdall_completion"
    }
}
