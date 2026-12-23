package dev.herdall.shared.relay

import dev.herdall.shared.crypto.PlatformCrypto
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

object Base64Url {
    private const val ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
    private val DECODE_TABLE = IntArray(128) { -1 }.apply {
        for (i in ALPHABET.indices) {
            this[ALPHABET[i].code] = i
        }
    }

    fun encode(bytes: ByteArray): String {
        if (bytes.isEmpty()) return ""
        val out = StringBuilder(((bytes.size + 2) / 3) * 4)
        var i = 0
        while (i < bytes.size) {
            val b0 = bytes[i].toInt() and 0xFF
            val has1 = i + 1 < bytes.size
            val has2 = i + 2 < bytes.size
            val b1 = if (has1) bytes[i + 1].toInt() and 0xFF else 0
            val b2 = if (has2) bytes[i + 2].toInt() and 0xFF else 0

            out.append(ALPHABET[(b0 ushr 2) and 0x3F])
            out.append(ALPHABET[((b0 and 0x03) shl 4) or ((b1 ushr 4) and 0x0F)])
            if (has1) {
                out.append(ALPHABET[((b1 and 0x0F) shl 2) or ((b2 ushr 6) and 0x03)])
            }
            if (has2) {
                out.append(ALPHABET[b2 and 0x3F])
            }
            i += 3
        }
        return out.toString()
    }

    fun decode(input: String): ByteArray? {
        val s = input.trim()
        if (s.isEmpty()) return ByteArray(0)
        val rem = s.length % 4
        if (rem == 1) return null
        val fullGroups = s.length / 4
        val outLen = fullGroups * 3 + when (rem) {
            2 -> 1
            3 -> 2
            else -> 0
        }
        val out = ByteArray(outLen)
        var inIdx = 0
        var outIdx = 0

        fun valOf(ch: Char): Int {
            val code = ch.code
            return if (code in 0..127) DECODE_TABLE[code] else -1
        }

        repeat(fullGroups) {
            val c0 = valOf(s[inIdx++])
            val c1 = valOf(s[inIdx++])
            val c2 = valOf(s[inIdx++])
            val c3 = valOf(s[inIdx++])
            if (c0 < 0 || c1 < 0 || c2 < 0 || c3 < 0) return null
            val triple = (c0 shl 18) or (c1 shl 12) or (c2 shl 6) or c3
            out[outIdx++] = ((triple ushr 16) and 0xFF).toByte()
            out[outIdx++] = ((triple ushr 8) and 0xFF).toByte()
            out[outIdx++] = (triple and 0xFF).toByte()
        }

        when (rem) {
            2 -> {
                val c0 = valOf(s[inIdx++])
                val c1 = valOf(s[inIdx])
                if (c0 < 0 || c1 < 0) return null
                out[outIdx] = (((c0 shl 2) or (c1 ushr 4)) and 0xFF).toByte()
            }
            3 -> {
                val c0 = valOf(s[inIdx++])
                val c1 = valOf(s[inIdx++])
                val c2 = valOf(s[inIdx])
                if (c0 < 0 || c1 < 0 || c2 < 0) return null
                out[outIdx++] = (((c0 shl 2) or (c1 ushr 4)) and 0xFF).toByte()
                out[outIdx] = ((((c1 and 0x0F) shl 4) or (c2 ushr 2)) and 0xFF).toByte()
            }
        }
        return out
    }
}

@Serializable
data class AndroidFcmAlertPayload(
    val title: String,
    val body: String,
    @SerialName("session_key") val sessionKey: String,
    val status: String,
    @SerialName("since_ms") val sinceMs: Long,
    @SerialName("is_completion") val isCompletion: Boolean = false,
    @SerialName("gate_id") val gateId: String? = null,
    @SerialName("payload_digest") val payloadDigest: String? = null,
    val agent: String? = null,
    val surface: String? = null,
    @SerialName("harness_name") val harnessName: String? = null,
    val subtitle: String? = null,
    @SerialName("host_name") val hostName: String? = null,
    @SerialName("room_id") val roomId: String? = null,
    /** Absent for session alerts, `quota_low` when an account limit runs low. */
    val kind: String? = null,
    /** `5h` or `7d`. */
    @SerialName("quota_window") val quotaWindow: String? = null,
    @SerialName("remaining_pct") val remainingPct: Int? = null,
    @SerialName("resets_at_ms") val resetsAtMs: Long? = null,
)

data class DerivedSessionKeys(
    val sessionId: ByteArray,
    val keyC2h: ByteArray,
    val keyH2c: ByteArray,
)

object RelayEnvelopeCodec {
    const val FRAME_VERSION_V1: Byte = 0x01
    const val DIR_C2H: Int = 1
    const val DIR_H2C: Int = 2
    const val MAX_SAFE_SEQ: Long = Long.MAX_VALUE - 1L

