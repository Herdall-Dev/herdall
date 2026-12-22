package dev.herdall.shared.relay

import io.ktor.client.HttpClient
import io.ktor.client.engine.darwin.Darwin
import io.ktor.client.plugins.websocket.WebSockets

actual fun createRelayHttpClient(connectTimeoutMs: Long): HttpClient = HttpClient(Darwin) {
    install(WebSockets) {
        pingIntervalMillis = 25_000L
    }
    engine {
        configureRequest {
            setTimeoutInterval(connectTimeoutMs.toDouble() / 1000.0)
        }
    }
}
