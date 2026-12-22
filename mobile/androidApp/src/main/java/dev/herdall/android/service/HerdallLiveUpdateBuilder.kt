package dev.herdall.android.service

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.drawable.Icon
import android.net.Uri
import android.os.Build
import android.os.Bundle
import androidx.annotation.RequiresApi
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import dev.herdall.android.MainActivity
import dev.herdall.android.R
import dev.herdall.shared.model.LiveSurfacePhase
import dev.herdall.shared.model.LiveSurfaceSnapshot

/**
 * Builds Android 16 (API 36) Promoted Ongoing Live Updates using native Notification.ProgressStyle
 * + android.requestPromotedOngoing + setShortCriticalText(...) with a native Progress + Chronometer
 * fallback for Android 10-15 (API 29-35).
 */
class HerdallLiveUpdateBuilder(private val context: Context) {

    init {
        ensureChannels()
    }

    private fun ensureChannels() {
        val mgr = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
            ?: return

        // IMPORTANCE_DEFAULT (not MIN) is required for Android 16 Live Update promotion;
        // null sound + no vibration keeps continuous progress updates silent.
        val liveChannel = NotificationChannel(
            CHANNEL_LIVE_UPDATES,
            "Live Agent & Run Updates",
            NotificationManager.IMPORTANCE_DEFAULT,
        ).apply {
            description = "Real-time progress, stage tracking, and status chip for active agents and loops"
            setSound(null, null)
            enableVibration(false)
            lockscreenVisibility = Notification.VISIBILITY_PUBLIC
        }

        val completedChannel = NotificationChannel(
            CHANNEL_COMPLETED,
            "Completed Runs",
            NotificationManager.IMPORTANCE_DEFAULT,
        ).apply {
            description = "Summary card when a long-running agent or loop finishes"
            setSound(null, null)
            enableVibration(false)
            lockscreenVisibility = Notification.VISIBILITY_PUBLIC
        }

        mgr.createNotificationChannel(liveChannel)
        mgr.createNotificationChannel(completedChannel)
    }

    fun buildActiveNotification(snapshot: LiveSurfaceSnapshot): Notification {
        val title = buildString {
            append(snapshot.title)
            if (!snapshot.heroMetric.isNullOrBlank()) {
                append(" · ")
                append(snapshot.heroMetric)
            }
        }
        val contentText = "${snapshot.harnessName} · ${snapshot.detail}"
        val subText = buildSubText(snapshot)
        val pct = ((snapshot.progressFraction ?: 0f) * 100f).toInt().coerceIn(0, 100)
        val openSessionIntent = buildSessionPendingIntent(snapshot.deepLinkUri, snapshot.sessionKey.hashCode())
        val largeIcon = AgentIconBitmapRenderer.render(
            context = context,
            agentRaw = snapshot.agentRawName,
            surfaceRaw = snapshot.surfaceRawName,
            harnessName = snapshot.harnessName,
        )

        if (Build.VERSION.SDK_INT >= 36) {
            return buildActiveApi36Notification(
                snapshot = snapshot,
                title = title,
                contentText = contentText,
                subText = subText,
                pct = pct,
                openSessionIntent = openSessionIntent,
                largeIcon = largeIcon,
            )
        }

        val indeterminate = !snapshot.isDeterminate && snapshot.progressFraction == null
        val expanded = buildExpandedText(snapshot, contentText)

        val builder = NotificationCompat.Builder(context, CHANNEL_LIVE_UPDATES)
            .setSmallIcon(R.drawable.ic_stat_herdall)
            .setContentTitle(title)
            .setContentText(contentText)
            .setSubText(subText)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setCategory(NotificationCompat.CATEGORY_PROGRESS)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setContentIntent(openSessionIntent)
            .setProgress(100, pct, indeterminate)
            .setStyle(NotificationCompat.BigTextStyle().bigText(expanded))

        if (largeIcon != null) {
            builder.setLargeIcon(largeIcon)
        }

        if (snapshot.startedAtMs > 0L) {
            builder
                .setShowWhen(true)
                .setWhen(snapshot.startedAtMs)
                .setUsesChronometer(true)
        }

        if (!snapshot.isMuted) {
            builder.addAction(0, context.getString(R.string.lock_mute), buildMutePendingIntent(snapshot.sessionKey))
        }
        builder.addAction(0, context.getString(R.string.lock_dismiss), buildDismissLivePendingIntent())

        return builder.build()
    }