    internal val fcmJson = Json {
        ignoreUnknownKeys = true
        isLenient = true
        coerceInputValues = true
    }

    fun constantTimeEqualsBytes(a: ByteArray, b: ByteArray): Boolean {
        if (a.size != b.size) return false
        var diff = 0
        for (i in a.indices) {
            diff = diff or ((a[i].toInt() and 0xFF) xor (b[i].toInt() and 0xFF))
        }
        return diff == 0
    }

    /** Length-prefixed AAD encoder: `u16_be(part.size) || part` for each part. */
    fun encodeAad(vararg parts: ByteArray): ByteArray {
        var total = 0
        for (p in parts) {
            require(p.size <= 65535) { "AAD part exceeds 65535 bytes: ${p.size}" }
            total += 2 + p.size
        }
        val out = ByteArray(total)
        var offset = 0
        for (p in parts) {
            out[offset++] = ((p.size ushr 8) and 0xFF).toByte()
            out[offset++] = (p.size and 0xFF).toByte()
            p.copyInto(out, destinationOffset = offset)
            offset += p.size
        }
        return out
    }

    fun deriveRoomId(crypto: PlatformCrypto, hostSecret: String): String =
        Base64Url.encode(crypto.sha256("herdall-room-v1|$hostSecret".encodeToByteArray()))

    fun deriveRoomGateKey(crypto: PlatformCrypto, hostSecret: String): ByteArray =
        crypto.hkdfSha256(
            ikm = hostSecret.encodeToByteArray(),
            salt = ByteArray(0),
            info = "herdall-relay-gate-v1".encodeToByteArray(),
            length = 32,
        )

    fun computeRevocationProof(
        crypto: PlatformCrypto,
        e2eeKey32: ByteArray,
        roomId: String,
        deviceId: String,
    ): String {
        val mac = crypto.hmacSha256(
            e2eeKey32,
            "herdall-revoked-v1|$roomId|$deviceId".encodeToByteArray(),
        )
        return Base64Url.encode(mac)
    }

    fun verifyRevocationProof(
        crypto: PlatformCrypto,
        e2eeKeyB64Url: String,
        roomId: String,
        deviceId: String,
        candidateProof: String,
    ): Boolean {
        val key32 = Base64Url.decode(e2eeKeyB64Url) ?: return false
        if (key32.size != 32) return false
        val expected = computeRevocationProof(crypto, key32, roomId, deviceId)
        return constantTimeEqualsBytes(
            expected.encodeToByteArray(),
            candidateProof.trim().encodeToByteArray(),
        )
    }

    fun computeClientInitMac(
        crypto: PlatformCrypto,
        e2eeKey32: ByteArray,
        roomId: String,
        deviceId: String,
        cNonce32: ByteArray,
        cPub65: ByteArray,
    ): ByteArray {
        val aad = encodeAad(
            "c2h-init".encodeToByteArray(),
            roomId.encodeToByteArray(),
            deviceId.encodeToByteArray(),
            cNonce32,
            cPub65,
        )
        return crypto.hmacSha256(e2eeKey32, aad)
    }

    fun computeHostInitMac(
        crypto: PlatformCrypto,
        e2eeKey32: ByteArray,
        roomId: String,
        deviceId: String,
        cNonce32: ByteArray,
        cPub65: ByteArray,
        hNonce32: ByteArray,
        hPub65: ByteArray,
    ): ByteArray {
        val aad = encodeAad(
            "h2c-init".encodeToByteArray(),
            roomId.encodeToByteArray(),
            deviceId.encodeToByteArray(),
            cNonce32,
            cPub65,
            hNonce32,
            hPub65,
        )
        return crypto.hmacSha256(e2eeKey32, aad)
    }

    fun deriveSessionKeys(
        crypto: PlatformCrypto,
        e2eeKey32: ByteArray,
        ecdhSs32: ByteArray,
        roomId: String,
        deviceId: String,
        cNonce32: ByteArray,
        hNonce32: ByteArray,
    ): DerivedSessionKeys {
        val salt = cNonce32 + hNonce32
        val sessionId = crypto.sha256(salt)
        val ikm = e2eeKey32 + ecdhSs32
        val infoC2h = encodeAad(
            "herdall-sess-v1".encodeToByteArray(),
            roomId.encodeToByteArray(),
            deviceId.encodeToByteArray(),
            "c2h".encodeToByteArray(),
        )
        val infoH2c = encodeAad(
            "herdall-sess-v1".encodeToByteArray(),
            roomId.encodeToByteArray(),
            deviceId.encodeToByteArray(),
            "h2c".encodeToByteArray(),
        )
        return DerivedSessionKeys(
            sessionId = sessionId,
            keyC2h = crypto.hkdfSha256(ikm, salt, infoC2h, 32),
            keyH2c = crypto.hkdfSha256(ikm, salt, infoH2c, 32),
        )
    }

