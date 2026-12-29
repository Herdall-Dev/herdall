package dev.herdall.android.service

import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import dev.herdall.android.HerdallApplication
import dev.herdall.shared.crypto.AndroidPlatformCrypto
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.relay.AndroidFcmAlertPayload
import dev.herdall.shared.relay.RelayEnvelopeCodec
import dev.herdall.shared.storage.AndroidSecureHostStore

/** A cloud machine hears up to two minutes later that the user muted a session, so this phone checks too. */
internal fun PairedHostConfig.isMuted(payload: AndroidFcmAlertPayload): Boolean =
    payload.sessionKey in cloud?.muted.orEmpty()

/**
 * Receives end-to-end encrypted data-only FCM pushes from `relay.herdall.dev`.
 * Decrypts locally using the paired computer's `e2eeKeyB64Url` without waking the Relay WebSocket
 * (preserving Android FCM Standby battery & Cloudflare DO hibernation).
 */
class HerdallMessagingService : FirebaseMessagingService() {
    override fun onNewToken(token: String) {
        super.onNewToken(token)
        (application as? HerdallApplication)?.runtime?.onFcmTokenUpdated(token)
    }

    override fun onMessageReceived(message: RemoteMessage) {
        super.onMessageReceived(message)
        val encB64 = message.data["e"]?.trim()
        if (encB64.isNullOrEmpty()) return

        val fleet = AndroidSecureHostStore(applicationContext).loadFleet()
        if (fleet.hosts.isEmpty()) return

        val rid = message.data["rid"]?.trim()?.takeIf { it.isNotEmpty() }
        val candidates = if (rid != null) {
            fleet.hosts.sortedByDescending { it.roomId == rid || it.hostId == rid }
        } else {
            fleet.hosts
        }

        val crypto = AndroidPlatformCrypto()
        for (config in candidates) {
            val e2eeKey = config.e2eeKeyB64Url?.takeIf { it.isNotBlank() } ?: continue
            val payload = RelayEnvelopeCodec.decryptAndroidFcmPayload(
                crypto = crypto,
                e2eeKeyB64Url = e2eeKey,
                deviceId = config.deviceId,
                envelopeB64 = encB64,
            ) ?: continue
            if (config.isMuted(payload)) return

            val notifier = (application as? HerdallApplication)?.runtime?.notifier
                ?: HerdallNotifier(applicationContext)
            notifier.notifyFromFcm(
                payload = payload,
                hostId = config.hostId,
                fallbackHostName = config.hostName,
                showHostBadge = fleet.hosts.size > 1,
            )
            return
        }
    }
}
