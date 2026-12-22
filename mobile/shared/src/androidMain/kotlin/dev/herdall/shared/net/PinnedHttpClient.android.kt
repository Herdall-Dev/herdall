package dev.herdall.shared.net

import io.ktor.client.HttpClient
import io.ktor.client.engine.okhttp.OkHttp
import okhttp3.ConnectionSpec
import okhttp3.TlsVersion
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.concurrent.TimeUnit
import javax.net.ssl.HostnameVerifier
import javax.net.ssl.SSLContext
import javax.net.ssl.X509TrustManager

actual fun createPinnedHttpClient(
    fingerprintB64Url: String,
    connectTimeoutMs: Long,
    readTimeoutMs: Long?,
): HttpClient {
    val trustManager = object : X509TrustManager {
        override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) = Unit

        override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
            val leaf = chain?.firstOrNull()
                ?: throw CertificateException("Server presented no TLS certificate")
            val digest = MessageDigest.getInstance("SHA-256").digest(leaf.encoded)
            val actual = encodeBase64UrlNoPad(digest)
            if (!constantTimeEquals(actual, fingerprintB64Url)) {
                throw CertificateException("Herdall TLS SHA-256 fingerprint mismatch")
            }
        }

        override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
    }

    val sslContext = SSLContext.getInstance("TLS")
    sslContext.init(null, arrayOf(trustManager), SecureRandom())

    val tls13Spec = ConnectionSpec.Builder(ConnectionSpec.MODERN_TLS)
        .tlsVersions(TlsVersion.TLS_1_3)
        .build()

    // Leaf certificate identity is strictly verified by exact SHA-256 fingerprint pinning in
    // `trustManager` (so DHCP LAN IP rotation never breaks trust); hostname check accepts once pinned.
    val pinnedHostnameVerifier = HostnameVerifier { _, session ->
        val leaf = runCatching { session.peerCertificates.firstOrNull() as? X509Certificate }.getOrNull()
            ?: return@HostnameVerifier false
        val digest = MessageDigest.getInstance("SHA-256").digest(leaf.encoded)
        constantTimeEquals(encodeBase64UrlNoPad(digest), fingerprintB64Url)
    }

    return HttpClient(OkHttp) {
        engine {
            config {
                sslSocketFactory(sslContext.socketFactory, trustManager)
                hostnameVerifier(pinnedHostnameVerifier)
                connectionSpecs(listOf(tls13Spec))
                connectTimeout(connectTimeoutMs, TimeUnit.MILLISECONDS)
                readTimeout(readTimeoutMs ?: 0L, TimeUnit.MILLISECONDS)
                writeTimeout(10_000L, TimeUnit.MILLISECONDS)
                retryOnConnectionFailure(false)
            }
        }
    }
}
