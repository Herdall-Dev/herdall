package dev.herdall.shared.storage

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PairedHostsStoreState
import kotlinx.serialization.json.Json
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Hardware-backed Android Keystore AES-256-GCM encrypted host/token storage.
 * Supports multi-host `paired_hosts_v2` with automatic non-destructive migration from `paired_host_v1`.
 */
class AndroidSecureHostStore(
    context: Context,
) : HostConfigStorage {
    private val json: Json = Json { ignoreUnknownKeys = true }
    private val prefs = context.applicationContext
        .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    private fun getOrCreateKey(): SecretKey {
        val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        (ks.getKey(KEY_ALIAS, null) as? SecretKey)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
        val spec = KeyGenParameterSpec.Builder(
            KEY_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        gen.init(spec)
        return gen.generateKey()
    }

    private fun decryptKey(prefKey: String): String? {
        val encoded = prefs.getString(prefKey, null) ?: return null
        return runCatching {
            val parts = encoded.split(':', limit = 2)
            if (parts.size != 2) return null
            val iv = Base64.decode(parts[0], Base64.NO_WRAP)
            val ct = Base64.decode(parts[1], Base64.NO_WRAP)
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, getOrCreateKey(), GCMParameterSpec(128, iv))
            cipher.doFinal(ct).decodeToString()
        }.onFailure {
            // Unrecoverable keystore entry (e.g., backup restore on another device); clear stale ciphertext.
            prefs.edit().remove(prefKey).apply()
        }.getOrNull()
    }

    private fun encryptAndPut(prefKey: String, plainJson: String) {
        val plain = plainJson.encodeToByteArray()
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, getOrCreateKey())
        val ivB64 = Base64.encodeToString(cipher.iv, Base64.NO_WRAP)
        val ctB64 = Base64.encodeToString(cipher.doFinal(plain), Base64.NO_WRAP)
        prefs.edit().putString(prefKey, "$ivB64:$ctB64").apply()
    }

    @Synchronized
    override fun loadFleet(): PairedHostsStoreState {
        val v2Plain = decryptKey(KEY_HOST_FLEET)
        if (v2Plain != null) {
            val decoded = runCatching { json.decodeFromString<PairedHostsStoreState>(v2Plain) }.getOrNull()
            if (decoded != null) return decoded
        }
        // Seamless v1 -> v2 migration
        val v1Plain = decryptKey(KEY_HOST_CONFIG) ?: return PairedHostsStoreState()
        val legacy = runCatching { json.decodeFromString<PairedHostConfig>(v1Plain) }.getOrNull()
            ?: return PairedHostsStoreState()
        val migrated = PairedHostsStoreState(
            hosts = listOf(legacy),
            activeHostId = legacy.hostId,
        )
        runCatching { saveFleet(migrated) }
        return migrated
    }

    @Synchronized
    override fun saveFleet(state: PairedHostsStoreState) {
        if (state.hosts.isEmpty()) {
            clear()
            return
        }
        val normalized = PairedHostsStoreState(
            hosts = state.hosts,
            activeHostId = state.activeHost?.hostId,
        )
        encryptAndPut(KEY_HOST_FLEET, json.encodeToString(normalized))
        prefs.edit().remove(KEY_HOST_CONFIG).apply()
    }

    @Synchronized
    override fun load(): PairedHostConfig? = loadFleet().activeHost

    @Synchronized
    override fun save(config: PairedHostConfig) {
        val current = loadFleet()
        val nextHosts = current.hosts.filterNot {
            it.hostId == config.hostId ||
                (config.fingerprintB64Url.isNotBlank() && it.fingerprintB64Url == config.fingerprintB64Url)
        } + config
        saveFleet(PairedHostsStoreState(hosts = nextHosts, activeHostId = config.hostId))
    }

    @Synchronized
    override fun clear() {
        prefs.edit()
            .remove(KEY_HOST_FLEET)
            .remove(KEY_HOST_CONFIG)
            .apply()
    }

    companion object {
        private const val ANDROID_KEYSTORE = "AndroidKeyStore"
        private const val KEY_ALIAS = "herdall_paired_host_aes_v1"
        private const val TRANSFORMATION = "AES/GCM/NoPadding"
        private const val PREFS_NAME = "herdall_secure_prefs"
        private const val KEY_HOST_CONFIG = "paired_host_v1"
        private const val KEY_HOST_FLEET = "paired_hosts_v2"
    }
}
