package dev.herdall.shared.crypto

import java.math.BigInteger
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.security.spec.PKCS8EncodedKeySpec
import java.security.spec.X509EncodedKeySpec
import javax.crypto.Cipher
import javax.crypto.KeyAgreement
import javax.crypto.Mac
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

class AndroidPlatformCrypto : PlatformCrypto {
    private val secureRandom = SecureRandom()

    override fun encryptAesGcm(
        key: ByteArray,
        nonce: ByteArray,
        plaintext: ByteArray,
        aad: ByteArray,
    ): ByteArray {
        require(key.size == 32) { "AES-256-GCM requires 32-byte key" }
        require(nonce.size == 12) { "AES-256-GCM requires 12-byte nonce" }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, nonce))
        if (aad.isNotEmpty()) {
            cipher.updateAAD(aad)
        }
        return cipher.doFinal(plaintext)
    }

    override fun decryptAesGcm(
        key: ByteArray,
        nonce: ByteArray,
        ciphertextAndTag: ByteArray,
        aad: ByteArray,
    ): ByteArray? {
        if (key.size != 32 || nonce.size != 12 || ciphertextAndTag.size < 16) return null
        return try {
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, nonce))
            if (aad.isNotEmpty()) {
                cipher.updateAAD(aad)
            }
            cipher.doFinal(ciphertextAndTag)
        } catch (_: Throwable) {
            null
        }
    }

    override fun hmacSha256(key: ByteArray, data: ByteArray): ByteArray {
        val effectiveKey = if (key.isEmpty()) ByteArray(1) else key
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(SecretKeySpec(effectiveKey, "HmacSHA256"))
        return mac.doFinal(data)
    }

    override fun hkdfSha256(
        ikm: ByteArray,
        salt: ByteArray,
        info: ByteArray,
        length: Int,
    ): ByteArray {
        require(length in 1..(255 * 32)) { "Invalid HKDF output length: $length" }
        // RFC 5869 Section 2.2: if salt is empty, use HashLen (32) zero bytes.
        val effectiveSalt = if (salt.isEmpty()) ByteArray(32) else salt
        val prk = hmacSha256(effectiveSalt, ikm)
        val out = ByteArray(length)
        var offset = 0
        var prev = ByteArray(0)
        var counter = 1
        while (offset < length) {
            val mac = Mac.getInstance("HmacSHA256")
            mac.init(SecretKeySpec(prk, "HmacSHA256"))
            if (prev.isNotEmpty()) mac.update(prev)
            if (info.isNotEmpty()) mac.update(info)
            mac.update(counter.toByte())
            prev = mac.doFinal()
            val toCopy = minOf(prev.size, length - offset)
            prev.copyInto(out, destinationOffset = offset, startIndex = 0, endIndex = toCopy)
            offset += toCopy
            counter++
        }
        return out
    }

    override fun sha256(data: ByteArray): ByteArray =
        MessageDigest.getInstance("SHA-256").digest(data)

    override fun randomBytes(length: Int): ByteArray {
        val buf = ByteArray(length)
        secureRandom.nextBytes(buf)
        return buf
    }

    override fun generateP256KeyPair(): P256KeyPair {
        val kpg = KeyPairGenerator.getInstance("EC")
        kpg.initialize(ECGenParameterSpec("secp256r1"), secureRandom)
        val kp = kpg.generateKeyPair()
        val pub = kp.public as ECPublicKey
        val point = pub.w
        val x32 = bigIntToUnsigned32(point.affineX)
        val y32 = bigIntToUnsigned32(point.affineY)
        val sec1 = ByteArray(65)
        sec1[0] = 0x04
        x32.copyInto(sec1, destinationOffset = 1)
        y32.copyInto(sec1, destinationOffset = 33)
        return P256KeyPair(
            privateKeyBytes = kp.private.encoded,
            publicKeyUncompressed65 = sec1,
        )
    }

    override fun ecdhP256(privateKeyBytes: ByteArray, peerPublicKey65: ByteArray): ByteArray? {
        if (peerPublicKey65.size != 65 || peerPublicKey65[0] != 0x04.toByte()) return null
        return try {
            val kf = KeyFactory.getInstance("EC")
            val privKey = kf.generatePrivate(PKCS8EncodedKeySpec(privateKeyBytes))
            val spki = ByteArray(P256_SPKI_PREFIX.size + 65)
            P256_SPKI_PREFIX.copyInto(spki, destinationOffset = 0)
            peerPublicKey65.copyInto(spki, destinationOffset = P256_SPKI_PREFIX.size)
            val peerPub = kf.generatePublic(X509EncodedKeySpec(spki))
            val ka = KeyAgreement.getInstance("ECDH")
            ka.init(privKey)
            ka.doPhase(peerPub, true)
            val raw = ka.generateSecret()
            if (raw.size == 32) {
                raw
            } else {
                // Normalize rare leading-zero stripping if any provider trims the X coordinate.
                val padded = ByteArray(32)
                val copyLen = minOf(raw.size, 32)
                raw.copyInto(
                    padded,
                    destinationOffset = 32 - copyLen,
                    startIndex = raw.size - copyLen,
                    endIndex = raw.size,
                )
                padded
            }
        } catch (_: Throwable) {
            null
        }
    }

    private fun bigIntToUnsigned32(v: BigInteger): ByteArray {
        val raw = v.toByteArray()
        val out = ByteArray(32)
        when {
            raw.size == 32 -> raw.copyInto(out)
            raw.size == 33 && raw[0] == 0.toByte() -> raw.copyInto(out, 0, 1, 33)
            raw.size < 32 -> raw.copyInto(out, destinationOffset = 32 - raw.size)
            else -> raw.copyInto(out, 0, raw.size - 32, raw.size)
        }
        return out
    }

    companion object {
        // ASN.1 DER SubjectPublicKeyInfo header for uncompressed secp256r1 (prime256v1) 65-byte key.
        private val P256_SPKI_PREFIX = byteArrayOf(
            0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2A, 0x86.toByte(),
            0x48, 0xCE.toByte(), 0x3D, 0x02, 0x01, 0x06, 0x08, 0x2A,
            0x86.toByte(), 0x48, 0xCE.toByte(), 0x3D, 0x03, 0x01, 0x07,
            0x03, 0x42, 0x00,
        )
    }
}
