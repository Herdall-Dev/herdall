package dev.herdall.android.service

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationManagerCompat
import dev.herdall.android.HerdallApplication

/**
 * Handles safe lock-screen notification actions (Decide on computer / Defer, Mute, Dismiss).
 * ARCHITECTURAL RED LINE: NEVER exposes 1-tap Allow from notifications or lock screen.
 * Uses `goAsync()` for network actions so Android does not freeze the process mid-request.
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
    }
}
