package dev.herdall.shared.relay

import io.ktor.client.HttpClient
import io.ktor.client.engine.okhttp.OkHttp
import io.ktor.client.plugins.websocket.WebSockets
import java.util.concurrent.TimeUnit

actual fun createRelayHttpClient(connectTimeoutMs: Long): HttpClient = HttpClient(OkHttp) {
    install(WebSockets)
    engine {
        config {
            connectTimeout(connectTimeoutMs, TimeUnit.MILLISECONDS)
            readTimeout(0L, TimeUnit.MILLISECONDS)
            writeTimeout(15_000L, TimeUnit.MILLISECONDS)
            pingInterval(25L, TimeUnit.SECONDS)
        }
    }
}
