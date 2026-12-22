package dev.herdall.shared.net

import io.ktor.client.HttpClient

/**
 * Creates a platform-native Ktor `HttpClient` (OkHttp on Android, Darwin on iOS) that
 * enforces TLS 1.3 and pins the server leaf certificate against the exact SHA-256
 * URL-safe Base64 (no-padding) fingerprint from the Herdall QR pairing code.
 *
 * When [readTimeoutMs] is `null`, configures long-lived streaming timeouts suitable for
 * Herdall's 15-second SSE keep-alive cadence.
 */
expect fun createPinnedHttpClient(
    fingerprintB64Url: String,
    connectTimeoutMs: Long = 5_000L,
    readTimeoutMs: Long? = 15_000L,
): HttpClient

internal fun constantTimeEquals(a: String, b: String): Boolean {
    if (a.length != b.length) return false
    var diff = 0
    for (i in a.indices) {
        diff = diff or (a[i].code xor b[i].code)
    }
    return diff == 0
}

private const val B64URL_ALPHABET =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"

private const val HEX_CHARS = "0123456789abcdef"

internal fun encodeBase64UrlNoPad(bytes: ByteArray): String {
    val out = StringBuilder((bytes.size * 4 + 2) / 3)
    var i = 0
    while (i < bytes.size) {
        val b0 = bytes[i].toInt() and 0xFF
        val hasB1 = i + 1 < bytes.size
        val hasB2 = i + 2 < bytes.size
        val b1 = if (hasB1) bytes[i + 1].toInt() and 0xFF else 0
        val b2 = if (hasB2) bytes[i + 2].toInt() and 0xFF else 0

        out.append(B64URL_ALPHABET[(b0 ushr 2) and 0x3F])
        out.append(B64URL_ALPHABET[((b0 and 0x03) shl 4) or ((b1 ushr 4) and 0x0F)])
        if (hasB1) {
            out.append(B64URL_ALPHABET[((b1 and 0x0F) shl 2) or ((b2 ushr 6) and 0x03)])
        }
        if (hasB2) {
            out.append(B64URL_ALPHABET[b2 and 0x3F])
        }
        i += 3
    }
    return out.toString()
}

internal fun decodeBase64UrlNoPad(encoded: String): ByteArray? {
    val len = encoded.length
    if (len == 0 || len % 4 == 1) return null
    val outLen = (len * 3) / 4
    val out = ByteArray(outLen)
    var outIdx = 0
    var i = 0
    while (i < len) {
        val c0 = decodeB64UrlChar(encoded[i])
        val c1 = if (i + 1 < len) decodeB64UrlChar(encoded[i + 1]) else -1
        if (c0 < 0 || c1 < 0) return null
        out[outIdx++] = ((c0 shl 2) or (c1 ushr 4)).toByte()

        if (i + 2 < len) {
            val c2 = decodeB64UrlChar(encoded[i + 2])
            if (c2 < 0) return null
            out[outIdx++] = (((c1 and 0x0F) shl 4) or (c2 ushr 2)).toByte()
            if (i + 3 < len) {
                val c3 = decodeB64UrlChar(encoded[i + 3])
                if (c3 < 0) return null
                out[outIdx++] = (((c2 and 0x03) shl 6) or c3).toByte()
            }
        }
        i += 4
    }
    return out
}

private fun decodeB64UrlChar(ch: Char): Int = when (ch) {
    in 'A'..'Z' -> ch - 'A'
    in 'a'..'z' -> ch - 'a' + 26
    in '0'..'9' -> ch - '0' + 52
    '-' -> 62
    '_' -> 63
    else -> -1
}

/**
 * Matches Rust `src/bridge/tls.rs::short_hex` (`hex::encode(&sha256_der[..8])`):
 * derives the 16-character lowercase hex prefix advertised in Bonjour `_herdall._tcp` `fp=...`.
 */
internal fun fingerprintShortHex(fingerprintB64Url: String): String? {
    val raw = decodeBase64UrlNoPad(fingerprintB64Url.trim()) ?: return null
    if (raw.size < 8) return null
    val sb = StringBuilder(16)
    for (idx in 0 until 8) {
        val b = raw[idx].toInt() and 0xFF
        sb.append(HEX_CHARS[b ushr 4])
        sb.append(HEX_CHARS[b and 0x0F])
    }
    return sb.toString()
}