    @RequiresApi(36)
    private fun buildActiveApi36Notification(
        snapshot: LiveSurfaceSnapshot,
        title: String,
        contentText: String,
        subText: String,
        pct: Int,
        openSessionIntent: PendingIntent,
        largeIcon: android.graphics.Bitmap?,
    ): Notification {
        // Android 16 Live Updates promotion (no colorized/groupSummary/customViews to stay eligible)
        val builder = Notification.Builder(context, CHANNEL_LIVE_UPDATES)
            .setSmallIcon(R.drawable.ic_stat_herdall)
            .setContentTitle(title)
            .setContentText(contentText)
            .setSubText(subText)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setCategory(Notification.CATEGORY_PROGRESS)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setContentIntent(openSessionIntent)
            .setShortCriticalText(snapshot.compactChipText)
            .addExtras(
                Bundle().apply {
                    putBoolean(EXTRA_REQUEST_PROMOTED_ONGOING, true)
                },
            )
            .setStyle(buildNativeProgressStyle(snapshot, pct))

        if (largeIcon != null) {
            builder.setLargeIcon(largeIcon)
        }

        if (snapshot.startedAtMs > 0L) {
            builder
                .setShowWhen(true)
                .setWhen(snapshot.startedAtMs)
                .setUsesChronometer(true)
        }

        if (!snapshot.isMuted) {
            builder.addAction(
                Notification.Action.Builder(
                    null as Icon?,
                    context.getString(R.string.lock_mute),
                    buildMutePendingIntent(snapshot.sessionKey),
                ).build(),
            )
        }
        builder.addAction(
            Notification.Action.Builder(
                null as Icon?,
                context.getString(R.string.lock_dismiss),
                buildDismissLivePendingIntent(),
            ).build(),
        )

        return builder.build()
    }

    @RequiresApi(36)
    private fun buildNativeProgressStyle(
        snapshot: LiveSurfaceSnapshot,
        pct: Int,
    ): Notification.ProgressStyle {
        val style = Notification.ProgressStyle()
        val accent = phaseColor(snapshot.phase)

        if (snapshot.steps.size >= 2) {
            val count = snapshot.steps.size
            val baseLen = 100 / count
            var remaining = 100
            var cursor = 0

            snapshot.steps.forEachIndexed { idx, step ->
                val len = if (idx == count - 1) remaining else baseLen
                remaining -= len
                val color = when (step.state) {
                    "done" -> COLOR_RUNNING
                    "active" -> accent
                    "error" -> COLOR_ERROR
                    else -> COLOR_PENDING
                }
                style.addProgressSegment(
                    Notification.ProgressStyle.Segment(len).setColor(color),
                )
                cursor += len
                if (idx < count - 1) {
                    val pointColor = when (step.state) {
                        "done" -> COLOR_RUNNING
                        "error" -> COLOR_ERROR
                        else -> COLOR_PENDING
                    }
                    style.addProgressPoint(
                        Notification.ProgressStyle.Point(cursor).setColor(pointColor),
                    )
                }
            }
            style.setProgress(pct)
            style.setStyledByProgress(false)
        } else if (snapshot.progressFraction != null) {
            style.addProgressSegment(
                Notification.ProgressStyle.Segment(100).setColor(accent),
            )
            style.setProgress(pct)
            style.setStyledByProgress(true)
        } else {
            style.setProgressIndeterminate(true)
        }

        return style
    }

    fun postCompletionSummary(snapshot: LiveSurfaceSnapshot) {
        val title = "${snapshot.title} · ${context.getString(R.string.notif_completed_suffix)}"
        val body = buildString {
            if (!snapshot.heroMetric.isNullOrBlank()) {
                append(snapshot.heroMetric)
                append(" · ")
            }
            append(snapshot.detail)
        }
        val openIntent = buildSessionPendingIntent(snapshot.deepLinkUri, snapshot.sessionKey.hashCode() + 17)
        val largeIcon = AgentIconBitmapRenderer.render(
            context = context,
            agentRaw = snapshot.agentRawName,
            surfaceRaw = snapshot.surfaceRawName,
            harnessName = snapshot.harnessName,
        )

        val builder = NotificationCompat.Builder(context, CHANNEL_COMPLETED)
            .setSmallIcon(R.drawable.ic_stat_herdall)
            .setContentTitle(title)
            .setContentText(body)
            .setSubText(snapshot.harnessName)
            .setAutoCancel(true)
            .setOngoing(false)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setContentIntent(openIntent)

        if (largeIcon != null) {
            builder.setLargeIcon(largeIcon)
        }
        val notif = builder.build()

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            return
        }

