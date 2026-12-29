package dev.herdall.shared.net

import dev.herdall.shared.a2ui.A2uiMessage
import dev.herdall.shared.a2ui.AgentFunctionResponseEnvelope
import dev.herdall.shared.a2ui.CallAgentFunctionEnvelope
import dev.herdall.shared.a2ui.CallAgentFunctionPayload
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.CatchUpDigest
import dev.herdall.shared.model.FilePreviewRequest
import dev.herdall.shared.model.FilePreviewResponse
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.GateExtendResponse
import dev.herdall.shared.model.HandoffResponse
import dev.herdall.shared.model.HistoryResponse
import dev.herdall.shared.model.HealthResponse
import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.HostRefusedException
import dev.herdall.shared.model.PairExchangeRequest
import dev.herdall.shared.model.PairExchangeResponse
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PairingPayload
import dev.herdall.shared.model.SESSION_REPLY_TIMEOUT_MS
import dev.herdall.shared.model.SteeringMode
import dev.herdall.shared.model.classifyTouchedPath
import io.ktor.client.HttpClient
import io.ktor.client.request.get
import io.ktor.client.request.header
import io.ktor.client.request.post
import io.ktor.client.request.prepareGet
import io.ktor.client.request.setBody
import io.ktor.client.statement.bodyAsChannel
import io.ktor.client.statement.bodyAsText
import io.ktor.http.ContentType
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.http.contentType
import io.ktor.http.encodeURLPathPart
import io.ktor.http.encodeURLQueryComponent
import io.ktor.utils.io.readAvailable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.datetime.Clock
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

@Serializable
data class PushTokensRequest(
    @SerialName("apns_env") val apnsEnv: String? = null,
    @SerialName("alert_token") val alertToken: String? = null,
    @SerialName("live_activity_token") val liveActivityToken: String? = null,
    @SerialName("live_activity_started_at_ms") val liveActivityStartedAtMs: Long? = null,
    @SerialName("push_to_start_token") val pushToStartToken: String? = null,
    @SerialName("clear_live_activity_token") val clearLiveActivityToken: Boolean = false,
    @SerialName("clear_push_to_start_token") val clearPushToStartToken: Boolean = false,
    @SerialName("fcm_token") val fcmToken: String? = null,
    @SerialName("alert_grant") val alertGrant: String? = null,
    @SerialName("live_activity_grant") val liveActivityGrant: String? = null,
    @SerialName("push_to_start_grant") val pushToStartGrant: String? = null,
    @SerialName("fcm_grant") val fcmGrant: String? = null,
)

sealed class DirectProbeResult {
    data class Reachable(
        val host: String,
        val capabilities: HostCapabilities = HostCapabilities(),
    ) : DirectProbeResult()
    data object Revoked : DirectProbeResult()
    data class Unreachable(val reason: String? = null) : DirectProbeResult()
}

class DeviceRevokedException(message: String = "Device token revoked or unauthorized") :
    Exception(message)

/** [code] is the daemon's word for the problem, if it sent one. */
class HerdallHttpException(val statusCode: Int, message: String, val code: String? = null) : Exception(message)

/** Tells why a decision or a reply was refused; the body stays the plain text it always was. */
private const val ERROR_CODE_HEADER = "X-Herdall-Error-Code"

