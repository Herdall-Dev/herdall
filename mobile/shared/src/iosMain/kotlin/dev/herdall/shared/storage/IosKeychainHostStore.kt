package dev.herdall.shared.storage

import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PairedHostsStoreState
import kotlinx.cinterop.BetaInteropApi
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.alloc
import kotlinx.cinterop.memScoped
import kotlinx.cinterop.ptr
import kotlinx.cinterop.usePinned
import kotlinx.cinterop.value
import kotlinx.serialization.json.Json
import platform.CoreFoundation.CFDictionaryAddValue
import platform.CoreFoundation.CFDictionaryCreateMutable
import platform.CoreFoundation.CFMutableDictionaryRef
import platform.CoreFoundation.CFRelease
import platform.CoreFoundation.CFTypeRefVar
import platform.CoreFoundation.kCFBooleanTrue
import platform.CoreFoundation.kCFTypeDictionaryKeyCallBacks
import platform.CoreFoundation.kCFTypeDictionaryValueCallBacks
import platform.Foundation.CFBridgingRelease
import platform.Foundation.CFBridgingRetain
import platform.Foundation.NSData
import platform.Foundation.NSRecursiveLock
import platform.Foundation.NSString
import platform.Foundation.NSUTF8StringEncoding
import platform.Foundation.create
import platform.Foundation.dataUsingEncoding
import platform.Security.SecItemAdd
import platform.Security.SecItemCopyMatching
import platform.Security.SecItemDelete
import platform.Security.SecItemUpdate
import platform.Security.errSecInteractionNotAllowed
import platform.Security.errSecItemNotFound
import platform.Security.errSecSuccess
import platform.Security.kSecAttrAccessible
import platform.Security.kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
import platform.Security.kSecAttrAccount
import platform.Security.kSecAttrService
import platform.Security.kSecClass
import platform.Security.kSecClassGenericPassword
import platform.Security.kSecMatchLimit
import platform.Security.kSecMatchLimitOne
import platform.Security.kSecReturnData
import platform.Security.kSecValueData
import platform.posix.memcpy

/**
 * Native Apple Keychain storage (`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`) using
 * standard CoreFoundation dictionary callbacks, atomic `SecItemUpdate` with `SecItemAdd`
 * fallback, and `NSRecursiveLock` thread safety.
 */
@OptIn(ExperimentalForeignApi::class, BetaInteropApi::class)
class IosKeychainHostStore : HostConfigStorage {
    private val json: Json = Json { ignoreUnknownKeys = true }
    private val lock = NSRecursiveLock()

    private inline fun <T> withLocked(block: () -> T): T {
        lock.lock()
        return try {
            block()
        } finally {
            lock.unlock()
        }
    }

    private inline fun <T> withBaseQuery(
        account: String,
        capacity: Long,
        block: (CFMutableDictionaryRef) -> T,
    ): T {
        val dict = CFDictionaryCreateMutable(
            null,
            capacity,
            kCFTypeDictionaryKeyCallBacks.ptr,
            kCFTypeDictionaryValueCallBacks.ptr,
        )!!
        val serviceRef = CFBridgingRetain(NSString.create(string = SERVICE))
        val accountRef = CFBridgingRetain(NSString.create(string = account))
        try {
            CFDictionaryAddValue(dict, kSecClass, kSecClassGenericPassword)
            CFDictionaryAddValue(dict, kSecAttrService, serviceRef)
            CFDictionaryAddValue(dict, kSecAttrAccount, accountRef)
            return block(dict)
        } finally {
            CFRelease(dict)
            if (serviceRef != null) CFRelease(serviceRef)
            if (accountRef != null) CFRelease(accountRef)
        }
    }

    private fun readRaw(account: String): String? = memScoped {
        withBaseQuery(account, 5L) { query ->
            CFDictionaryAddValue(query, kSecReturnData, kCFBooleanTrue)
            CFDictionaryAddValue(query, kSecMatchLimit, kSecMatchLimitOne)
            val result = alloc<CFTypeRefVar>()
            val status = SecItemCopyMatching(query, result.ptr)
            if (status == errSecInteractionNotAllowed) throw KeychainLockedException()
            if (status != errSecSuccess) return@withBaseQuery null
            val data = CFBridgingRelease(result.value) as? NSData ?: return@withBaseQuery null
            val len = data.length.toInt()
            if (len <= 0) return@withBaseQuery null
            val bytes = ByteArray(len)
            bytes.usePinned { pinned ->
                memcpy(pinned.addressOf(0), data.bytes, data.length)
            }
            bytes.decodeToString()
        }
    }

