package dev.herdall.shared.cloud

import dev.herdall.shared.crypto.PlatformCrypto
import dev.herdall.shared.model.CloudAccess
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PairingUriParser
import dev.herdall.shared.relay.Base64Url

const val CLOUD_LINK_PREFIX = "herdall://cloud?"
private const val DEFAULT_RELAY_URL = "https://relay.herdall.dev"
private const val NONCE_BYTES = 12

/** What an item on the board is. The word is part of its place and of its seal. */
internal enum class CloudItemKind(val word: String) {
    SESSION("session"),
    DEVICE("device"),
}

/**
 * The user's own access to a cloud board: the place at the relay where cloud machines leave the
 * last state of their sessions, sealed end to end. Mirrors `CloudLink` and `BoardAccess` in
 * src/cloud/mod.rs, bit for bit; everything follows from the 32-byte [key].
 */
internal class CloudBoard(private val crypto: PlatformCrypto, key: ByteArray, private val relayUrl: String) {
    /** What cloud machines hold. It never goes to the relay, because the seal follows from it. */
    private val machineSecret = crypto.hkdf(key, "herdall-cloud-machine-v1")
    private val publishToken = derive(machineSecret, "herdall-cloud-publish-v1")
    private val viewToken = derive(key, "herdall-cloud-view-v1")
    private val sealKey = crypto.hkdf(machineSecret, "herdall-cloud-seal-v1")
    val boardId: String = hash("herdall-cloud-v1|${hash(publishToken)}|${hash(viewToken)}")

    /** The machines push alerts as the host of this room, so alerts and their grants name it. */
    val roomId: String = hash("herdall-room-v1|$publishToken")

    val authHeaders: Map<String, String> = mapOf(
        "Authorization" to "Bearer $viewToken",
        "X-Herdall-Cloud-Peer" to hash(publishToken),
    )

    fun url(path: String): String = "$relayUrl/v1/cloud/$boardId$path"

    fun slot(kind: CloudItemKind, id: String): String =
        Base64Url.encode(crypto.hmacSha256(sealKey, "${kind.word}|$id".encodeToByteArray()))

    fun seal(
        kind: CloudItemKind,
        slot: String,
        seq: Long,
        plain: ByteArray,
        nonce: ByteArray = crypto.randomBytes(NONCE_BYTES),
    ): String = Base64Url.encode(nonce + crypto.encryptAesGcm(sealKey, nonce, plain, aad(kind, slot, seq)))

    /** Null when the item was not written for this very place and number. */
    fun open(kind: CloudItemKind, slot: String, seq: Long, sealed: String): ByteArray? {
        val bytes = Base64Url.decode(sealed)?.takeIf { it.size > NONCE_BYTES } ?: return null
        val nonce = bytes.copyOfRange(0, NONCE_BYTES)
        return crypto.decryptAesGcm(sealKey, nonce, bytes.copyOfRange(NONCE_BYTES, bytes.size), aad(kind, slot, seq))
    }

    private fun aad(kind: CloudItemKind, slot: String, seq: Long): ByteArray =
        listOf("herdall-cloud-v1", boardId, kind.word, slot, seq.toString())
            .map { it.encodeToByteArray() }
            .fold(ByteArray(0)) { all, part ->
                all + byteArrayOf((part.size ushr 8).toByte(), part.size.toByte()) + part
            }

    private fun derive(key: ByteArray, info: String): String =
        Base64Url.encode(crypto.hkdf(key, info))

    private fun PlatformCrypto.hkdf(key: ByteArray, info: String): ByteArray =
        hkdfSha256(key, ByteArray(0), info.encodeToByteArray(), 32)

    private fun hash(text: String): String = Base64Url.encode(crypto.sha256(text.encodeToByteArray()))

    companion object {
        fun of(crypto: PlatformCrypto, config: PairedHostConfig): CloudBoard? {
            return of(crypto, config.cloud?.key ?: return null, config.relayUrl ?: return null)
        }

        fun of(crypto: PlatformCrypto, key: String, relayUrl: String): CloudBoard? {
            val keyBytes = Base64Url.decode(key)?.takeIf { it.size == 32 } ?: return null
            return CloudBoard(crypto, keyBytes, relayUrl)
        }

        /**
         * A cloud link as an entry next to the paired computers, with a new identity for this phone.
         * Null when [rawUri] is no link this app understands.
         */
        fun hostFromUri(
            crypto: PlatformCrypto,
            rawUri: String,
            name: String,
            allowLoopbackHttp: Boolean = false,
        ): PairedHostConfig? {
            val raw = rawUri.trim()
            if (!raw.startsWith(CLOUD_LINK_PREFIX)) return null
            val values = raw.removePrefix(CLOUD_LINK_PREFIX).split('&')
                .associate { it.substringBefore('=') to it.substringAfter('=', "") }
            if (values["v"] != "1") return null
            val key = values["k"].orEmpty()
            val keyBytes = Base64Url.decode(key)?.takeIf { it.size == 32 } ?: return null
            val relayUrl = values["r"]?.let { Base64Url.decode(it)?.decodeToString()?.trimEnd('/') ?: return null }
                ?: DEFAULT_RELAY_URL
            if (!PairingUriParser.isValidRelayUrl(relayUrl, allowLoopbackHttp)) return null
            val board = CloudBoard(crypto, keyBytes, relayUrl)
            val phoneSlot = Base64Url.encode(crypto.randomBytes(32))
            return PairedHostConfig(
                hostName = name,
                hosts = emptyList(),
                tlsPort = 0,
                fingerprintB64Url = "",
                // The machines derive the same id from the slot (`device_id` in src/cloud/publish.rs).
                deviceId = "cloud_${phoneSlot.take(22)}",
                deviceToken = phoneSlot,
                e2eeKeyB64Url = Base64Url.encode(crypto.randomBytes(32)),
                relayUrl = relayUrl,
                roomId = board.roomId,
                cloud = CloudAccess(key),
            )
        }
    }
}
