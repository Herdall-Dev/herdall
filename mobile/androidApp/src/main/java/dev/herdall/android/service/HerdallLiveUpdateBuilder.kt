package dev.herdall.android.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import androidx.annotation.RequiresApi
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import dev.herdall.android.MainActivity
import dev.herdall.android.R
import dev.herdall.shared.model.InboxSection
import dev.herdall.shared.model.LiveSurfaceProjector

/**
 * One quiet notification for all agents: who needs somebody and how long the first request stays
 * open. On Android 16 it is a Live Update with a status bar chip, before that an ongoing
 * notification. It opens, leaves the answer to the computer and mutes; it never answers.
 */
class HerdallLiveUpdateBuilder(private val context: Context) {

    init {
        // A Live Update needs at least IMPORTANCE_DEFAULT; without sound it stays silent.
        val channel = NotificationChannel(
            CHANNEL_LIVE_UPDATES,
            context.getString(R.string.channel_live),
            NotificationManager.IMPORTANCE_DEFAULT,
        ).apply {
            setSound(null, null)
            enableVibration(false)
            lockscreenVisibility = Notification.VISIBILITY_PUBLIC
        }
        context.getSystemService(NotificationManager::class.java)?.createNotificationChannel(channel)
    }

    /** [canAnswer] is `HostCapabilities.canApprove`: only then does the computer take a request back. */
    fun build(
        glance: AgentsGlance,
        hostId: String?,
        hideDetails: Boolean,
        canAnswer: Boolean,
        nowMs: Long,
    ): Notification {
        val first = glance.rows.first()
        val gate = first.session.waiting?.gate?.takeIf { it.expiresAtMs > nowMs }
        val lines = when {
            hideDetails -> emptyList()
            glance.section == InboxSection.WORKING -> glance.rows.take(MAX_LINES).map { "${it.title}: ${it.line}" }
            else -> glance.rows.filter { it.section != InboxSection.WORKING }.take(MAX_LINES).map { it.line }
        }
        val content = LiveContent(
            title = title(glance),
            summary = context.getString(R.string.live_working, glance.working)
                .takeIf { glance.working > 0 && glance.section != InboxSection.WORKING },
            lines = lines,
            chip = chip(glance),
            color = ContextCompat.getColor(
                context,
                when (glance.section) {
                    InboxSection.NEEDS_YOU -> R.color.state_ask
                    InboxSection.FAILED -> R.color.state_fail
                    else -> R.color.brand
                },
            ),
            endsAtMs = gate?.expiresAtMs,
            open = openIntent(first.sessionKey, gate?.gateId, hostId),
            deferAction = gate?.takeIf { canAnswer && it.remoteAllowed }?.let {
                HerdallLiveActionReceiver.deferIntent(
                    context, REQUEST_DEFER, first.sessionKey, it.gateId, it.payloadDigest, hostId,
                )
            },
            muteAction = HerdallLiveActionReceiver.muteIntent(context, REQUEST_MUTE, first.sessionKey, hostId),
        )
        return if (Build.VERSION.SDK_INT >= 36) buildLiveUpdate(content) else buildOngoing(content)
    }

    private class LiveContent(
        val title: String,
        val summary: String?,
        val lines: List<String>,
        val chip: String,
        val color: Int,
        val endsAtMs: Long?,
        val open: PendingIntent,
        val deferAction: PendingIntent?,
        val muteAction: PendingIntent,
    )

    private fun title(glance: AgentsGlance): String {
        val resources = context.resources
        return when (glance.section) {
            InboxSection.NEEDS_YOU ->
                resources.getQuantityString(R.plurals.glance_need_you, glance.needsYou, glance.needsYou)
            InboxSection.FAILED -> resources.getQuantityString(R.plurals.glance_failed, glance.failed, glance.failed)
            else -> resources.getQuantityString(R.plurals.glance_working, glance.working, glance.working)
        }
    }

    /** At most seven characters, or Android shows only the icon. */
    private fun chip(glance: AgentsGlance): String = when (glance.section) {
        InboxSection.NEEDS_YOU -> context.getString(R.string.live_chip_wait, glance.needsYou)
        InboxSection.FAILED -> context.getString(R.string.live_chip_failed, glance.failed)
        else -> context.getString(R.string.live_chip_working, glance.working)
    }