    fun encryptSessionFrameRaw(
        crypto: PlatformCrypto,
        key32: ByteArray,
        sessionId32: ByteArray,
        roomId: String,
        deviceId: String,
        dir: Int,
        dirStr: String,
        seq: Long,
        plaintext: ByteArray,
    ): ByteArray {
        require(seq in 1L..MAX_SAFE_SEQ) { "Invalid sequence number: $seq" }
        val seqBe = longToBe8(seq)
        val nonce = intToBe4(dir) + seqBe
        val aad = encodeAad(
            "herdall-e2ee-v1".encodeToByteArray(),
            sessionId32,
            roomId.encodeToByteArray(),
            deviceId.encodeToByteArray(),
            dirStr.encodeToByteArray(),
            seqBe,
        )
        val ct = crypto.encryptAesGcm(key32, nonce, plaintext, aad)
        val out = ByteArray(1 + 8 + ct.size)
        out[0] = FRAME_VERSION_V1
        seqBe.copyInto(out, destinationOffset = 1)
        ct.copyInto(out, destinationOffset = 9)
        return out
    }

    fun decryptSessionFrameRaw(
        crypto: PlatformCrypto,
        key32: ByteArray,
        sessionId32: ByteArray,
        roomId: String,
        deviceId: String,
        dir: Int,
        dirStr: String,
        maxRxSeq: Long,
        frameBytes: ByteArray,
    ): Pair<Long, ByteArray>? {
        if (frameBytes.size < 1 + 8 + 16) return null
        if (frameBytes[0] != FRAME_VERSION_V1) return null
        val seqBe = frameBytes.copyOfRange(1, 9)
        val seq = be8ToLong(seqBe)
        if (seq <= 0L || seq > MAX_SAFE_SEQ || seq <= maxRxSeq) return null
        val nonce = intToBe4(dir) + seqBe
        val aad = encodeAad(
            "herdall-e2ee-v1".encodeToByteArray(),
            sessionId32,
            roomId.encodeToByteArray(),
            deviceId.encodeToByteArray(),
            dirStr.encodeToByteArray(),
            seqBe,
        )
        val ctAndTag = frameBytes.copyOfRange(9, frameBytes.size)
        val pt = crypto.decryptAesGcm(key32, nonce, ctAndTag, aad) ?: return null
        return seq to pt
    }

    // --- Remote Pairing ECDH ---

    fun encryptPairRequest(
        crypto: PlatformCrypto,
        code: String,
        fpBytes32: ByteArray,
        roomId: String,
        cPub65: ByteArray,
        nonce12: ByteArray,
        plaintext: ByteArray,
    ): ByteArray {
        val key = crypto.hkdfSha256(
            ikm = code.trim().encodeToByteArray(),
            salt = fpBytes32,
            info = "herdall-pair-req-v1".encodeToByteArray(),
            length = 32,
        )
        val aad = encodeAad(
            "herdall-pair-req-v1".encodeToByteArray(),
            roomId.encodeToByteArray(),
            cPub65,
        )
        return crypto.encryptAesGcm(key, nonce12, plaintext, aad)
    }

    fun decryptPairResponse(
        crypto: PlatformCrypto,
        ecdhSs32: ByteArray,
        code: String,
        fpBytes32: ByteArray,
        roomId: String,
        cPub65: ByteArray,
        hPub65: ByteArray,
        nonce12: ByteArray,
        ctAndTag: ByteArray,
    ): ByteArray? {
        val ikm = ecdhSs32 + code.trim().encodeToByteArray()
        val salt = fpBytes32 + cPub65 + hPub65
        val key = crypto.hkdfSha256(
            ikm = ikm,
            salt = salt,
            info = "herdall-pair-resp-v1".encodeToByteArray(),
            length = 32,
        )
        val aad = encodeAad(
            "herdall-pair-resp-v1".encodeToByteArray(),
            roomId.encodeToByteArray(),
            cPub65,
            hPub65,
        )
        return crypto.decryptAesGcm(key, nonce12, ctAndTag, aad)
    }

    // --- Android E2EE FCM Envelope (`data["e"]`) ---

