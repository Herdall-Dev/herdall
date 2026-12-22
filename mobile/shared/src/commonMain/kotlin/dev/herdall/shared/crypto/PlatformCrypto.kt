package dev.herdall.shared.crypto

class P256KeyPair(
    val privateKeyBytes: ByteArray,
    val publicKeyUncompressed65: ByteArray,
)

/**
 * OS-native cryptography contract implemented via `javax.crypto` / `java.security` on Android/JVM
 * and Apple `CryptoKit` (via `IosDataCrypto`) on iOS. Zero third-party crypto dependencies.
 */
interface PlatformCrypto {
    /** Returns `ciphertext || 16-byte tag` (NOT combined with nonce). */
    fun encryptAesGcm(
        key: ByteArray,
        nonce: ByteArray,
        plaintext: ByteArray,
        aad: ByteArray,
    ): ByteArray

    /** Returns decrypted plaintext or `null` if authentication fails or inputs are malformed. */
    fun decryptAesGcm(
        key: ByteArray,
        nonce: ByteArray,
        ciphertextAndTag: ByteArray,
        aad: ByteArray,
    ): ByteArray?

    fun hmacSha256(key: ByteArray, data: ByteArray): ByteArray

    fun hkdfSha256(ikm: ByteArray, salt: ByteArray, info: ByteArray, length: Int): ByteArray

    fun sha256(data: ByteArray): ByteArray

    fun randomBytes(length: Int): ByteArray

    fun generateP256KeyPair(): P256KeyPair

    /** Returns 32-byte raw P-256 ECDH shared secret, or `null` if peer key is invalid. */
    fun ecdhP256(privateKeyBytes: ByteArray, peerPublicKey65: ByteArray): ByteArray?
}