    private fun buildOngoing(content: LiveContent): Notification {
        val builder = NotificationCompat.Builder(context, CHANNEL_LIVE_UPDATES)
            .setSmallIcon(R.drawable.ic_stat_herdall)
            .setColor(content.color)
            .setContentTitle(content.title)
            .setSubText(content.summary)
            // From Android 14 on, an ongoing notification can be swiped away as well.
            .setOngoing(Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
            .setOnlyAlertOnce(true)
            .setCategory(NotificationCompat.CATEGORY_PROGRESS)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setContentIntent(content.open)
            .setDeleteIntent(dismissIntent())
            .setShowWhen(content.endsAtMs != null)
        if (content.lines.isNotEmpty()) {
            builder.setContentText(content.lines.first())
                .setStyle(NotificationCompat.BigTextStyle().bigText(content.lines.joinToString("\n")))
        }
        content.endsAtMs?.let {
            builder.setWhen(it).setUsesChronometer(true).setChronometerCountDown(true)
        }
        builder.addAction(0, context.getString(R.string.alert_open), content.open)
        content.deferAction?.let {
            builder.addAction(0, context.getString(R.string.alert_answer_on_computer), it)
        }
        builder.addAction(0, context.getString(R.string.menu_mute), content.muteAction)
        return builder.build()
    }

    @RequiresApi(36)
    private fun buildLiveUpdate(content: LiveContent): Notification {
        // Custom views, a coloured background and group summaries would all prevent the promotion.
        val builder = Notification.Builder(context, CHANNEL_LIVE_UPDATES)
            .setSmallIcon(R.drawable.ic_stat_herdall)
            .setColor(content.color)
            .setContentTitle(content.title)
            .setSubText(content.summary)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setCategory(Notification.CATEGORY_PROGRESS)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setContentIntent(content.open)
            .setDeleteIntent(dismissIntent())
            .setShortCriticalText(content.chip)
            .setShowWhen(content.endsAtMs != null)
            .addExtras(Bundle().apply { putBoolean(EXTRA_REQUEST_PROMOTED_ONGOING, true) })
        if (content.lines.isNotEmpty()) {
            builder.setContentText(content.lines.first())
                .setStyle(Notification.BigTextStyle().bigText(content.lines.joinToString("\n")))
        }
        content.endsAtMs?.let {
            builder.setWhen(it).setUsesChronometer(true).setChronometerCountDown(true)
        }
        fun action(text: Int, intent: PendingIntent) {
            builder.addAction(Notification.Action.Builder(null, context.getString(text), intent).build())
        }
        action(R.string.alert_open, content.open)
        content.deferAction?.let { action(R.string.alert_answer_on_computer, it) }
        action(R.string.menu_mute, content.muteAction)
        return builder.build()
    }

    private fun openIntent(sessionKey: String, gateId: String?, hostId: String?): PendingIntent =
        PendingIntent.getActivity(
            context,
            REQUEST_OPEN,
            Intent(
                Intent.ACTION_VIEW,
                Uri.parse(LiveSurfaceProjector.sessionDeepLinkUri(sessionKey, hostId, gateId)),
                context,
                MainActivity::class.java,
            ).apply { flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

    private fun dismissIntent(): PendingIntent =
        PendingIntent.getBroadcast(
            context,
            REQUEST_DISMISS,
            Intent(context, HerdallLiveActionReceiver::class.java).apply {
                action = HerdallLiveActionReceiver.ACTION_DISMISS_LIVE
            },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

    companion object {
        const val NOTIFICATION_ID_LIVE = 7337
        private const val CHANNEL_LIVE_UPDATES = "herdall_live_updates"
        private const val EXTRA_REQUEST_PROMOTED_ONGOING = "android.requestPromotedOngoing"
        private const val MAX_LINES = 3
        private const val REQUEST_OPEN = 1000
        private const val REQUEST_MUTE = 1001
        private const val REQUEST_DISMISS = 1002
        private const val REQUEST_DEFER = 1003
    }
}
