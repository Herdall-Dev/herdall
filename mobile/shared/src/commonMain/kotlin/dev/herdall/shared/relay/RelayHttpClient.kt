package dev.herdall.shared.relay

import io.ktor.client.HttpClient

/**
 * Creates a platform HttpClient configured with standard OS TLS trust roots (NOT pinned to
 * Mac's self-signed cert) and Ktor WebSockets for `https://relay.herdall.dev`.
 */
expect fun createRelayHttpClient(connectTimeoutMs: Long = 8_000L): HttpClient