    private fun writeRaw(account: String, encoded: String) {
        val data = NSString.create(string = encoded).dataUsingEncoding(NSUTF8StringEncoding)
            ?: throw IllegalStateException("Failed to UTF-8 encode paired host config")
        val dataRef = CFBridgingRetain(data)
            ?: throw IllegalStateException("Failed to retain Keychain payload")
        try {
            val updateStatus = withBaseQuery(account, 3L) { query ->
                val updates = CFDictionaryCreateMutable(
                    null,
                    2L,
                    kCFTypeDictionaryKeyCallBacks.ptr,
                    kCFTypeDictionaryValueCallBacks.ptr,
                )!!
                try {
                    CFDictionaryAddValue(updates, kSecValueData, dataRef)
                    CFDictionaryAddValue(
                        updates,
                        kSecAttrAccessible,
                        kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
                    )
                    SecItemUpdate(query, updates)
                } finally {
                    CFRelease(updates)
                }
            }
            if (updateStatus == errSecSuccess) return
            if (updateStatus != errSecItemNotFound) {
                throw IllegalStateException("Keychain update failed (OSStatus=$updateStatus)")
            }

            val addStatus = withBaseQuery(account, 5L) { item ->
                CFDictionaryAddValue(item, kSecValueData, dataRef)
                CFDictionaryAddValue(
                    item,
                    kSecAttrAccessible,
                    kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
                )
                SecItemAdd(item, null)
            }
            if (addStatus != errSecSuccess) {
                throw IllegalStateException("Keychain save failed (OSStatus=$addStatus)")
            }
        } finally {
            CFRelease(dataRef)
        }
    }

    private fun deleteAccount(account: String) {
        withBaseQuery(account, 3L) { query ->
            SecItemDelete(query)
        }
    }

    /**
     * After a restart the Keychain stays locked until the first unlock, and iOS can start the app
     * before that. This must not look like a phone without a paired computer.
     */
    private class KeychainLockedException : IllegalStateException("Keychain is locked")

    override fun loadFleetOrNull(): PairedHostsStoreState? =
        try {
            loadFleet()
        } catch (_: KeychainLockedException) {
            null
        }

    override fun loadFleet(): PairedHostsStoreState = withLocked {
        val v2Raw = readRaw(ACCOUNT_V2)
        if (v2Raw != null) {
            val decoded = runCatching { json.decodeFromString<PairedHostsStoreState>(v2Raw) }.getOrNull()
            if (decoded != null) return@withLocked decoded
        }
        val v1Raw = readRaw(ACCOUNT) ?: return@withLocked PairedHostsStoreState()
        val legacy = runCatching { json.decodeFromString<PairedHostConfig>(v1Raw) }.getOrNull()
            ?: return@withLocked PairedHostsStoreState()
        val migrated = PairedHostsStoreState(
            hosts = listOf(legacy),
            activeHostId = legacy.hostId,
        )
        runCatching {
            writeRaw(ACCOUNT_V2, json.encodeToString(migrated))
            deleteAccount(ACCOUNT)
        }
        migrated
    }

    override fun saveFleet(state: PairedHostsStoreState) = withLocked {
        if (state.hosts.isEmpty()) {
            deleteAccount(ACCOUNT_V2)
            deleteAccount(ACCOUNT)
            return@withLocked
        }
        val normalized = PairedHostsStoreState(
            hosts = state.hosts,
            activeHostId = state.activeHost?.hostId,
        )
        writeRaw(ACCOUNT_V2, json.encodeToString(normalized))
        deleteAccount(ACCOUNT)
    }

    override fun load(): PairedHostConfig? = loadFleet().activeHost

    override fun save(config: PairedHostConfig) = withLocked {
        val current = loadFleet()
        val nextHosts = current.hosts.filterNot {
            it.hostId == config.hostId ||
                (config.fingerprintB64Url.isNotBlank() && it.fingerprintB64Url == config.fingerprintB64Url)
        } + config
        saveFleet(PairedHostsStoreState(hosts = nextHosts, activeHostId = config.hostId))
    }

    override fun clear() = withLocked {
        deleteAccount(ACCOUNT_V2)
        deleteAccount(ACCOUNT)
    }

    companion object {
        private const val SERVICE = "dev.herdall.mobile"
        private const val ACCOUNT = "paired_host_v1"
        private const val ACCOUNT_V2 = "paired_hosts_v2"
    }
}
