package dev.herdall.shared.relay

import dev.herdall.shared.crypto.P256KeyPair
import dev.herdall.shared.crypto.PlatformCrypto
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.FilePreviewRequest
import dev.herdall.shared.model.FilePreviewResponse
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.GateExtendResponse
import dev.herdall.shared.model.HandoffResponse
import dev.herdall.shared.model.HistoryResponse
import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.HostNoReplyException
import dev.herdall.shared.model.HostProblem
import dev.herdall.shared.model.HostRefusedException
import dev.herdall.shared.model.HostUnreachableException
import dev.herdall.shared.model.PairExchangeResponse
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PairingPayload
import dev.herdall.shared.model.SESSION_REPLY_TIMEOUT_MS
import dev.herdall.shared.model.SteeringMode
import dev.herdall.shared.model.classifyTouchedPath
import dev.herdall.shared.net.DeviceRevokedException
import dev.herdall.shared.net.PushTokensRequest
import io.ktor.client.HttpClient
import io.ktor.client.plugins.websocket.webSocket
import io.ktor.client.request.get
import io.ktor.client.request.header
import io.ktor.client.request.post
import io.ktor.client.request.setBody
import io.ktor.client.statement.bodyAsText
import io.ktor.http.ContentType
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.http.contentType
import io.ktor.websocket.CloseReason
import io.ktor.websocket.Frame
import io.ktor.websocket.close
import io.ktor.websocket.readText
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.datetime.Clock
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put

@Serializable
data class PushCapabilityTokenInput(
    val kind: String,
    val token: String,
)

@Serializable
data class PushCapabilityGrantEntry(
    val kind: String,
    @SerialName("token_hash") val tokenHash: String,
    val grant: String,
    @SerialName("expires_at_sec") val expiresAtSec: Long,
)

@Serializable
private data class PushCapabilityResponse(
    val ok: Boolean = false,
    val grants: List<PushCapabilityGrantEntry> = emptyList(),
)

private const val MAX_RELAY_FRAME_BYTES = 32 * 1024

/**
 * The relay closes the connection on a bigger frame from a phone. 8000 characters fit, unless they are
 * mostly emoji (4 bytes each). Encrypting adds 28 bytes, then come Base64 and the outer JSON.
 */
internal fun fitsRelayFrame(inner: JsonObject): Boolean =
    (inner.toString().encodeToByteArray().size + 28 + 2) / 3 * 4 + 32 <= MAX_RELAY_FRAME_BYTES

interface RelaySessionHandle {
    suspend fun sendDetailWatch(sessionKey: String?): Boolean
    suspend fun sendAction(surfaceId: String?, function: String, sessionKey: String): Result<Unit>
    suspend fun sendPushTokens(request: PushTokensRequest): Result<Unit>
    suspend fun sendGateDecision(
        gateId: String,
        payloadDigest: String,
        decision: GateDecision,
        reason: String? = null,
        answers: Map<String, String>? = null,
        rememberForSession: Boolean = false,
    ): Result<Unit>
    /**
     * Asks the daemon for more time on a lease-capable gate (inner op `gate_extend`, answered by
     * `gate_extend_res`). The default body keeps test fakes and other handles source-compatible.
     */
    suspend fun sendGateExtend(gateId: String, payloadDigest: String): Result<GateExtendResponse> =
        Result.failure(UnsupportedOperationException("Gate extend is not supported on this relay handle"))
    suspend fun sendGateRuleRevoke(sessionKey: String, pattern: String? = null): Result<Unit> =
        Result.failure(UnsupportedOperationException("Gate rule revoke is not supported on this relay handle"))
    suspend fun sendSessionReply(sessionKey: String, text: String): Result<Unit> =
        Result.failure(UnsupportedOperationException("Idle session reply is not supported on this relay handle"))
    suspend fun sendSteeringEnqueue(
        sessionKey: String,
        mode: SteeringMode,
        text: String,
    ): Result<Unit>
    suspend fun sendSteeringCancel(
        sessionKey: String,
        noteId: String? = null,
    ): Result<Unit>
    suspend fun sendSteeringBrake(
        sessionKey: String,
        reason: String? = null,
    ): Result<Unit>
    suspend fun sendInboxChunk(
        transferId: String,
        sessionKey: String,
        chunkIndex: Int,
        totalChunks: Int,
        dataB64: String,
        caption: String? = null,
    ): Result<Unit>
    suspend fun sendHandoffLaunch(
        sessionKey: String,
        targetAgent: AgentKind,
    ): Result<Unit>
    suspend fun fetchHandoff(sessionKey: String?, targetAgent: AgentKind?): Result<HandoffResponse>
    suspend fun fetchHistory(beforeMs: Long?): Result<HistoryResponse> =
        Result.failure(UnsupportedOperationException("History is not supported on this relay handle"))
    suspend fun fetchFilePreview(
        sessionKey: String,
        path: String,
        mode: String = "auto",
    ): FilePreviewResponse

    /** One request for a text, or for one part of an image if [request] accepts images. */
    suspend fun fetchFilePreviewPart(sessionKey: String, request: FilePreviewRequest): FilePreviewResponse =
        fetchFilePreview(sessionKey, request.path, request.mode)
}

