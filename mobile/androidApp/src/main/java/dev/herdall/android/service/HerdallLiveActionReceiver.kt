package dev.herdall.android.service

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationManagerCompat
import dev.herdall.android.HerdallApplication

/**
 * The two things a notification can do besides opening the app: leave the answer to the computer and
 * mute. Allow, Deny and More time must never be added here. Network calls run under `goAsync()` so
 * Android does not freeze the process in the middle of a request.
 */
class HerdallLiveActionReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent?) {
        val runtime = (context.applicationContext as? HerdallApplication)?.runtime ?: return
        when (intent?.action) {
            ACTION_MUTE_SESSION -> {
                val key = intent.getStringExtra(EXTRA_SESSION_KEY)?.trim()
                val hostId = intent.getStringExtra(EXTRA_HOST_ID)?.trim()?.takeIf { it.isNotEmpty() }
                if (!key.isNullOrEmpty()) {
                    val scopedId = "${hostId ?: "default"}:$key"
                    runCatching {
                        val nm = NotificationManagerCompat.from(context)
                        nm.cancel(HerdallNotifier.TAG_ATTENTION, scopedId.hashCode())
                        nm.cancel(HerdallNotifier.TAG_ATTENTION, key.hashCode())
                    }
                    val pendingResult = goAsync()
                    runtime.runBackgroundAction(pendingResult) {
                        runtime.controller.muteSessionBackground(key, muted = true, hostId = hostId)
                    }
                }
            }

            ACTION_DEFER_GATE -> {
                val key = intent.getStringExtra(EXTRA_SESSION_KEY)?.trim()
                val gateId = intent.getStringExtra(EXTRA_GATE_ID)?.trim()
                val digest = intent.getStringExtra(EXTRA_PAYLOAD_DIGEST)?.trim()
                val hostId = intent.getStringExtra(EXTRA_HOST_ID)?.trim()?.takeIf { it.isNotEmpty() }
                if (!gateId.isNullOrEmpty() && !digest.isNullOrEmpty()) {
                    if (!key.isNullOrEmpty()) {
                        val scopedId = "${hostId ?: "default"}:$key"
                        runCatching {
                            val nm = NotificationManagerCompat.from(context)
                            nm.cancel(HerdallNotifier.TAG_ATTENTION, scopedId.hashCode())
                            nm.cancel(HerdallNotifier.TAG_ATTENTION, key.hashCode())
                        }
                    }
                    val pendingResult = goAsync()
                    runtime.runBackgroundAction(pendingResult) {
                        runtime.controller.deferGateBackground(gateId, digest, hostId = hostId)
                    }
                }
            }

            ACTION_DISMISS_LIVE -> {
                runtime.dismissLiveUpdateCard()
            }
        }
    }

    companion object {
        const val ACTION_MUTE_SESSION = "dev.herdall.android.action.MUTE_SESSION"
        const val ACTION_DEFER_GATE = "dev.herdall.android.action.DEFER_GATE"
        const val ACTION_DISMISS_LIVE = "dev.herdall.android.action.DISMISS_LIVE"
        const val EXTRA_SESSION_KEY = "session_key"
        const val EXTRA_GATE_ID = "gate_id"
        const val EXTRA_PAYLOAD_DIGEST = "payload_digest"
        const val EXTRA_HOST_ID = "host_id"

        fun muteIntent(context: Context, requestCode: Int, sessionKey: String, hostId: String?): PendingIntent =
            broadcast(context, requestCode, ACTION_MUTE_SESSION, hostId) {
                putExtra(EXTRA_SESSION_KEY, sessionKey)
            }

        fun deferIntent(
            context: Context,
            requestCode: Int,
            sessionKey: String,
            gateId: String,
            payloadDigest: String,
            hostId: String?,
        ): PendingIntent = broadcast(context, requestCode, ACTION_DEFER_GATE, hostId) {
            putExtra(EXTRA_SESSION_KEY, sessionKey)
            putExtra(EXTRA_GATE_ID, gateId)
            putExtra(EXTRA_PAYLOAD_DIGEST, payloadDigest)
        }

        private fun broadcast(
            context: Context,
            requestCode: Int,
            action: String,
            hostId: String?,
            extras: Intent.() -> Unit,
        ): PendingIntent {
            val intent = Intent(context, HerdallLiveActionReceiver::class.java).setAction(action).apply(extras)
            if (!hostId.isNullOrBlank()) intent.putExtra(EXTRA_HOST_ID, hostId)
            return PendingIntent.getBroadcast(
                context,
                requestCode,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
        }
    }
}