open class HerdallClient(
    internal val json: Json = Json {
        ignoreUnknownKeys = true
        isLenient = true
        encodeDefaults = true
        coerceInputValues = true
    },
    private val clientFactory: (fingerprintB64Url: String, connectTimeoutMs: Long, readTimeoutMs: Long?) -> HttpClient =
        ::createPinnedHttpClient,
) {
    private fun baseUrl(host: String, port: Int): String {
        val formattedHost = if (host.contains(':') && !host.startsWith('[')) "[$host]" else host
        return "https://$formattedHost:$port"
    }

    /**
     * Unauthenticated pinned-TLS reachability probe for pairing (`GET /v1/health`).
     * HTTP 200 or 401 proves exact pinned TLS 1.3 reachability WITHOUT consuming the single-use code!
     */
    suspend fun probeHostReachable(
        host: String,
        port: Int,
        fingerprintB64Url: String,
        timeoutMs: Long = 2_500L,
    ): Boolean {
        val client = clientFactory(fingerprintB64Url, timeoutMs, timeoutMs)
        return try {
            withTimeoutOrNull(timeoutMs) {
                val resp = client.get("${baseUrl(host, port)}/v1/health")
                resp.status == HttpStatusCode.OK || resp.status == HttpStatusCode.Unauthorized
            } ?: false
        } catch (ce: CancellationException) {
            throw ce
        } catch (_: Throwable) {
            false
        } finally {
            client.close()
        }
    }

    /**
     * Authenticated pinned-TLS health probe (`GET /v1/health`) with a strict coroutine timeout
     * (prevents iOS Darwin from hanging 45s-135s on unreachable LAN IPs).
     */
    open suspend fun probeHealth(
        config: PairedHostConfig,
        host: String,
        timeoutMs: Long = 2_500L,
    ): DirectProbeResult {
        val client = clientFactory(config.fingerprintB64Url, timeoutMs, timeoutMs)
        return try {
            withTimeoutOrNull(timeoutMs) {
                val resp = client.get("${baseUrl(host, config.tlsPort)}/v1/health") {
                    header(HttpHeaders.Authorization, "Bearer ${config.deviceToken}")
                }
                when (resp.status) {
                    HttpStatusCode.OK -> {
                        val caps = runCatching {
                            json.decodeFromString<HealthResponse>(resp.bodyAsText()).toHostCapabilities()
                        }.getOrDefault(HostCapabilities())
                        DirectProbeResult.Reachable(host, caps)
                    }
                    HttpStatusCode.Unauthorized -> DirectProbeResult.Revoked
                    else -> DirectProbeResult.Unreachable("HTTP ${resp.status.value}")
                }
            } ?: DirectProbeResult.Unreachable("Timed out after ${timeoutMs}ms")
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            DirectProbeResult.Unreachable(t.message ?: t::class.simpleName)
        } finally {
            client.close()
        }
    }

    /**
     * Probes all candidate hosts in parallel within [budgetMs], returning the first host that
     * passes pinned TLS 1.3 verification (without burning the pairing code!).
     */
    suspend fun findFirstReachablePairingHost(
        payload: PairingPayload,
        budgetMs: Long = 2_500L,
    ): String? = coroutineScope {
        if (payload.hosts.isEmpty()) return@coroutineScope null
        val winner = CompletableDeferred<String?>()
        val jobs = payload.hosts.map { host ->
            launch {
                if (probeHostReachable(host, payload.port, payload.fingerprintB64Url, budgetMs)) {
                    winner.complete(host)
                }
            }
        }
        val watcher = launch {
            jobs.forEach { it.join() }
            winner.complete(null)
        }
        val found = withTimeoutOrNull(budgetMs) { winner.await() }
        jobs.forEach { it.cancel() }
        watcher.cancel()
        found
    }

    /**
     * Exchanges the single-use pairing code ONCE against a single verified host over pinned TLS 1.3.
     */
    suspend fun exchangePairingCodeOnHost(
        payload: PairingPayload,
        host: String,
        deviceName: String,
        platform: String,
    ): Result<PairedHostConfig> {
        val client = clientFactory(payload.fingerprintB64Url, 6_000L, 10_000L)
        return try {
            val url = "${baseUrl(host, payload.port)}/v1/pair/exchange"
            val bodyJson = json.encodeToString(
                PairExchangeRequest(
                    code = payload.code,
                    deviceName = deviceName,
                    platform = platform,
                )
            )
            val resp = client.post(url) {
                contentType(ContentType.Application.Json)
                setBody(bodyJson)
            }
            val text = resp.bodyAsText()
            if (resp.status == HttpStatusCode.OK) {
                val exchanged = json.decodeFromString<PairExchangeResponse>(text)
                val ordered = listOf(host) + payload.hosts.filter { it != host }
                Result.success(
                    PairedHostConfig(
                        hostName = payload.hostName,
                        hosts = ordered,
                        tlsPort = payload.port,
                        fingerprintB64Url = payload.fingerprintB64Url,
                        deviceId = exchanged.deviceId,
                        deviceToken = exchanged.deviceToken,
                        e2eeKeyB64Url = exchanged.e2eeKey,
                        relayUrl = exchanged.relayUrl ?: payload.relayUrl,
                        roomId = exchanged.roomId ?: payload.roomId,
                        clientTicket = exchanged.clientTicket,
                    )
                )
            } else {
                Result.failure(
                    HerdallHttpException(
                        resp.status.value,
                        text.ifBlank { "Pairing rejected (HTTP ${resp.status.value})" }
                    )
                )
            }
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            client.close()
        }
    }

    /**
     * Probes candidate hosts in parallel within 2.5s (without burning the pairing code), then
     * performs a single POST `/v1/pair/exchange` against the first reachable direct host.
     */
    suspend fun exchangePairingCode(
        payload: PairingPayload,
        deviceName: String,
        platform: String,
    ): Result<PairedHostConfig> {
        val directHost = findFirstReachablePairingHost(payload, 2_500L)
            ?: return Result.failure(
                IllegalStateException("Could not reach any direct host in ${payload.hosts} within 2.5s")
            )
        return exchangePairingCodeOnHost(payload, directHost, deviceName, platform)
    }

    /**
     * Opens a live A2UI v1.0 SSE stream over pinned TLS 1.3 and invokes [onFrame] for each complete
     * SSE frame until the connection closes or is cancelled. Throws [DeviceRevokedException] on HTTP 401.
     * Enforces a coroutine connect watchdog (cancelled immediately when [onConnected] fires).
     */
    open suspend fun streamA2ui(
        config: PairedHostConfig,
        host: String,
        includeEnded: Boolean = false,
        detailSession: String? = null,
        lastEventId: String? = null,
        connectWatchdogMs: Long = 3_500L,
        onConnected: () -> Unit = {},
        onFrame: suspend (SseFrame) -> Unit,
    ) = coroutineScope {
        val client = clientFactory(config.fingerprintB64Url, connectWatchdogMs, null)
        val connectedSignal = CompletableDeferred<Unit>()
        val watchdog = launch {
            delay(connectWatchdogMs)
            if (!connectedSignal.isCompleted) {
                client.close()
            }
        }
        try {
            val url = "${baseUrl(host, config.tlsPort)}/v1/a2ui/stream?${a2uiStreamQuery(includeEnded, detailSession)}"
            client.prepareGet(url) {
                header(HttpHeaders.Authorization, "Bearer ${config.deviceToken}")
                header(HttpHeaders.Accept, "text/event-stream")
                if (!lastEventId.isNullOrBlank()) {
                    header("Last-Event-ID", lastEventId)
                }
            }.execute { resp ->
                connectedSignal.complete(Unit)
                watchdog.cancel()
                if (resp.status == HttpStatusCode.Unauthorized) {
                    throw DeviceRevokedException()
                }
                if (resp.status != HttpStatusCode.OK) {
                    throw HerdallHttpException(resp.status.value, "SSE stream failed: HTTP ${resp.status.value}")
                }
                onConnected()
                val channel = resp.bodyAsChannel()
                val parser = SseFrameParser()
                val buf = ByteArray(4096)
                while (!channel.isClosedForRead) {
                    val n = channel.readAvailable(buf, 0, buf.size)
                    if (n < 0) break
                    if (n == 0) continue
                    for (frame in parser.feed(buf, n)) {
                        onFrame(frame)
                    }
                }
            }
        } finally {
            watchdog.cancel()
            client.close()
        }
    }

    suspend fun fetchSurface(
        config: PairedHostConfig,
        host: String,
        surfaceId: String,
    ): Result<A2uiMessage> {
        val client = clientFactory(config.fingerprintB64Url, 5_000L, 10_000L)
        return try {
            val encodedId = surfaceId.encodeURLPathPart()
            val url = "${baseUrl(host, config.tlsPort)}/v1/a2ui/surfaces/$encodedId"
            val resp = client.get(url) {
                header(HttpHeaders.Authorization, "Bearer ${config.deviceToken}")
            }
            if (resp.status == HttpStatusCode.Unauthorized) {
                return Result.failure(DeviceRevokedException())
            }
            if (resp.status != HttpStatusCode.OK) {
                return Result.failure(HerdallHttpException(resp.status.value, "HTTP ${resp.status.value}"))
            }
            val msg = json.decodeFromString<A2uiMessage>(resp.bodyAsText())
            Result.success(msg)
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            client.close()
        }
    }

    open suspend fun sendAction(
        config: PairedHostConfig,
        host: String,
        surfaceId: String,
        function: String,
        sessionKey: String,
    ): Result<AgentFunctionResponseEnvelope> {
        val client = clientFactory(config.fingerprintB64Url, 5_000L, 10_000L)
        return try {
            val url = "${baseUrl(host, config.tlsPort)}/v1/a2ui/action"
            val envelope = CallAgentFunctionEnvelope(
                callAgentFunction = CallAgentFunctionPayload(
                    callId = "mob-${Clock.System.now().toEpochMilliseconds()}",
                    surfaceId = surfaceId,
                    function = function,
                    arguments = buildJsonObject {
                        put("session_key", sessionKey)
                    },
                )
            )
            val resp = client.post(url) {
                header(HttpHeaders.Authorization, "Bearer ${config.deviceToken}")
                contentType(ContentType.Application.Json)
                setBody(json.encodeToString(envelope))
            }
            if (resp.status == HttpStatusCode.Unauthorized) {
                return Result.failure(DeviceRevokedException())
            }
            val bodyText = resp.bodyAsText()
            if (resp.status != HttpStatusCode.OK && resp.status != HttpStatusCode.BadRequest) {
                return Result.failure(
                    HerdallHttpException(
                        resp.status.value,
                        bodyText.ifBlank { "Action rejected (HTTP ${resp.status.value})" },
                    )
                )
            }
            val decoded = json.decodeFromString<AgentFunctionResponseEnvelope>(bodyText)
            if (decoded.agentFunctionResponse.ok) {
                Result.success(decoded)
            } else {
                Result.failure(
                    HostRefusedException(
                        decoded.agentFunctionResponse.errorCode,
                        decoded.agentFunctionResponse.error ?: "Action failed",
                    )
                )
            }
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            client.close()
        }
    }

    suspend fun registerPushTokens(
        config: PairedHostConfig,
        host: String,
        request: PushTokensRequest,
    ): Result<Unit> {
        val client = clientFactory(config.fingerprintB64Url, 5_000L, 10_000L)
        return try {
            val url = "${baseUrl(host, config.tlsPort)}/v1/devices/push-tokens"
            val resp = client.post(url) {
                header(HttpHeaders.Authorization, "Bearer ${config.deviceToken}")
                contentType(ContentType.Application.Json)
                setBody(json.encodeToString(request))
            }
            if (resp.status == HttpStatusCode.Unauthorized) {
                return Result.failure(DeviceRevokedException())
            }
            if (resp.status != HttpStatusCode.OK) {
                val bodyText = resp.bodyAsText()
                return Result.failure(
                    HerdallHttpException(
                        resp.status.value,
                        bodyText.ifBlank { "Push token sync rejected (HTTP ${resp.status.value})" },
                    )
                )
            }
            Result.success(Unit)
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            client.close()
        }
    }

    open suspend fun decideGate(
        config: PairedHostConfig,
        host: String,
        gateId: String,
        payloadDigest: String,
        decision: GateDecision,
        reason: String? = null,
        answers: Map<String, String>? = null,
        rememberForSession: Boolean = false,
    ): Result<Unit> {
        val client = clientFactory(config.fingerprintB64Url, 5_000L, 10_000L)
        return try {
            val url = "${baseUrl(host, config.tlsPort)}/v1/gate/decide"
            val cleanReason = reason?.trim()?.takeIf { it.isNotEmpty() }
            val payload = buildJsonObject {
                put("gate_id", gateId)
                put("payload_digest", payloadDigest)
                put("decision", decision.wireValue)
                if (cleanReason != null) {
                    put("reason", cleanReason)
                }
                if (!answers.isNullOrEmpty()) {
                    put(
                        "answers",
                        buildJsonObject {
                            for ((k, v) in answers) {
                                put(k, v)
                            }
                        },
                    )
                }
                if (rememberForSession) {
                    put("remember_for_session", true)
                }
            }.toString()
            val resp = client.post(url) {
                header(HttpHeaders.Authorization, "Bearer ${config.deviceToken}")
                contentType(ContentType.Application.Json)
                setBody(payload)
            }
            if (resp.status == HttpStatusCode.Unauthorized) {
                return Result.failure(DeviceRevokedException())
            }
            if (resp.status != HttpStatusCode.OK) {
                val bodyText = resp.bodyAsText()
                return Result.failure(
                    HerdallHttpException(
                        resp.status.value,
                        bodyText.ifBlank { "Approval decision rejected (HTTP ${resp.status.value})" },
                        resp.headers[ERROR_CODE_HEADER],
                    )
                )
            }
            Result.success(Unit)
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            client.close()
        }
    }

    /**
     * Asks the daemon for more time on a lease-capable gate (`POST /v1/gate/extend`). Old daemons
     * answer 404/405; callers only offer this when the gate carries `max_expires_at_ms`.
     */
    open suspend fun extendGate(
        config: PairedHostConfig,
        host: String,
        gateId: String,
        payloadDigest: String,
    ): Result<GateExtendResponse> {
        val client = clientFactory(config.fingerprintB64Url, 5_000L, 10_000L)
        return try {
            val url = "${baseUrl(host, config.tlsPort)}/v1/gate/extend"
            val payload = buildJsonObject {
                put("gate_id", gateId)
                put("payload_digest", payloadDigest)
            }.toString()
            val resp = client.post(url) {
                header(HttpHeaders.Authorization, "Bearer ${config.deviceToken}")
                contentType(ContentType.Application.Json)
                setBody(payload)
            }
            if (resp.status == HttpStatusCode.Unauthorized) {
                return Result.failure(DeviceRevokedException())
            }
            if (resp.status != HttpStatusCode.OK) {
                val bodyText = resp.bodyAsText()
                return Result.failure(
                    HerdallHttpException(
                        resp.status.value,
                        bodyText.ifBlank { "Couldn't add time (HTTP ${resp.status.value})" },
                        resp.headers[ERROR_CODE_HEADER],
                    )
                )
            }
            Result.success(json.decodeFromString<GateExtendResponse>(resp.bodyAsText()))
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            client.close()
        }
    }

    /**
     * Revokes one active RAM-only low-risk session allow rule (`pattern != null`) or clears all
     * rules for `sessionKey` (`pattern == null`) via `POST /v1/gate/rules/revoke`.
     */
    open suspend fun revokeSessionRule(
        config: PairedHostConfig,
        host: String,
        sessionKey: String,
        pattern: String? = null,
    ): Result<Unit> {
        val client = clientFactory(config.fingerprintB64Url, 5_000L, 10_000L)
        return try {
            val url = "${baseUrl(host, config.tlsPort)}/v1/gate/rules/revoke"
            val payload = buildJsonObject {
                put("session_key", sessionKey)
                if (!pattern.isNullOrBlank()) {
                    put("pattern", pattern)
                }
            }.toString()
            val resp = client.post(url) {
                header(HttpHeaders.Authorization, "Bearer ${config.deviceToken}")
                contentType(ContentType.Application.Json)
                setBody(payload)
            }
            if (resp.status == HttpStatusCode.Unauthorized) {
                return Result.failure(DeviceRevokedException())
            }
            if (resp.status != HttpStatusCode.OK) {
                val bodyText = resp.bodyAsText()
                return Result.failure(
                    HerdallHttpException(
                        resp.status.value,
                        bodyText.ifBlank { "Could not revoke session rule (HTTP ${resp.status.value})" },
                    )
                )
            }
            Result.success(Unit)
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            client.close()
        }
    }

    /** One page of the sessions that left the list; [beforeMs] is the last event of the oldest known one. */
    open suspend fun fetchHistory(config: PairedHostConfig, host: String, beforeMs: Long?): Result<HistoryResponse> {
        val client = clientFactory(config.fingerprintB64Url, 5_000L, 10_000L)
        return try {
            val query = beforeMs?.let { "?before_ms=$it" }.orEmpty()
            val resp = client.get("${baseUrl(host, config.tlsPort)}/v1/history$query") {
                header(HttpHeaders.Authorization, "Bearer ${config.deviceToken}")
            }
            when (resp.status) {
                HttpStatusCode.OK -> Result.success(json.decodeFromString<HistoryResponse>(resp.bodyAsText()))
                HttpStatusCode.Unauthorized -> Result.failure(DeviceRevokedException())
                else -> Result.failure(
                    HerdallHttpException(resp.status.value, "History unavailable (HTTP ${resp.status.value})")
                )
            }
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            client.close()
        }
    }

    open suspend fun fetchHandoff(
        config: PairedHostConfig,
        host: String,
        sessionKey: String? = null,
        targetAgent: AgentKind? = null,
    ): Result<HandoffResponse> {
        val client = clientFactory(config.fingerprintB64Url, 5_000L, 10_000L)
        return try {
            val params = buildList {
                if (!sessionKey.isNullOrBlank()) {
                    add("session_key=${sessionKey.encodeURLQueryComponent()}")
                }
                if (targetAgent != null && targetAgent != AgentKind.CUSTOM) {
                    add("target_agent=${targetAgent.wireName.encodeURLQueryComponent()}")
                }
            }
            val query = if (params.isEmpty()) "" else "?${params.joinToString("&")}"
            val url = "${baseUrl(host, config.tlsPort)}/v1/handoff$query"
            val resp = client.get(url) {
                header(HttpHeaders.Authorization, "Bearer ${config.deviceToken}")
            }
            if (resp.status == HttpStatusCode.Unauthorized) {
                return Result.failure(DeviceRevokedException())
            }
            if (resp.status != HttpStatusCode.OK) {
                val bodyText = resp.bodyAsText()
                return Result.failure(
                    HerdallHttpException(
                        resp.status.value,
                        bodyText.ifBlank { "Handoff brief unavailable (HTTP ${resp.status.value})" },
                    )
                )
            }
            val decoded = json.decodeFromString<HandoffResponse>(resp.bodyAsText())
            Result.success(decoded)
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            client.close()
        }
    }

    open suspend fun enqueueSteering(
        config: PairedHostConfig,
        host: String,
        sessionKey: String,
        mode: SteeringMode,
        text: String,
    ): Result<Unit> = postSteeringJson(
        config = config,
        host = host,
        path = "/v1/steering/enqueue",
        payload = buildJsonObject {
            put("session_key", sessionKey)
            put("mode", mode.wireValue)
            put("text", text)
        }.toString(),
    )

    suspend fun cancelSteering(
        config: PairedHostConfig,
        host: String,
        sessionKey: String,
        noteId: String? = null,
    ): Result<Unit> = postSteeringJson(
        config = config,
        host = host,
        path = "/v1/steering/cancel",
        payload = buildJsonObject {
            put("session_key", sessionKey)
            if (!noteId.isNullOrBlank()) put("note_id", noteId)
        }.toString(),
    )

    open suspend fun requestSafeBrake(
        config: PairedHostConfig,
        host: String,
        sessionKey: String,
        reason: String? = null,
    ): Result<Unit> = postSteeringJson(
        config = config,
        host = host,
        path = "/v1/steering/brake",
        payload = buildJsonObject {
            put("session_key", sessionKey)
            val clean = reason?.trim()?.takeIf { it.isNotEmpty() }
            if (clean != null) put("reason", clean)
        }.toString(),
    )

    private suspend fun postSteeringJson(
        config: PairedHostConfig,
        host: String,
        path: String,
        payload: String,
    ): Result<Unit> {
        val client = clientFactory(config.fingerprintB64Url, 5_000L, 10_000L)
        return try {
            val url = "${baseUrl(host, config.tlsPort)}$path"
            val resp = client.post(url) {
                header(HttpHeaders.Authorization, "Bearer ${config.deviceToken}")
                contentType(ContentType.Application.Json)
                setBody(payload)
            }
            if (resp.status == HttpStatusCode.Unauthorized) {
                return Result.failure(DeviceRevokedException())
            }
            if (resp.status != HttpStatusCode.OK) {
                val bodyText = resp.bodyAsText()
                return Result.failure(
                    HerdallHttpException(
                        resp.status.value,
                        bodyText.ifBlank { "Steering request rejected (HTTP ${resp.status.value})" },
                    )
                )
            }
            Result.success(Unit)
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            client.close()
        }
    }

    suspend fun fetchCatchUpDigest(
        config: PairedHostConfig,
        host: String,
        sinceMs: Long,
    ): Result<CatchUpDigest> {
        val client = clientFactory(config.fingerprintB64Url, 5_000L, 10_000L)
        return try {
            val url = "${baseUrl(host, config.tlsPort)}/v1/digest?since_ms=$sinceMs"
            val resp = client.get(url) {
                header(HttpHeaders.Authorization, "Bearer ${config.deviceToken}")
            }
            if (resp.status == HttpStatusCode.Unauthorized) {
                return Result.failure(DeviceRevokedException())
            }
            if (resp.status != HttpStatusCode.OK) {
                return Result.failure(HerdallHttpException(resp.status.value, "Digest unavailable"))
            }
            Result.success(json.decodeFromString<CatchUpDigest>(resp.bodyAsText()))
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            client.close()
        }
    }

    open suspend fun uploadInboxImage(
        config: PairedHostConfig,
        host: String,
        sessionKey: String,
        dataB64: String,
        caption: String? = null,
    ): Result<Unit> = postSteeringJson(
        config = config,
        host = host,
        path = "/v1/inbox/upload",
        payload = buildJsonObject {
            put("session_key", sessionKey)
            put("data_b64", dataB64)
            val clean = caption?.trim()?.takeIf { it.isNotEmpty() }
            if (clean != null) put("caption", clean)
        }.toString(),
    )

    suspend fun launchPlanModeHandoff(
        config: PairedHostConfig,
        host: String,
        sessionKey: String,
        targetAgent: AgentKind,
    ): Result<Unit> = postSteeringJson(
        config = config,
        host = host,
        path = "/v1/handoff/launch",
        payload = buildJsonObject {
            put("session_key", sessionKey)
            put("target_agent", targetAgent.wireName)
        }.toString(),
    )

    open suspend fun fetchFilePreview(
        config: PairedHostConfig,
        host: String,
        sessionKey: String,
        path: String,
        mode: String = "auto",
    ): Result<FilePreviewResponse> =
        fetchFilePreviewPart(config, host, sessionKey, FilePreviewRequest(path = path, mode = mode))

    /** One request for a text, or for one part of an image if [request] accepts images. */
    open suspend fun fetchFilePreviewPart(
        config: PairedHostConfig,
        host: String,
        sessionKey: String,
        request: FilePreviewRequest,
    ): Result<FilePreviewResponse> {
        val path = request.path
        val client = clientFactory(config.fingerprintB64Url, 5_000L, request.replyTimeoutMs)
        return try {
            val encodedKey = sessionKey.encodeURLPathPart()
            val url = "${baseUrl(host, config.tlsPort)}/v1/sessions/$encodedKey/file-preview"
            val bodyJson = json.encodeToString(request)
            val displayName = path.substringAfterLast('/')
            val fileClass = classifyTouchedPath(path).fileClass.wireName
            withTimeoutOrNull(request.replyTimeoutMs) {
                val resp = client.post(url) {
                    header(HttpHeaders.Authorization, "Bearer ${config.deviceToken}")
                    contentType(ContentType.Application.Json)
                    setBody(bodyJson)
                }
                when (resp.status) {
                    HttpStatusCode.Unauthorized -> Result.failure(DeviceRevokedException())
                    HttpStatusCode.NotFound -> Result.success(
                        FilePreviewResponse(
                            ok = false,
                            path = path,
                            displayName = displayName,
                            fileClass = fileClass,
                            errorCode = "not_found",
                            errorMessage = "Session or file not found on Mac.",
                        )
                    )
                    HttpStatusCode.OK -> {
                        val decoded = json.decodeFromString<FilePreviewResponse>(resp.bodyAsText())
                        Result.success(decoded)
                    }
                    else -> {
                        val bodyText = resp.bodyAsText()
                        Result.failure(
                            HerdallHttpException(
                                resp.status.value,
                                bodyText.ifBlank { "File preview failed (HTTP ${resp.status.value})" },
                            )
                        )
                    }
                }
            } ?: Result.success(
                FilePreviewResponse(
                    ok = false,
                    path = path,
                    displayName = displayName,
                    fileClass = fileClass,
                    errorCode = "timeout",
                    errorMessage = "Preview request timed out. Try again.",
                )
            )
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            client.close()
        }
    }

    open suspend fun replyIdleSession(
        config: PairedHostConfig,
        host: String,
        sessionKey: String,
        text: String,
    ): Result<Unit> {
        val client = clientFactory(config.fingerprintB64Url, 5_000L, SESSION_REPLY_TIMEOUT_MS)
        return try {
            val url = "${baseUrl(host, config.tlsPort)}/v1/session/reply"
            val payload = dev.herdall.shared.model.SessionReplyRequest(
                sessionKey = sessionKey,
                text = text,
            )
            val resp = client.post(url) {
                header(HttpHeaders.Authorization, "Bearer ${config.deviceToken}")
                contentType(ContentType.Application.Json)
                setBody(json.encodeToString(payload))
            }
            if (resp.status == HttpStatusCode.Unauthorized) {
                return Result.failure(DeviceRevokedException())
            }
            if (resp.status != HttpStatusCode.OK) {
                val body = resp.bodyAsText()
                return Result.failure(
                    HerdallHttpException(
                        resp.status.value,
                        body.ifBlank { "Idle reply rejected (HTTP ${resp.status.value})" },
                        resp.headers[ERROR_CODE_HEADER],
                    )
                )
            }
            Result.success(Unit)
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            client.close()
        }
    }
}

/** `kept_open` says that this app knows old news of open windows; without it the computer leaves those out. */
internal fun a2uiStreamQuery(includeEnded: Boolean, detailSession: String?): String =
    "include_ended=$includeEnded&kept_open=true" +
        if (detailSession.isNullOrBlank()) "" else "&detail_session=${detailSession.encodeURLQueryComponent(encodeFull = true)}"