        try {
            NotificationManagerCompat.from(context).notify(
                TAG_COMPLETED,
                snapshot.sessionKey.hashCode(),
                notif,
            )
        } catch (_: SecurityException) {
            // Permission revoked mid-flight; ignore safely
        }
    }

    private fun buildSubText(snapshot: LiveSurfaceSnapshot): String {
        val parts = mutableListOf<String>()
        if (snapshot.harnessName.isNotBlank()) parts += snapshot.harnessName
        if (snapshot.waitingCount > 0) parts += "${snapshot.waitingCount} waiting"
        if (snapshot.errorCount > 0) parts += "${snapshot.errorCount} error"
        if (snapshot.runningCount > 0 && (snapshot.runningCount > 1 || snapshot.waitingCount > 0 || snapshot.errorCount > 0)) {
            parts += "${snapshot.runningCount} live"
        }
        return if (parts.isNotEmpty()) parts.joinToString(" · ") else snapshot.hostName
    }

    private fun buildExpandedText(snapshot: LiveSurfaceSnapshot, base: String): String {
        if (snapshot.queueItems.size > 1) {
            val rows = snapshot.queueItems.take(3).joinToString("\n") { row ->
                "[${row.badgeLabel}] ${row.agentName} · ${row.summary}"
            }
            val footerParts = buildList {
                if (snapshot.runningCount > 0) {
                    add(context.getString(R.string.lock_agents_running_count, snapshot.runningCount))
                }
                if (snapshot.waitingCount > 0) {
                    add(context.getString(R.string.lock_open_to_approve))
                }
            }
            return if (footerParts.isNotEmpty()) "$rows\n${footerParts.joinToString(" · ")}" else rows
        }
        if (snapshot.steps.isEmpty()) {
            return if (snapshot.waitingCount > 0) {
                "$base\n${context.getString(R.string.lock_open_to_approve)}"
            } else {
                base
            }
        }
        val stepTrack = snapshot.steps.joinToString("  ·  ") { step ->
            val mark = when (step.state) {
                "done" -> "✓"
                "active" -> "●"
                "error" -> "!"
                else -> "○"
            }
            "$mark ${step.label}"
        }
        return if (snapshot.waitingCount > 0) {
            "$base\n$stepTrack\n${context.getString(R.string.lock_open_to_approve)}"
        } else {
            "$base\n$stepTrack"
        }
    }

    private fun phaseColor(phase: LiveSurfacePhase): Int = when (phase) {
        LiveSurfacePhase.RUNNING, LiveSurfacePhase.COMPLETED -> COLOR_RUNNING
        LiveSurfacePhase.WAITING -> COLOR_WAITING
        LiveSurfacePhase.ERROR -> COLOR_ERROR
    }

    private fun buildSessionPendingIntent(deepLinkUri: String, requestCode: Int): PendingIntent =
        PendingIntent.getActivity(
            context,
            requestCode,
            Intent(Intent.ACTION_VIEW, Uri.parse(deepLinkUri), context, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

    private fun buildMutePendingIntent(sessionKey: String): PendingIntent =
        PendingIntent.getBroadcast(
            context,
            sessionKey.hashCode() xor 0x5A5A,
            Intent(context, HerdallLiveActionReceiver::class.java).apply {
                action = HerdallLiveActionReceiver.ACTION_MUTE_SESSION
                putExtra(HerdallLiveActionReceiver.EXTRA_SESSION_KEY, sessionKey)
            },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

    private fun buildDismissLivePendingIntent(): PendingIntent =
        PendingIntent.getBroadcast(
            context,
            REQ_DISMISS_LIVE,
            Intent(context, HerdallLiveActionReceiver::class.java).apply {
                action = HerdallLiveActionReceiver.ACTION_DISMISS_LIVE
            },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

    companion object {
        const val CHANNEL_LIVE_UPDATES = "herdall_live_updates"
        const val CHANNEL_COMPLETED = "herdall_completed"
        const val NOTIFICATION_ID_LIVE = 7337

        private const val EXTRA_REQUEST_PROMOTED_ONGOING = "android.requestPromotedOngoing"
        private const val TAG_COMPLETED = "herdall_completed"
        private const val REQ_DISMISS_LIVE = 1002

        private const val COLOR_RUNNING = 0xFF34D399.toInt()
        private const val COLOR_WAITING = 0xFFFFB340.toInt()
        private const val COLOR_ERROR = 0xFFFF6B6B.toInt()
        private const val COLOR_PENDING = 0xFF475569.toInt()
    }
}
