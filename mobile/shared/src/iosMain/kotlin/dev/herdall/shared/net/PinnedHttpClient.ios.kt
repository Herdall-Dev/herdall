package dev.herdall.shared.net

import io.ktor.client.HttpClient
import io.ktor.client.engine.darwin.Darwin
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.reinterpret
import kotlinx.cinterop.usePinned
import platform.CoreCrypto.CC_SHA256
import platform.CoreCrypto.CC_SHA256_DIGEST_LENGTH
import platform.CoreFoundation.CFArrayGetCount
import platform.CoreFoundation.CFArrayGetValueAtIndex
import platform.CoreFoundation.CFDataGetBytePtr
import platform.CoreFoundation.CFDataGetLength
import platform.CoreFoundation.CFRelease
import platform.Foundation.NSURLAuthenticationMethodServerTrust
import platform.Foundation.NSURLCredential
import platform.Foundation.NSURLSessionAuthChallengeCancelAuthenticationChallenge
import platform.Foundation.NSURLSessionAuthChallengePerformDefaultHandling
import platform.Foundation.NSURLSessionAuthChallengeUseCredential
import platform.Foundation.credentialForTrust
import platform.Foundation.serverTrust
import platform.Security.SecCertificateCopyData
import platform.Security.SecCertificateRef
import platform.Security.SecTrustCopyCertificateChain
import platform.Security.SecTrustRef
import platform.Security.tls_protocol_version_TLSv13
import platform.posix.memcpy

@OptIn(ExperimentalForeignApi::class)
private fun extractLeafSha256B64Url(trust: SecTrustRef): String? {
    val chain = SecTrustCopyCertificateChain(trust) ?: return null
    try {
        if (CFArrayGetCount(chain) <= 0L) return null
        val certPtr = CFArrayGetValueAtIndex(chain, 0L) ?: return null
        val certRef: SecCertificateRef = certPtr.reinterpret()
        val derData = SecCertificateCopyData(certRef) ?: return null
        try {
            val len = CFDataGetLength(derData).toInt()
            if (len <= 0) return null
            val ptr = CFDataGetBytePtr(derData) ?: return null
            val derBytes = ByteArray(len)
            derBytes.usePinned { pinned ->
                memcpy(pinned.addressOf(0), ptr, len.toULong())
            }
            val digest = ByteArray(CC_SHA256_DIGEST_LENGTH)
            derBytes.usePinned { src ->
                digest.usePinned { dst ->
                    CC_SHA256(src.addressOf(0), len.toUInt(), dst.addressOf(0).reinterpret())
                }
            }
            return encodeBase64UrlNoPad(digest)
        } finally {
            CFRelease(derData)
        }
    } finally {
        CFRelease(chain)
    }
}

@OptIn(ExperimentalForeignApi::class)
actual fun createPinnedHttpClient(
    fingerprintB64Url: String,
    connectTimeoutMs: Long,
    readTimeoutMs: Long?,
): HttpClient {
    return HttpClient(Darwin) {
        engine {
            configureSession {
                TLSMinimumSupportedProtocolVersion = tls_protocol_version_TLSv13
                // `timeoutIntervalForRequest` is an idle read timeout between chunks; for live SSE
                // streams (15s server keep-alive), keep it at 45s so healthy streams never abort.
                timeoutIntervalForRequest = (readTimeoutMs ?: 45_000L).toDouble() / 1000.0
                timeoutIntervalForResource = if (readTimeoutMs == null) {
                    0.0
                } else {
                    (connectTimeoutMs + readTimeoutMs).toDouble() / 1000.0
                }
            }
            handleChallenge { _, _, challenge, completionHandler ->
                if (challenge.protectionSpace.authenticationMethod == NSURLAuthenticationMethodServerTrust) {
                    val trust = challenge.protectionSpace.serverTrust
                    val actual = trust?.let(::extractLeafSha256B64Url)
                    if (trust != null && actual != null && constantTimeEquals(actual, fingerprintB64Url)) {
                        completionHandler(
                            NSURLSessionAuthChallengeUseCredential,
                            NSURLCredential.credentialForTrust(trust),
                        )
                    } else {
                        completionHandler(
                            NSURLSessionAuthChallengeCancelAuthenticationChallenge,
                            null,
                        )
                    }
                } else {
                    completionHandler(
                        NSURLSessionAuthChallengePerformDefaultHandling,
                        null,
                    )
                }
            }
        }
    }
}