    fun encryptFcmEnvelopeWithNonce(
        crypto: PlatformCrypto,
        e2eeKey32: ByteArray,
        deviceId: String,
        nonce12: ByteArray,
        plaintext: ByteArray,
    ): String {
        val key = crypto.hkdfSha256(
            ikm = e2eeKey32,
            salt = "herdall-fcm-v1".encodeToByteArray(),
            info = deviceId.encodeToByteArray(),
            length = 32,
        )
        val aad = encodeAad("herdall-fcm-v1".encodeToByteArray(), deviceId.encodeToByteArray())
        val ct = crypto.encryptAesGcm(key, nonce12, plaintext, aad)
        val bin = ByteArray(1 + 12 + ct.size)
        bin[0] = FRAME_VERSION_V1
        nonce12.copyInto(bin, destinationOffset = 1)
        ct.copyInto(bin, destinationOffset = 13)
        return Base64Url.encode(bin)
    }

    fun decryptFcmEnvelopeRaw(
        crypto: PlatformCrypto,
        e2eeKey32: ByteArray,
        deviceId: String,
        envelopeB64: String,
    ): ByteArray? {
        val bin = Base64Url.decode(envelopeB64) ?: return null
        if (bin.size < 1 + 12 + 16) return null
        if (bin[0] != FRAME_VERSION_V1) return null
        val nonce = bin.copyOfRange(1, 13)
        val ct = bin.copyOfRange(13, bin.size)
        val key = crypto.hkdfSha256(
            ikm = e2eeKey32,
            salt = "herdall-fcm-v1".encodeToByteArray(),
            info = deviceId.encodeToByteArray(),
            length = 32,
        )
        val aad = encodeAad("herdall-fcm-v1".encodeToByteArray(), deviceId.encodeToByteArray())
        return crypto.decryptAesGcm(key, nonce, ct, aad)
    }

    fun decryptAndroidFcmPayload(
        crypto: PlatformCrypto,
        e2eeKeyB64Url: String,
        deviceId: String,
        envelopeB64: String,
    ): AndroidFcmAlertPayload? {
        val key32 = Base64Url.decode(e2eeKeyB64Url) ?: return null
        if (key32.size != 32) return null
        val plain = decryptFcmEnvelopeRaw(crypto, key32, deviceId, envelopeB64) ?: return null
        return runCatching {
            fcmJson.decodeFromString<AndroidFcmAlertPayload>(plain.decodeToString())
        }.getOrNull()
    }

    private fun intToBe4(v: Int): ByteArray = byteArrayOf(
        ((v ushr 24) and 0xFF).toByte(),
        ((v ushr 16) and 0xFF).toByte(),
        ((v ushr 8) and 0xFF).toByte(),
        (v and 0xFF).toByte(),
    )

    private fun longToBe8(v: Long): ByteArray = byteArrayOf(
        ((v ushr 56) and 0xFF).toByte(),
        ((v ushr 48) and 0xFF).toByte(),
        ((v ushr 40) and 0xFF).toByte(),
        ((v ushr 32) and 0xFF).toByte(),
        ((v ushr 24) and 0xFF).toByte(),
        ((v ushr 16) and 0xFF).toByte(),
        ((v ushr 8) and 0xFF).toByte(),
        (v and 0xFF).toByte(),
    )

    private fun be8ToLong(b: ByteArray): Long {
        var r = 0L
        for (i in 0 until 8) {
            r = (r shl 8) or (b[i].toLong() and 0xFFL)
        }
        return r
    }
}

class ClientSessionCipher(
    private val crypto: PlatformCrypto,
    private val roomId: String,
    private val deviceId: String,
    private val keys: DerivedSessionKeys,
) {
    private var txSeq: Long = 0L
    private var maxRxSeq: Long = 0L

    fun encryptC2hB64(plaintext: ByteArray): String? {
        if (txSeq >= RelayEnvelopeCodec.MAX_SAFE_SEQ) return null
        txSeq += 1L
        val raw = RelayEnvelopeCodec.encryptSessionFrameRaw(
            crypto = crypto,
            key32 = keys.keyC2h,
            sessionId32 = keys.sessionId,
            roomId = roomId,
            deviceId = deviceId,
            dir = RelayEnvelopeCodec.DIR_C2H,
            dirStr = "c2h",
            seq = txSeq,
            plaintext = plaintext,
        )
        return Base64Url.encode(raw)
    }

    fun decryptH2cB64(frameB64: String): ByteArray? {
        val raw = Base64Url.decode(frameB64) ?: return null
        val (seq, plain) = RelayEnvelopeCodec.decryptSessionFrameRaw(
            crypto = crypto,
            key32 = keys.keyH2c,
            sessionId32 = keys.sessionId,
            roomId = roomId,
            deviceId = deviceId,
            dir = RelayEnvelopeCodec.DIR_H2C,
            dirStr = "h2c",
            maxRxSeq = maxRxSeq,
            frameBytes = raw,
        ) ?: return null
        maxRxSeq = seq
        return plain
    }
}
