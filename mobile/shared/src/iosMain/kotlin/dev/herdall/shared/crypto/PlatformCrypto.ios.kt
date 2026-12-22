@file:OptIn(kotlinx.cinterop.ExperimentalForeignApi::class)

package dev.herdall.shared.crypto

import kotlinx.cinterop.addressOf
import kotlinx.cinterop.usePinned
import platform.Foundation.NSData
import platform.Foundation.create
import platform.posix.memcpy

/**
 * Swift-friendly `NSData` cryptography bridge implemented in `IosPlatformCrypto.swift` using
 * Apple `CryptoKit`. Avoids KotlinByteArray interop friction on iOS.
 */
interface IosDataCrypto {
    fun encryptAesGcm(key: NSData, nonce: NSData, plaintext: NSData, aad: NSData): NSData
    fun decryptAesGcm(key: NSData, nonce: NSData, ciphertextAndTag: NSData, aad: NSData): NSData?
    fun hmacSha256(key: NSData, data: NSData): NSData
    fun hkdfSha256(ikm: NSData, salt: NSData, info: NSData, length: Int): NSData
    fun sha256(data: NSData): NSData
    fun randomBytes(length: Int): NSData
    fun generateP256PrivateKey(): NSData
    fun p256PublicKey65(privateKey: NSData): NSData
    fun ecdhP256(privateKey: NSData, peerPublicKey65: NSData): NSData?
}

class IosPlatformCryptoAdapter(
    private val native: IosDataCrypto,
) : PlatformCrypto {
    override fun encryptAesGcm(
        key: ByteArray,
        nonce: ByteArray,
        plaintext: ByteArray,
        aad: ByteArray,
    ): ByteArray = native.encryptAesGcm(
        key = key.toNSData(),
        nonce = nonce.toNSData(),
        plaintext = plaintext.toNSData(),
        aad = aad.toNSData(),
    ).toByteArray()

    override fun decryptAesGcm(
        key: ByteArray,
        nonce: ByteArray,
        ciphertextAndTag: ByteArray,
        aad: ByteArray,
    ): ByteArray? = native.decryptAesGcm(
        key = key.toNSData(),
        nonce = nonce.toNSData(),
        ciphertextAndTag = ciphertextAndTag.toNSData(),
        aad = aad.toNSData(),
    )?.toByteArray()

    override fun hmacSha256(key: ByteArray, data: ByteArray): ByteArray =
        native.hmacSha256(key.toNSData(), data.toNSData()).toByteArray()

    override fun hkdfSha256(
        ikm: ByteArray,
        salt: ByteArray,
        info: ByteArray,
        length: Int,
    ): ByteArray = native.hkdfSha256(
        ikm = ikm.toNSData(),
        salt = salt.toNSData(),
        info = info.toNSData(),
        length = length,
    ).toByteArray()

    override fun sha256(data: ByteArray): ByteArray =
        native.sha256(data.toNSData()).toByteArray()

    override fun randomBytes(length: Int): ByteArray =
        native.randomBytes(length).toByteArray()

    override fun generateP256KeyPair(): P256KeyPair {
        val priv = native.generateP256PrivateKey()
        val pub = native.p256PublicKey65(priv)
        return P256KeyPair(
            privateKeyBytes = priv.toByteArray(),
            publicKeyUncompressed65 = pub.toByteArray(),
        )
    }

    override fun ecdhP256(privateKeyBytes: ByteArray, peerPublicKey65: ByteArray): ByteArray? =
        native.ecdhP256(privateKeyBytes.toNSData(), peerPublicKey65.toNSData())?.toByteArray()
}

private fun ByteArray.toNSData(): NSData {
    // Guard empty arrays: `usePinned { it.addressOf(0) }` throws IndexOutOfBoundsException on empty ByteArray!
    if (isEmpty()) return NSData()
    return usePinned { pinned ->
        NSData.create(bytes = pinned.addressOf(0), length = size.toULong())
    }
}

private fun NSData.toByteArray(): ByteArray {
    val len = length.toInt()
    if (len <= 0) return ByteArray(0)
    val ptr = bytes ?: return ByteArray(0)
    val out = ByteArray(len)
    out.usePinned { pinned ->
        memcpy(pinned.addressOf(0), ptr, length)
    }
    return out
}