open class RelayStreamClient(
    private val crypto: PlatformCrypto,
    internal val json: Json = Json {
        ignoreUnknownKeys = true
        isLenient = true
        encodeDefaults = true
        coerceInputValues = true
    },
    private val httpClientFactory: (connectTimeoutMs: Long) -> HttpClient = ::createRelayHttpClient,
) {
    private fun toWsClientUrl(relayUrl: String, roomId: String): String {
        val clean = relayUrl.trim().trimEnd('/')
        val wsBase = when {
            clean.startsWith("https://", ignoreCase = true) -> "wss://${clean.substring(8)}"
            clean.startsWith("http://", ignoreCase = true) -> "ws://${clean.substring(7)}"
            else -> clean
        }
        return "$wsBase/v1/rooms/$roomId/client"
    }

    private fun toHttpClientUrl(relayUrl: String, roomId: String): String =
        "${relayUrl.trim().trimEnd('/')}/v1/rooms/$roomId/client"

    /**
     * Non-upgrade HTTP revocation verification (`GET /v1/rooms/:roomId/client`).
     * Works identically on both Android OkHttp and iOS Darwin where WS upgrade 403 headers
     * or custom close codes (`4003`) are not exposed by the native WebSocket stack.
     */
    suspend fun checkRevocationVerified(config: PairedHostConfig): Boolean {
        val relayUrl = config.relayUrl ?: return false
        val roomId = config.roomId ?: return false
        val ticket = config.clientTicket ?: return false
        val e2eeKey = config.e2eeKeyB64Url ?: return false

        val client = httpClientFactory(5_000L)
        return try {
            val resp = client.get(toHttpClientUrl(relayUrl, roomId)) {
                header(HttpHeaders.Authorization, "Bearer $ticket")
            }
            if (resp.status != HttpStatusCode.Forbidden) return false
            val bodyText = resp.bodyAsText()
            val headerProof = resp.headers["X-Herdall-Revocation-Proof"]?.trim()
            val jsonProof = runCatching {
                val obj = json.parseToJsonElement(bodyText).jsonObject
                if (obj["revoked"]?.jsonPrimitive?.booleanOrNull == true) {
                    obj["proof"]?.jsonPrimitive?.content
                } else {
                    null
                }
            }.getOrNull()
            val proof = jsonProof ?: headerProof ?: return false
            RelayEnvelopeCodec.verifyRevocationProof(
                crypto = crypto,
                e2eeKeyB64Url = e2eeKey,
                roomId = roomId,
                deviceId = config.deviceId,
                candidateProof = proof,
            )
        } catch (ce: CancellationException) {
            throw ce
        } catch (_: Throwable) {
            false
        } finally {
            client.close()
        }
    }

    /**
     * Requests stateless 30-day HMAC push capability grants from `POST /v1/push/capability`.
     */
    suspend fun fetchPushCapabilities(
        relayUrl: String,
        roomId: String,
        platform: String,
        apnsEnv: String?,
        tokens: List<PushCapabilityTokenInput>,
        clientTicket: String? = null,
    ): Result<List<PushCapabilityGrantEntry>> {
        if (tokens.isEmpty()) return Result.success(emptyList())
        val client = httpClientFactory(6_000L)
        return try {
            val body = buildJsonObject {
                put("platform", platform)
                put("room_id", roomId)
                if (platform == "ios" && !apnsEnv.isNullOrBlank()) {
                    put("apns_env", apnsEnv)
                }
                put("tokens", buildJsonArray {
                    for (t in tokens) {
                        add(buildJsonObject {
                            put("kind", t.kind)
                            put("token", t.token)
                        })
                    }
                })
            }.toString()
            val resp = client.post("${relayUrl.trim().trimEnd('/')}/v1/push/capability") {
                contentType(ContentType.Application.Json)
                if (!clientTicket.isNullOrBlank()) {
                    header(HttpHeaders.Authorization, "Bearer $clientTicket")
                }
                setBody(body)
            }
            if (resp.status != HttpStatusCode.OK) {
                return Result.failure(IllegalStateException("Capability request failed (HTTP ${resp.status.value})"))
            }
            val parsed = json.decodeFromString<PushCapabilityResponse>(resp.bodyAsText())
            Result.success(parsed.grants)
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            client.close()
        }
    }

    /**
     * Performs forward-secret P-256 ECDH pairing over `relay.herdall.dev` when direct LAN/Tailscale
     * hosts are unreachable within the 2.5s pairing budget.
     */
    suspend fun exchangePairingCodeViaRelay(
        payload: PairingPayload,
        deviceName: String,
        platform: String,
    ): Result<PairedHostConfig> {
        val relayUrl = payload.relayUrl
            ?: return Result.failure(IllegalStateException("QR code does not include remote relay parameters"))
        val roomId = payload.roomId
            ?: return Result.failure(IllegalStateException("QR code missing relay room ID"))
        val pairingTicket = payload.pairingTicket
            ?: return Result.failure(IllegalStateException("QR code missing relay pairing ticket"))
        val fpBytes = Base64Url.decode(payload.fingerprintB64Url)
            ?: return Result.failure(IllegalArgumentException("Invalid TLS fingerprint in QR code"))
        if (fpBytes.size != 32) {
            return Result.failure(IllegalArgumentException("Invalid TLS fingerprint length"))
        }

        val client = httpClientFactory(8_000L)
        return try {
            val exchanged = withTimeout(12_000L) {
                var result: PairExchangeResponse? = null
                var errorMessage: String? = null
                val cKeyPair = crypto.generateP256KeyPair()
                val reqNonce = crypto.randomBytes(12)
                val innerReq = buildJsonObject {
                    put("t", "pair_exchange")
                    put("code", payload.code)
                    put("device_name", deviceName)
                    put("platform", platform)
                }.toString().encodeToByteArray()
                val reqCt = RelayEnvelopeCodec.encryptPairRequest(
                    crypto = crypto,
                    code = payload.code,
                    fpBytes32 = fpBytes,
                    roomId = roomId,
                    cPub65 = cKeyPair.publicKeyUncompressed65,
                    nonce12 = reqNonce,
                    plaintext = innerReq,
                )
                val pairCFrame = buildJsonObject {
                    put("t", "pair_c")
                    put("c_pub", Base64Url.encode(cKeyPair.publicKeyUncompressed65))
                    put("nonce", Base64Url.encode(reqNonce))
                    put("ct", Base64Url.encode(reqCt))
                }.toString()

                client.webSocket(
                    urlString = toWsClientUrl(relayUrl, roomId),
                    request = {
                        header(HttpHeaders.Authorization, "Bearer $pairingTicket")
                    },
                ) {
                    var sentPairC = false
                    for (frame in incoming) {
                        if (frame !is Frame.Text) continue
                        val text = frame.readText()
                        if (text == "pong" || text == "ping") continue
                        val obj = runCatching { json.parseToJsonElement(text).jsonObject }.getOrNull()
                            ?: continue
                        when (obj["t"]?.jsonPrimitive?.content) {
                            "host_status" -> {
                                val online = obj["online"]?.jsonPrimitive?.booleanOrNull ?: false
                                if (!online) {
                                    errorMessage = "Your Mac appears to be offline or asleep (relay offline)"
                                    close(CloseReason(CloseReason.Codes.NORMAL, "host_offline"))
                                    break
                                }
                                if (!sentPairC) {
                                    sentPairC = true
                                    send(Frame.Text(pairCFrame))
                                }
                            }
                            "pair_h" -> {
                                val hPubB64 = obj["h_pub"]?.jsonPrimitive?.content.orEmpty()
                                val nonceB64 = obj["nonce"]?.jsonPrimitive?.content.orEmpty()
                                val ctB64 = obj["ct"]?.jsonPrimitive?.content.orEmpty()
                                val hPub = Base64Url.decode(hPubB64)
                                val respNonce = Base64Url.decode(nonceB64)
                                val respCt = Base64Url.decode(ctB64)
                                if (hPub == null || hPub.size != 65 || respNonce == null || respNonce.size != 12 || respCt == null) {
                                    errorMessage = "Malformed pairing response from Mac"
                                    break
                                }
                                val ss = crypto.ecdhP256(cKeyPair.privateKeyBytes, hPub)
                                if (ss == null) {
                                    errorMessage = "Key agreement failed during remote pairing"
                                    break
                                }
                                val plain = RelayEnvelopeCodec.decryptPairResponse(
                                    crypto = crypto,
                                    ecdhSs32 = ss,
                                    code = payload.code,
                                    fpBytes32 = fpBytes,
                                    roomId = roomId,
                                    cPub65 = cKeyPair.publicKeyUncompressed65,
                                    hPub65 = hPub,
                                    nonce12 = respNonce,
                                    ctAndTag = respCt,
                                )
                                if (plain == null) {
                                    errorMessage = "Pairing authentication failed (expired code or wrong fingerprint)"
                                    break
                                }
                                result = json.decodeFromString<PairExchangeResponse>(plain.decodeToString())
                                close(CloseReason(CloseReason.Codes.NORMAL, "paired"))
                                break
                            }
                        }
                    }
                }
                result ?: throw IllegalStateException(
                    errorMessage ?: "Remote pairing was rejected or timed out — tap Refresh QR on your Mac"
                )
            }

            Result.success(
                PairedHostConfig(
                    hostName = payload.hostName,
                    hosts = payload.hosts,
                    tlsPort = payload.port,
                    fingerprintB64Url = payload.fingerprintB64Url,
                    deviceId = exchanged.deviceId,
                    deviceToken = exchanged.deviceToken,
                    e2eeKeyB64Url = exchanged.e2eeKey,
                    relayUrl = exchanged.relayUrl ?: relayUrl,
                    roomId = exchanged.roomId ?: roomId,
                    clientTicket = exchanged.clientTicket,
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

    /**
     * Connects to `RelayRoom`, runs 1-RTT forward-secret P-256 ECDH handshake on every
     * `host_status { online: true }`, streams E2EE A2UI messages, and multiplexes encrypted RPCs.
     * Throws [DeviceRevokedException] ONLY on cryptographically verified revocation!
     */
    open suspend fun streamOverRelay(
        config: PairedHostConfig,
        includeEnded: Boolean,
        getDetailSession: () -> String?,
        onHostOffline: () -> Unit,
        onSessionReady: (RelaySessionHandle) -> Unit,
        onA2uiRawJson: (String) -> Unit,
        onCapabilities: (HostCapabilities) -> Unit = {},
    ) {
        val relayUrl = config.relayUrl ?: throw IllegalStateException("Relay URL missing")
        val roomId = config.roomId ?: throw IllegalStateException("Relay roomId missing")
        val ticket = config.clientTicket ?: throw IllegalStateException("Relay clientTicket missing")
        val e2eeKeyB64 = config.e2eeKeyB64Url ?: throw IllegalStateException("Relay e2eeKey missing")
        val e2eeKey32 = Base64Url.decode(e2eeKeyB64)?.takeIf { it.size == 32 }
            ?: throw IllegalStateException("Invalid e2eeKey")

        val client = httpClientFactory(8_000L)
        var verifiedRevoked = false
        var closeCode: Short? = null
        var closeMessage: String? = null
        var wsError: Throwable? = null

        try {
            client.webSocket(
                urlString = toWsClientUrl(relayUrl, roomId),
                request = {
                    header(HttpHeaders.Authorization, "Bearer $ticket")
                },
            ) {
                val sendChannel = Channel<String>(64)
                val cipherMutex = Mutex()
                val pingMutex = Mutex()
                var activeCipher: ClientSessionCipher? = null
                var pendingHandshake: PendingHandshake? = null
                val pendingRpcs = mutableMapOf<String, CompletableDeferred<Result<Unit>>>()
                val pendingHandoffs = mutableMapOf<String, CompletableDeferred<Result<HandoffResponse>>>()
                val pendingHistories = mutableMapOf<String, CompletableDeferred<Result<HistoryResponse>>>()
                val pendingGateExtends = mutableMapOf<String, CompletableDeferred<Result<GateExtendResponse>>>()
                val pendingFilePreviews = mutableMapOf<String, PendingFilePreview>()
                var rpcCounter = 0L
                var pongReceivedAtMs = Clock.System.now().toEpochMilliseconds()
                var awaitingPongSinceMs: Long? = null

                suspend fun failAllPendingRpcs(reason: String) {
                    val gateExtendsToFail = cipherMutex.withLock {
                        val geCopy = pendingGateExtends.values.toList()
                        pendingGateExtends.clear()
                        geCopy
                    }
                    for (d in gateExtendsToFail) {
                        d.complete(Result.failure(HostNoReplyException(reason)))
                    }
                    val historiesToFail = cipherMutex.withLock {
                        pendingHistories.values.toList().also { pendingHistories.clear() }
                    }
                    for (d in historiesToFail) {
                        d.complete(Result.failure(HostNoReplyException(reason)))
                    }
                    val (toFail, handoffsToFail, previewsToFail) = cipherMutex.withLock {
                        val copy = pendingRpcs.values.toList()
                        pendingRpcs.clear()
                        val hCopy = pendingHandoffs.values.toList()
                        pendingHandoffs.clear()
                        val fpCopy = pendingFilePreviews.values.toList()
                        pendingFilePreviews.clear()
                        Triple(copy, hCopy, fpCopy)
                    }
                    for (d in toFail) {
                        d.complete(Result.failure(HostNoReplyException(reason)))
                    }
                    for (d in handoffsToFail) {
                        d.complete(Result.failure(HostNoReplyException(reason)))
                    }
                    for (entry in previewsToFail) {
                        entry.deferred.complete(
                            FilePreviewResponse(
                                ok = false,
                                path = entry.path,
                                displayName = entry.path.substringAfterLast('/'),
                                fileClass = classifyTouchedPath(entry.path).fileClass.wireName,
                                errorCode = "offline",
                                errorMessage = reason,
                            )
                        )
                    }
                }

                suspend fun enqueueEncrypted(innerObj: JsonObject): Boolean {
                    val plaintext = innerObj.toString().encodeToByteArray()
                    return cipherMutex.withLock {
                        val c = activeCipher ?: return@withLock false
                        val encB64 = c.encryptC2hB64(plaintext) ?: return@withLock false
                        val outer = buildJsonObject {
                            put("t", "c2h")
                            put("e", encB64)
                        }.toString()
                        // Enqueue inside cipherMutex so frames enter sendChannel in strict txSeq order!
                        sendChannel.trySend(outer).isSuccess
                    }
                }

                val handle = object : RelaySessionHandle {
                    override suspend fun sendDetailWatch(sessionKey: String?): Boolean {
                        val obj = buildJsonObject {
                            put("t", "detail_watch")
                            if (sessionKey != null) put("session_key", sessionKey) else put("session_key", null as String?)
                        }
                        return enqueueEncrypted(obj)
                    }

                    override suspend fun sendAction(
                        surfaceId: String?,
                        function: String,
                        sessionKey: String,
                    ): Result<Unit> {
                        val (callId, deferred) = cipherMutex.withLock {
                            rpcCounter += 1L
                            val id = "r-act-$rpcCounter"
                            val d = CompletableDeferred<Result<Unit>>()
                            pendingRpcs[id] = d
                            id to d
                        }
                        val obj = buildJsonObject {
                            put("t", "action")
                            put("call_id", callId)
                            if (surfaceId != null) put("surface_id", surfaceId) else put("surface_id", null as String?)
                            put("function", function)
                            put("session_key", sessionKey)
                        }
                        if (!enqueueEncrypted(obj)) {
                            cipherMutex.withLock { pendingRpcs.remove(callId) }
                            return Result.failure(HostUnreachableException("Relay session not ready"))
                        }
                        return withTimeoutOrNull(10_000L) { deferred.await() }
                            ?: run {
                                cipherMutex.withLock { pendingRpcs.remove(callId) }
                                Result.failure(HostNoReplyException("Relay action timed out"))
                            }
                    }

                    override suspend fun sendPushTokens(request: PushTokensRequest): Result<Unit> {
                        val (callId, deferred) = cipherMutex.withLock {
                            rpcCounter += 1L
                            val id = "r-pt-$rpcCounter"
                            val d = CompletableDeferred<Result<Unit>>()
                            pendingRpcs[id] = d
                            id to d
                        }
                        val obj = buildJsonObject {
                            put("t", "push_tokens")
                            put("call_id", callId)
                            put("payload", json.encodeToJsonElement(request))
                        }
                        if (!enqueueEncrypted(obj)) {
                            cipherMutex.withLock { pendingRpcs.remove(callId) }
                            return Result.failure(HostUnreachableException("Relay session not ready"))
                        }
                        return withTimeoutOrNull(10_000L) { deferred.await() }
                            ?: run {
                                cipherMutex.withLock { pendingRpcs.remove(callId) }
                                Result.failure(HostNoReplyException("Relay push token sync timed out"))
                            }
                    }

                    override suspend fun sendGateDecision(
                        gateId: String,
                        payloadDigest: String,
                        decision: GateDecision,
                        reason: String?,
                        answers: Map<String, String>?,
                        rememberForSession: Boolean,
                    ): Result<Unit> {
                        val (callId, deferred) = cipherMutex.withLock {
                            rpcCounter += 1L
                            val id = "r-gate-$rpcCounter"
                            val d = CompletableDeferred<Result<Unit>>()
                            pendingRpcs[id] = d
                            id to d
                        }
                        val cleanReason = reason?.trim()?.takeIf { it.isNotEmpty() }
                        val obj = buildJsonObject {
                            put("t", "gate_decide")
                            put("call_id", callId)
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
                        }
                        if (!enqueueEncrypted(obj)) {
                            cipherMutex.withLock { pendingRpcs.remove(callId) }
                            return Result.failure(HostUnreachableException("Relay session not ready"))
                        }
                        return withTimeoutOrNull(10_000L) { deferred.await() }
                            ?: run {
                                cipherMutex.withLock { pendingRpcs.remove(callId) }
                                Result.failure(HostNoReplyException("Relay approval request timed out"))
                            }
                    }

                    override suspend fun sendGateExtend(
                        gateId: String,
                        payloadDigest: String,
                    ): Result<GateExtendResponse> {
                        val (callId, deferred) = cipherMutex.withLock {
                            rpcCounter += 1L
                            val id = "r-gext-$rpcCounter"
                            val d = CompletableDeferred<Result<GateExtendResponse>>()
                            pendingGateExtends[id] = d
                            id to d
                        }
                        val obj = buildJsonObject {
                            put("t", "gate_extend")
                            put("call_id", callId)
                            put("gate_id", gateId)
                            put("payload_digest", payloadDigest)
                        }
                        if (!enqueueEncrypted(obj)) {
                            cipherMutex.withLock { pendingGateExtends.remove(callId) }
                            return Result.failure(HostUnreachableException("Relay session not ready"))
                        }
                        return withTimeoutOrNull(10_000L) { deferred.await() }
                            ?: run {
                                cipherMutex.withLock { pendingGateExtends.remove(callId) }
                                Result.failure(HostNoReplyException("Relay request for more time timed out"))
                            }
                    }

                    override suspend fun sendGateRuleRevoke(
                        sessionKey: String,
                        pattern: String?,
                    ): Result<Unit> {
                        val (callId, deferred) = cipherMutex.withLock {
                            rpcCounter += 1L
                            val id = "r-grev-$rpcCounter"
                            val d = CompletableDeferred<Result<Unit>>()
                            pendingRpcs[id] = d
                            id to d
                        }
                        val obj = buildJsonObject {
                            put("t", "gate_rules_revoke")
                            put("call_id", callId)
                            put("session_key", sessionKey)
                            if (!pattern.isNullOrBlank()) {
                                put("pattern", pattern)
                            }
                        }
                        if (!enqueueEncrypted(obj)) {
                            cipherMutex.withLock { pendingRpcs.remove(callId) }
                            return Result.failure(HostUnreachableException("Relay session not ready"))
                        }
                        return withTimeoutOrNull(10_000L) { deferred.await() }
                            ?: run {
                                cipherMutex.withLock { pendingRpcs.remove(callId) }
                                Result.failure(HostNoReplyException("Relay rule revoke request timed out"))
                            }
                    }

                    override suspend fun sendSteeringEnqueue(
                        sessionKey: String,
                        mode: SteeringMode,
                        text: String,
                    ): Result<Unit> {
                        val (callId, deferred) = cipherMutex.withLock {
                            rpcCounter += 1L
                            val id = "r-steer-$rpcCounter"
                            val d = CompletableDeferred<Result<Unit>>()
                            pendingRpcs[id] = d
                            id to d
                        }
                        val obj = buildJsonObject {
                            put("t", "steering_enqueue")
                            put("call_id", callId)
                            put("session_key", sessionKey)
                            put("mode", mode.wireValue)
                            put("text", text)
                        }
                        if (!enqueueEncrypted(obj)) {
                            cipherMutex.withLock { pendingRpcs.remove(callId) }
                            return Result.failure(HostUnreachableException("Relay session not ready"))
                        }
                        return withTimeoutOrNull(10_000L) { deferred.await() }
                            ?: run {
                                cipherMutex.withLock { pendingRpcs.remove(callId) }
                                Result.failure(HostNoReplyException("Relay steering request timed out"))
                            }
                    }

                    override suspend fun sendSteeringCancel(
                        sessionKey: String,
                        noteId: String?,
                    ): Result<Unit> {
                        val (callId, deferred) = cipherMutex.withLock {
                            rpcCounter += 1L
                            val id = "r-steer-$rpcCounter"
                            val d = CompletableDeferred<Result<Unit>>()
                            pendingRpcs[id] = d
                            id to d
                        }
                        val obj = buildJsonObject {
                            put("t", "steering_cancel")
                            put("call_id", callId)
                            put("session_key", sessionKey)
                            if (!noteId.isNullOrBlank()) put("note_id", noteId)
                        }
                        if (!enqueueEncrypted(obj)) {
                            cipherMutex.withLock { pendingRpcs.remove(callId) }
                            return Result.failure(HostUnreachableException("Relay session not ready"))
                        }
                        return withTimeoutOrNull(10_000L) { deferred.await() }
                            ?: run {
                                cipherMutex.withLock { pendingRpcs.remove(callId) }
                                Result.failure(HostNoReplyException("Relay steering cancel timed out"))
                            }
                    }

                    override suspend fun sendSteeringBrake(
                        sessionKey: String,
                        reason: String?,
                    ): Result<Unit> {
                        val (callId, deferred) = cipherMutex.withLock {
                            rpcCounter += 1L
                            val id = "r-brake-$rpcCounter"
                            val d = CompletableDeferred<Result<Unit>>()
                            pendingRpcs[id] = d
                            id to d
                        }
                        val cleanReason = reason?.trim()?.takeIf { it.isNotEmpty() }
                        val obj = buildJsonObject {
                            put("t", "steering_brake")
                            put("call_id", callId)
                            put("session_key", sessionKey)
                            if (cleanReason != null) put("reason", cleanReason)
                        }
                        if (!enqueueEncrypted(obj)) {
                            cipherMutex.withLock { pendingRpcs.remove(callId) }
                            return Result.failure(HostUnreachableException("Relay session not ready"))
                        }
                        return withTimeoutOrNull(10_000L) { deferred.await() }
                            ?: run {
                                cipherMutex.withLock { pendingRpcs.remove(callId) }
                                Result.failure(HostNoReplyException("Relay pause request timed out"))
                            }
                    }

                    override suspend fun sendInboxChunk(
                        transferId: String,
                        sessionKey: String,
                        chunkIndex: Int,
                        totalChunks: Int,
                        dataB64: String,
                        caption: String?,
                    ): Result<Unit> {
                        val (callId, deferred) = cipherMutex.withLock {
                            rpcCounter += 1L
                            val id = "r-inbox-$rpcCounter"
                            val d = CompletableDeferred<Result<Unit>>()
                            pendingRpcs[id] = d
                            id to d
                        }
                        val cleanCaption = caption?.trim()?.take(500)?.takeIf { it.isNotEmpty() }
                        val obj = buildJsonObject {
                            put("t", "inbox_chunk")
                            put("call_id", callId)
                            put("transfer_id", transferId)
                            put("session_key", sessionKey)
                            put("chunk_index", chunkIndex)
                            put("total_chunks", totalChunks)
                            put("data_b64", dataB64)
                            if (cleanCaption != null && chunkIndex == 0) {
                                put("caption", cleanCaption)
                            }
                        }
                        if (!enqueueEncrypted(obj)) {
                            cipherMutex.withLock { pendingRpcs.remove(callId) }
                            return Result.failure(HostUnreachableException("Relay session not ready"))
                        }
                        return withTimeoutOrNull(15_000L) { deferred.await() }
                            ?: run {
                                cipherMutex.withLock { pendingRpcs.remove(callId) }
                                Result.failure(HostNoReplyException("Relay image chunk timed out"))
                            }
                    }

                    override suspend fun sendHandoffLaunch(
                        sessionKey: String,
                        targetAgent: AgentKind,
                    ): Result<Unit> {
                        val (callId, deferred) = cipherMutex.withLock {
                            rpcCounter += 1L
                            val id = "r-hlaunch-$rpcCounter"
                            val d = CompletableDeferred<Result<Unit>>()
                            pendingRpcs[id] = d
                            id to d
                        }
                        val obj = buildJsonObject {
                            put("t", "handoff_launch")
                            put("call_id", callId)
                            put("session_key", sessionKey)
                            put("target_agent", targetAgent.wireName)
                        }
                        if (!enqueueEncrypted(obj)) {
                            cipherMutex.withLock { pendingRpcs.remove(callId) }
                            return Result.failure(HostUnreachableException("Relay session not ready"))
                        }
                        return withTimeoutOrNull(15_000L) { deferred.await() }
                            ?: run {
                                cipherMutex.withLock { pendingRpcs.remove(callId) }
                                Result.failure(HostNoReplyException("Relay Plan-Mode launch timed out"))
                            }
                    }

                    override suspend fun sendSessionReply(
                        sessionKey: String,
                        text: String,
                    ): Result<Unit> {
                        val (callId, deferred) = cipherMutex.withLock {
                            rpcCounter += 1L
                            val id = "r-reply-$rpcCounter"
                            val d = CompletableDeferred<Result<Unit>>()
                            pendingRpcs[id] = d
                            id to d
                        }
                        val obj = buildJsonObject {
                            put("t", "session_reply")
                            put("call_id", callId)
                            put("session_key", sessionKey)
                            put("text", text)
                        }
                        if (!fitsRelayFrame(obj)) {
                            cipherMutex.withLock { pendingRpcs.remove(callId) }
                            return Result.failure(HostRefusedException(HostProblem.TEXT_TOO_LONG.code, "reply too long"))
                        }
                        if (!enqueueEncrypted(obj)) {
                            cipherMutex.withLock { pendingRpcs.remove(callId) }
                            return Result.failure(HostUnreachableException("Relay session not ready"))
                        }
                        return withTimeoutOrNull(SESSION_REPLY_TIMEOUT_MS) { deferred.await() }
                            ?: run {
                                cipherMutex.withLock { pendingRpcs.remove(callId) }
                                Result.failure(HostNoReplyException("Relay idle reply timed out"))
                            }
                    }

                    override suspend fun fetchHandoff(
                        sessionKey: String?,
                        targetAgent: AgentKind?,
                    ): Result<HandoffResponse> {
                        val (callId, deferred) = cipherMutex.withLock {
                            rpcCounter += 1L
                            val id = "r-hoff-$rpcCounter"
                            val d = CompletableDeferred<Result<HandoffResponse>>()
                            pendingHandoffs[id] = d
                            id to d
                        }
                        val obj = buildJsonObject {
                            put("t", "handoff_req")
                            put("call_id", callId)
                            if (!sessionKey.isNullOrBlank()) put("session_key", sessionKey)
                            if (targetAgent != null && targetAgent != AgentKind.CUSTOM) {
                                put("target_agent", targetAgent.wireName)
                            }
                        }
                        if (!enqueueEncrypted(obj)) {
                            cipherMutex.withLock { pendingHandoffs.remove(callId) }
                            return Result.failure(HostUnreachableException("Relay session not ready"))
                        }
                        return withTimeoutOrNull(10_000L) { deferred.await() }
                            ?: run {
                                cipherMutex.withLock { pendingHandoffs.remove(callId) }
                                Result.failure(HostNoReplyException("Relay handoff request timed out"))
                            }
                    }

                    override suspend fun fetchHistory(beforeMs: Long?): Result<HistoryResponse> {
                        val (callId, deferred) = cipherMutex.withLock {
                            rpcCounter += 1L
                            val id = "r-hist-$rpcCounter"
                            val d = CompletableDeferred<Result<HistoryResponse>>()
                            pendingHistories[id] = d
                            id to d
                        }
                        val obj = buildJsonObject {
                            put("t", "history_req")
                            put("call_id", callId)
                            if (beforeMs != null) put("before_ms", beforeMs)
                        }
                        if (!enqueueEncrypted(obj)) {
                            cipherMutex.withLock { pendingHistories.remove(callId) }
                            return Result.failure(HostUnreachableException("Relay session not ready"))
                        }
                        return withTimeoutOrNull(10_000L) { deferred.await() }
                            ?: run {
                                cipherMutex.withLock { pendingHistories.remove(callId) }
                                Result.failure(HostNoReplyException("Relay history request timed out"))
                            }
                    }

                    override suspend fun fetchFilePreview(
                        sessionKey: String,
                        path: String,
                        mode: String,
                    ): FilePreviewResponse =
                        fetchFilePreviewPart(sessionKey, FilePreviewRequest(path = path, mode = mode))

                    override suspend fun fetchFilePreviewPart(
                        sessionKey: String,
                        request: FilePreviewRequest,
                    ): FilePreviewResponse {
                        val path = request.path
                        val displayName = path.substringAfterLast('/')
                        val fileClass = classifyTouchedPath(path).fileClass.wireName
                        val (callId, deferred) = cipherMutex.withLock {
                            rpcCounter += 1L
                            val id = "r-fp-$rpcCounter"
                            val d = CompletableDeferred<FilePreviewResponse>()
                            pendingFilePreviews[id] = PendingFilePreview(path = path, deferred = d)
                            id to d
                        }
                        try {
                            val obj = buildJsonObject {
                                put("t", "file_preview_req")
                                put("call_id", callId)
                                put("session_key", sessionKey)
                                // The same fields as the body over the local network.
                                json.encodeToJsonElement(request).jsonObject.forEach { (key, value) -> put(key, value) }
                            }
                            if (!enqueueEncrypted(obj)) {
                                return FilePreviewResponse(
                                    ok = false,
                                    path = path,
                                    displayName = displayName,
                                    fileClass = fileClass,
                                    errorCode = "offline",
                                    errorMessage = "Mac host is offline. Reconnect to preview files.",
                                )
                            }
                            return withTimeoutOrNull(request.replyTimeoutMs) { deferred.await() }
                                ?: FilePreviewResponse(
                                    ok = false,
                                    path = path,
                                    displayName = displayName,
                                    fileClass = fileClass,
                                    errorCode = "timeout",
                                    errorMessage = "Preview request timed out. Try again.",
                                )
                        } finally {
                            withContext(NonCancellable) {
                                cipherMutex.withLock { pendingFilePreviews.remove(callId) }
                            }
                        }
                    }
                }

                coroutineScope {
                    val writerJob = launch {
                        for (msg in sendChannel) {
                            send(Frame.Text(msg))
                        }
                    }

                    val pingJob = launch {
                        while (isActive) {
                            delay(25_000L)
                            val now = Clock.System.now().toEpochMilliseconds()
                            pingMutex.withLock { awaitingPongSinceMs = now }
                            if (!sendChannel.trySend("ping").isSuccess) {
                                close(CloseReason(CloseReason.Codes.GOING_AWAY, "send_full"))
                                break
                            }
                            delay(10_000L)
                            val timedOut = pingMutex.withLock {
                                val sentAt = awaitingPongSinceMs
                                sentAt != null && pongReceivedAtMs < sentAt
                            }
                            if (timedOut) {
                                close(CloseReason(CloseReason.Codes.GOING_AWAY, "pong_timeout"))
                                break
                            }
                        }
                    }

                    try {
                        for (frame in incoming) {
                            if (frame !is Frame.Text) continue
                            val text = frame.readText()
                            // Filter keepalive raw text BEFORE JSON parsing!
                            if (text == "pong") {
                                pingMutex.withLock {
                                    pongReceivedAtMs = Clock.System.now().toEpochMilliseconds()
                                    awaitingPongSinceMs = null
                                }
                                continue
                            }
                            if (text == "ping") {
                                sendChannel.trySend("pong")
                                continue
                            }

                            val obj = runCatching { json.parseToJsonElement(text).jsonObject }.getOrNull()
                                ?: continue
                            when (obj["t"]?.jsonPrimitive?.content) {
                                "host_status" -> {
                                    val online = obj["online"]?.jsonPrimitive?.booleanOrNull ?: false
                                    cipherMutex.withLock {
                                        activeCipher = null
                                        pendingHandshake = null
                                    }
                                    failAllPendingRpcs("Host status changed")
                                    if (!online) {
                                        onHostOffline()
                                    } else {
                                        // Fresh 1-RTT P-256 ECDH handshake on EVERY online: true (including 4001 host replacement!).
                                        val cNonce = crypto.randomBytes(32)
                                        val cKeyPair = crypto.generateP256KeyPair()
                                        val cMac = RelayEnvelopeCodec.computeClientInitMac(
                                            crypto = crypto,
                                            e2eeKey32 = e2eeKey32,
                                            roomId = roomId,
                                            deviceId = config.deviceId,
                                            cNonce32 = cNonce,
                                            cPub65 = cKeyPair.publicKeyUncompressed65,
                                        )
                                        cipherMutex.withLock {
                                            pendingHandshake = PendingHandshake(cNonce, cKeyPair)
                                        }
                                        val hsC = buildJsonObject {
                                            put("t", "hs_c")
                                            put("c_nonce", Base64Url.encode(cNonce))
                                            put("c_pub", Base64Url.encode(cKeyPair.publicKeyUncompressed65))
                                            put("mac", Base64Url.encode(cMac))
                                        }.toString()
                                        sendChannel.trySend(hsC)
                                    }
                                }

                                "hs_h" -> {
                                    val hs = cipherMutex.withLock { pendingHandshake } ?: continue
                                    val hNonce = Base64Url.decode(obj["h_nonce"]?.jsonPrimitive?.content.orEmpty())
                                    val hPub = Base64Url.decode(obj["h_pub"]?.jsonPrimitive?.content.orEmpty())
                                    val hMac = Base64Url.decode(obj["mac"]?.jsonPrimitive?.content.orEmpty())
                                    if (hNonce == null || hNonce.size != 32 || hPub == null || hPub.size != 65 || hMac == null || hMac.size != 32) {
                                        close(CloseReason(CloseReason.Codes.PROTOCOL_ERROR, "bad_hs_h"))
                                        break
                                    }
                                    val expectedHMac = RelayEnvelopeCodec.computeHostInitMac(
                                        crypto = crypto,
                                        e2eeKey32 = e2eeKey32,
                                        roomId = roomId,
                                        deviceId = config.deviceId,
                                        cNonce32 = hs.cNonce,
                                        cPub65 = hs.cKeyPair.publicKeyUncompressed65,
                                        hNonce32 = hNonce,
                                        hPub65 = hPub,
                                    )
                                    if (!RelayEnvelopeCodec.constantTimeEqualsBytes(expectedHMac, hMac)) {
                                        close(CloseReason(CloseReason.Codes.PROTOCOL_ERROR, "bad_h_mac"))
                                        break
                                    }
                                    val ss = crypto.ecdhP256(hs.cKeyPair.privateKeyBytes, hPub)
                                    if (ss == null) {
                                        close(CloseReason(CloseReason.Codes.PROTOCOL_ERROR, "bad_ecdh"))
                                        break
                                    }
                                    val keys = RelayEnvelopeCodec.deriveSessionKeys(
                                        crypto = crypto,
                                        e2eeKey32 = e2eeKey32,
                                        ecdhSs32 = ss,
                                        roomId = roomId,
                                        deviceId = config.deviceId,
                                        cNonce32 = hs.cNonce,
                                        hNonce32 = hNonce,
                                    )
                                    val cipher = ClientSessionCipher(crypto, roomId, config.deviceId, keys)
                                    cipherMutex.withLock {
                                        activeCipher = cipher
                                        pendingHandshake = null
                                    }

                                    // Immediately send encrypted `hello`
                                    val detailKey = getDetailSession()
                                    val helloObj = buildJsonObject {
                                        put("t", "hello")
                                        put("device_token", config.deviceToken)
                                        put("include_ended", includeEnded)
                                        if (detailKey != null) put("detail_session", detailKey)
                                        else put("detail_session", null as String?)
                                    }
                                    if (!enqueueEncrypted(helloObj)) {
                                        close(CloseReason(CloseReason.Codes.GOING_AWAY, "hello_send_failed"))
                                        break
                                    }
                                    onSessionReady(handle)
                                }

                                "h2c" -> {
                                    val encB64 = obj["e"]?.jsonPrimitive?.content ?: continue
                                    val plain = cipherMutex.withLock {
                                        activeCipher?.decryptH2cB64(encB64)
                                    }
                                    if (plain == null) {
                                        close(CloseReason(CloseReason.Codes.PROTOCOL_ERROR, "decrypt_or_replay_failed"))
                                        break
                                    }
                                    val inner = runCatching {
                                        json.parseToJsonElement(plain.decodeToString()).jsonObject
                                    }.getOrNull() ?: continue

                                    when (inner["t"]?.jsonPrimitive?.content) {
                                        "a2ui" -> {
                                            inner["caps"]?.let { capsElem ->
                                                runCatching {
                                                    json.decodeFromJsonElement<HostCapabilities>(capsElem)
                                                }.getOrNull()?.let(onCapabilities)
                                            }
                                            val msgElem = inner["msg"] ?: continue
                                            onA2uiRawJson(msgElem.toString())
                                        }
                                        "handoff_res" -> {
                                            val callId = inner["call_id"]?.jsonPrimitive?.contentOrNull ?: continue
                                            val ok = inner["ok"]?.jsonPrimitive?.booleanOrNull ?: false
                                            val err = inner["error"]?.jsonPrimitive?.contentOrNull
                                            val code = inner["error_code"]?.jsonPrimitive?.contentOrNull
                                            val deferred = cipherMutex.withLock { pendingHandoffs.remove(callId) }
                                            if (deferred != null) {
                                                if (ok) {
                                                    val parsed = inner["handoff"]?.let { elem ->
                                                        runCatching { json.decodeFromJsonElement<HandoffResponse>(elem) }.getOrNull()
                                                    }
                                                    if (parsed != null) deferred.complete(Result.success(parsed))
                                                    else deferred.complete(Result.failure(IllegalStateException("Malformed handoff response")))
                                                } else {
                                                    deferred.complete(Result.failure(HostRefusedException(code, err ?: "Handoff unavailable")))
                                                }
                                            }
                                        }
                                        "history_res" -> {
                                            val callId = inner["call_id"]?.jsonPrimitive?.contentOrNull ?: continue
                                            val deferred = cipherMutex.withLock { pendingHistories.remove(callId) } ?: continue
                                            val page = inner["history"]?.let { elem ->
                                                runCatching { json.decodeFromJsonElement<HistoryResponse>(elem) }.getOrNull()
                                            }
                                            val code = inner["error_code"]?.jsonPrimitive?.contentOrNull
                                            val err = inner["error"]?.jsonPrimitive?.contentOrNull
                                            deferred.complete(
                                                if (page != null) Result.success(page)
                                                else Result.failure(HostRefusedException(code, err ?: "History unavailable"))
                                            )
                                        }
                                        "file_preview_res" -> {
                                            val callId = inner["call_id"]?.jsonPrimitive?.contentOrNull ?: continue
                                            val ok = inner["ok"]?.jsonPrimitive?.booleanOrNull ?: false
                                            val err = inner["error"]?.jsonPrimitive?.contentOrNull
                                            val pending = cipherMutex.withLock { pendingFilePreviews.remove(callId) }
                                            if (pending != null) {
                                                val parsed = if (ok) {
                                                    inner["preview"]?.let { elem ->
                                                        runCatching {
                                                            json.decodeFromJsonElement<FilePreviewResponse>(elem)
                                                        }.getOrNull()
                                                    }
                                                } else {
                                                    null
                                                }
                                                if (parsed != null) {
                                                    pending.deferred.complete(parsed)
                                                } else {
                                                    val code = err ?: "relay_error"
                                                    val msg = when (code) {
                                                        "device_revoked" -> "This device has been revoked on your Mac."
                                                        "session_not_found" -> "Session is no longer active on your Mac."
                                                        "too_many_requests" -> "Too many preview requests in flight. Try again in a moment."
                                                        else -> "Could not load file preview over relay ($code)."
                                                    }
                                                    pending.deferred.complete(
                                                        FilePreviewResponse(
                                                            ok = false,
                                                            path = pending.path,
                                                            displayName = pending.path.substringAfterLast('/'),
                                                            fileClass = classifyTouchedPath(pending.path).fileClass.wireName,
                                                            errorCode = code,
                                                            errorMessage = msg,
                                                        )
                                                    )
                                                }
                                            }
                                        }
                                        "gate_extend_res" -> {
                                            // Typed sibling of the generic ack below: it carries the new deadline.
                                            val callId = inner["call_id"]?.jsonPrimitive?.contentOrNull ?: continue
                                            val ok = inner["ok"]?.jsonPrimitive?.booleanOrNull ?: false
                                            val err = inner["error"]?.jsonPrimitive?.contentOrNull
                                            val code = inner["error_code"]?.jsonPrimitive?.contentOrNull
                                            val deferred = cipherMutex.withLock { pendingGateExtends.remove(callId) }
                                            if (deferred != null) {
                                                if (ok) {
                                                    deferred.complete(
                                                        Result.success(
                                                            GateExtendResponse(
                                                                ok = true,
                                                                expiresAtMs = inner["expires_at_ms"]?.jsonPrimitive?.longOrNull ?: 0L,
                                                                maxExpiresAtMs = inner["max_expires_at_ms"]?.jsonPrimitive?.longOrNull,
                                                            )
                                                        )
                                                    )
                                                } else {
                                                    deferred.complete(Result.failure(HostRefusedException(code, err ?: "Relay RPC failed")))
                                                }
                                            }
                                        }
                                        "action_res", "push_tokens_res", "gate_res", "gate_rules_revoke_res", "steering_res", "inbox_res", "handoff_launch_res", "session_reply_res" -> {
                                            val callId = inner["call_id"]?.jsonPrimitive?.contentOrNull ?: continue
                                            val ok = inner["ok"]?.jsonPrimitive?.booleanOrNull ?: false
                                            val err = inner["error"]?.jsonPrimitive?.contentOrNull
                                            val code = inner["error_code"]?.jsonPrimitive?.contentOrNull
                                            val deferred = cipherMutex.withLock { pendingRpcs.remove(callId) }
                                            if (deferred != null) {
                                                if (ok) deferred.complete(Result.success(Unit))
                                                else deferred.complete(Result.failure(HostRefusedException(code, err ?: "Relay RPC failed")))
                                            }
                                        }
                                        "revoked" -> {
                                            verifiedRevoked = true
                                            close(CloseReason(CloseReason.Codes.NORMAL, "revoked"))
                                            break
                                        }
                                    }
                                }
                            }
                        }
                    } finally {
                        pingJob.cancel()
                        sendChannel.close()
                        writerJob.cancel()
                        failAllPendingRpcs("Relay disconnected")
                        val reason = runCatching { closeReason.await() }.getOrNull()
                        closeCode = reason?.code
                        closeMessage = reason?.message
                    }
                }
            }
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            wsError = t
        } finally {
            client.close()
        }

        if (verifiedRevoked) {
            throw DeviceRevokedException("Device revocation confirmed over E2EE channel")
        }

        // Verify 4003 close reason `"revoked:<proof>"` cryptographically
        if (closeCode == 4003.toShort() && closeMessage?.startsWith("revoked:") == true) {
            val proof = closeMessage!!.removePrefix("revoked:")
            if (RelayEnvelopeCodec.verifyRevocationProof(crypto, e2eeKeyB64, roomId, config.deviceId, proof)) {
                throw DeviceRevokedException("Device revocation proof verified (4003)")
            }
        }

        // Cross-engine fallback (OkHttp & iOS Darwin): check non-upgrade HTTP GET revocation proof
        // whenever WS upgrade failed or closed abnormally (`1006`/`4003`).
        if (wsError != null || closeCode == null || closeCode == 1006.toShort() || closeCode == 4003.toShort()) {
            if (checkRevocationVerified(config)) {
                throw DeviceRevokedException("Device revocation proof verified via HTTP preflight")
            }
        }

        if (wsError != null) {
            throw wsError
        }
    }

    private data class PendingHandshake(
        val cNonce: ByteArray,
        val cKeyPair: P256KeyPair,
    )

    private data class PendingFilePreview(
        val path: String,
        val deferred: CompletableDeferred<FilePreviewResponse>,
    )
}
