package dev.herdall.shared.cloud

import dev.herdall.shared.crypto.PlatformCrypto
import dev.herdall.shared.i18n.HerdallSharedStrings
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.CloudAccess
import dev.herdall.shared.model.CloudLeave
import dev.herdall.shared.model.FilePreviewResponse
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.HandoffResponse
import dev.herdall.shared.model.HostProblem
import dev.herdall.shared.model.HostRefusedException
import dev.herdall.shared.model.HostUnreachableException
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.SteeringMode
import dev.herdall.shared.model.classifyTouchedPath
import dev.herdall.shared.net.DeviceRevokedException
import dev.herdall.shared.net.PushTokensRequest
import dev.herdall.shared.relay.Base64Url
import dev.herdall.shared.relay.RelaySessionHandle
import dev.herdall.shared.relay.createRelayHttpClient
import io.ktor.client.HttpClient
import io.ktor.client.plugins.websocket.webSocket
import io.ktor.client.request.headers
import io.ktor.client.request.request
import io.ktor.client.request.setBody
import io.ktor.client.statement.bodyAsText
import io.ktor.http.ContentType
import io.ktor.http.HttpMethod
import io.ktor.http.contentType
import io.ktor.websocket.Frame
import io.ktor.websocket.readText
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.datetime.Clock
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

private const val CONNECT_TIMEOUT_MS = 8_000L
private const val REQUEST_TIMEOUT_MS = 12_000L

/** How often the list is looked over for sessions whose machine went silent. */
private const val REVIEW_MS = 30_000L
private const val STATUS_CLOSED = 410

/** Lists nothing: nothing is that new. */
private const val ONLY_STATUS = "/sessions?after=9000000000000000"

/** What the relay gives out in place of a push token begins with this. */
private const val PUSH_HANDLE_PREFIX = "hch1."

/** What the phone keeps about a board and may change: its pins and mutes. */
internal interface CloudAccessStore {
    /** False once the user removed the board from this phone. */
    fun isKept(): Boolean
    fun read(): CloudAccess
    fun write(change: (CloudAccess) -> CloudAccess)
}

/** Reads a cloud board directly, also while every computer of the user is off. */
internal open class CloudBoardClient(
    private val crypto: PlatformCrypto,
    private val allowLoopbackHttp: Boolean = false,
    private val nowMs: () -> Long = { Clock.System.now().toEpochMilliseconds() },
    private val httpClientFactory: (connectTimeoutMs: Long) -> HttpClient = ::createRelayHttpClient,
) {
    /** One write to this phone's places at a time, so [leave] can tell that none comes after it. */
    private val writing = Mutex()

    /** The entry for [rawUri] once the relay confirmed that the link is still open. */
    suspend fun open(rawUri: String): Result<PairedHostConfig> {
        val host = CloudBoard.hostFromUri(crypto, rawUri, HerdallSharedStrings.cloudName(), allowLoopbackHttp)
            ?: return Result.failure(IllegalArgumentException(HerdallSharedStrings.CLOUD_LINK_INVALID))
        val board = board(host)
        val answer = send(board, HttpMethod.Get, ONLY_STATUS)
            .getOrElse { return Result.failure(HostUnreachableException(HerdallSharedStrings.CLOUD_LINK_UNREACHABLE)) }
        return when (answer.status) {
            200 -> Result.success(host)
            STATUS_CLOSED -> Result.failure(IllegalStateException(HerdallSharedStrings.CLOUD_LINK_CLOSED))
            else -> Result.failure(HostUnreachableException(HerdallSharedStrings.CLOUD_LINK_UNREACHABLE))
        }
    }

    /**
     * Follows the board until the connection ends. Throws [DeviceRevokedException] when the link was
     * turned off on another device.
     */
    open suspend fun stream(
        config: PairedHostConfig,
        store: CloudAccessStore,
        getDetailSession: () -> String?,
        onSessionReady: (RelaySessionHandle) -> Unit,
        onA2uiRawJson: (String) -> Unit,
    ) {
        val board = board(config)
        val sessions = CloudSessions(board)
        val news = Channel<News>(Channel.UNLIMITED)
        val handle = handle(config, store) { dismissedKey -> news.trySend(News(dismissedKey = dismissedKey)) }
        val client = httpClientFactory(CONNECT_TIMEOUT_MS)
        var problem: Throwable? = null
        try {
            client.webSocket(
                urlString = board.url("/live").replaceFirst("http", "ws"),
                request = { headers { board.authHeaders.forEach { (name, value) -> append(name, value) } } },
            ) {
                val reader = launch {
                    try {
                        for (frame in incoming) {
                            val text = (frame as? Frame.Text)?.readText() ?: continue
                            parse(text)?.let { news.trySend(News(frame = it)) }
                        }
                    } finally {
                        news.close()
                    }
                }
                val review = launch {
                    while (true) {
                        delay(REVIEW_MS)
                        news.trySend(News())
                    }
                }
                var isReady = false
                var shownList: String? = null
                for (item in news) {
                    item.dismissedKey?.let(sessions::removeSession)
                    item.frame?.let { take(sessions, it) }
                    if (!isReady) {
                        if (item.frame?.text("t") != "synced") continue
                        isReady = true
                        onSessionReady(handle)
                    }
                    val now = nowMs()
                    val access = store.read()
                    val list = sessions.missionMessage(access, config.hostName, now)
                    if (list != shownList) onA2uiRawJson(list)
                    shownList = list
                    getDetailSession()?.let { sessions.detailMessage(it, access, now) }?.let(onA2uiRawJson)
                }
                review.cancel()
                reader.join()
            }
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            problem = t
        } finally {
            client.close()
        }
        // iOS does not tell why a socket was closed, so the relay is asked.
        if (send(board, HttpMethod.Get, ONLY_STATUS).getOrNull()?.status == STATUS_CLOSED) {
            throw DeviceRevokedException("Cloud link closed")
        }
        problem?.let { throw it }
    }

    /** A frame from the board, a session the user dismissed, or neither: time to look again. */
    private class News(val frame: JsonObject? = null, val dismissedKey: String? = null)

    private fun parse(text: String): JsonObject? =
        runCatching { CloudSessions.json.parseToJsonElement(text) as JsonObject }.getOrNull()

    private fun take(sessions: CloudSessions, frame: JsonObject) {
        val slot = frame.text("slot")
        when (frame.text("t")) {
            "item" -> sessions.put(
                slot ?: return,
                frame.number("seq") ?: return,
                frame.number("at_ms") ?: return,
                frame.text("e") ?: return,
            )
            "gone" -> sessions.remove(slot ?: return)
            "synced" -> (frame["slots"] as? JsonArray)?.let { slots ->
                sessions.keepOnly(slots.mapTo(mutableSetOf()) { (it as JsonPrimitive).content })
            }
        }
    }

    /**
     * What the phone can do with a board. The rest of what a computer offers is refused: there is
     * nobody to ask. [onChange] gets the session that was dismissed, or null for another change.
     */
    open fun handle(
        config: PairedHostConfig,
        store: CloudAccessStore,
        onChange: (dismissedKey: String?) -> Unit = {},
    ): RelaySessionHandle {
        val board = board(config)
        return object : RelaySessionHandle {
            override suspend fun sendDetailWatch(sessionKey: String?): Boolean {
                onChange(null)
                return true
            }

            override suspend fun sendAction(surfaceId: String?, function: String, sessionKey: String): Result<Unit> {
                when (function) {
                    "pin_session" -> store.write { it.copy(pinned = it.pinned.plusLatest(sessionKey)) }
                    "unpin_session" -> store.write { it.copy(pinned = it.pinned - sessionKey) }
                    "mute_session" -> store.write { it.copy(muted = it.muted.plusLatest(sessionKey)) }
                    "unmute_session" -> store.write { it.copy(muted = it.muted - sessionKey) }
                    "dismiss_ended" -> {
                        val slot = board.slot(CloudItemKind.SESSION, sessionKey)
                        val result = change(board, HttpMethod.Delete, "/sessions/$slot").map { }
                        if (result.isSuccess) onChange(sessionKey)
                        return result
                    }
                    else -> return refused()
                }
                onChange(null)
                return if (function.endsWith("mute_session")) writeMutes(board, config, store) else Result.success(Unit)
            }

            override suspend fun sendPushTokens(request: PushTokensRequest): Result<Unit> {
                // A live activity shows all sessions of one computer. Every machine knows only its own.
                val token = request.alertPushToken ?: return Result.success(Unit)
                return write(board, config.deviceToken, store) {
                    val handle = pushHandle(board, config.deviceToken, request, token)
                    buildJsonObject {
                        put("platform", request.alertPlatform)
                        put("e2ee_key", config.e2eeKeyB64Url)
                        put("alert_handle", handle)
                    }
                }.onSuccess {
                    store.write { it.copy(alertsFor = alertsFor(request), alertsAtMs = nowMs()) }
                }
            }

            override suspend fun sendGateDecision(
                gateId: String,
                payloadDigest: String,
                decision: GateDecision,
                reason: String?,
                answers: Map<String, String>?,
                rememberForSession: Boolean,
            ): Result<Unit> = refused()

            override suspend fun sendSteeringEnqueue(sessionKey: String, mode: SteeringMode, text: String): Result<Unit> =
                refused()

            override suspend fun sendSteeringCancel(sessionKey: String, noteId: String?): Result<Unit> = refused()

            override suspend fun sendSteeringBrake(sessionKey: String, reason: String?): Result<Unit> = refused()

            override suspend fun sendInboxChunk(
                transferId: String,
                sessionKey: String,
                chunkIndex: Int,
                totalChunks: Int,
                dataB64: String,
                caption: String?,
            ): Result<Unit> = refused()

            override suspend fun sendHandoffLaunch(sessionKey: String, targetAgent: AgentKind): Result<Unit> = refused()

            override suspend fun fetchHandoff(sessionKey: String?, targetAgent: AgentKind?): Result<HandoffResponse> =
                refused()

            override suspend fun fetchFilePreview(sessionKey: String, path: String, mode: String): FilePreviewResponse =
                FilePreviewResponse(
                    ok = false,
                    path = path,
                    displayName = path.substringAfterLast('/'),
                    fileClass = classifyTouchedPath(path).fileClass.wireName,
                    errorCode = "offline",
                    errorMessage = "Not available for cloud sessions",
                )
        }
    }

    /**
     * Takes this phone off a board it no longer keeps, so that no machine alerts it any more. False
     * when that has to be tried again.
     */
    open suspend fun leave(place: CloudLeave): Boolean {
        val board = CloudBoard.of(crypto, place.key, place.relayUrl) ?: return true
        // A write that is still on its way would put the phone back. Later ones find it not kept.
        writing.withLock { }
        return listOf(place.slot, mutesSlot(board, place.slot)).all { slot ->
            send(board, HttpMethod.Delete, "/devices/$slot").getOrNull()?.status in setOf(200, STATUS_CLOSED)
        }
    }

    /** Whether the machines have to be told how to alert this phone: never done, a new token, or long ago. */
    fun needsAlerts(access: CloudAccess, request: PushTokensRequest): Boolean {
        val wanted = alertsFor(request) ?: return false
        return access.alertsFor != wanted || nowMs() - access.alertsAtMs >= ALERTS_REFRESH_MS
    }

    private fun alertsFor(request: PushTokensRequest): String? = request.alertPushToken?.let { token ->
        Base64Url.encode(crypto.sha256("${request.alertPlatform}|${request.apnsEnvironment}|$token".encodeToByteArray()))
    }

    private val PushTokensRequest.alertPushToken: String?
        get() = fcmToken?.takeIf { it.isNotBlank() } ?: alertToken?.takeIf { it.isNotBlank() }

    private val PushTokensRequest.alertPlatform: String
        get() = if (fcmToken.isNullOrBlank()) "ios" else "android"

    private val PushTokensRequest.apnsEnvironment: String
        get() = if (apnsEnv.equals("production", ignoreCase = true)) "production" else "sandbox"

    /**
     * Every machine can read this phone's entry, so it must not find the push token there: with it
     * anybody could alert the phone for good. The relay hides the token in a handle that only works for
     * this board, and only while the phone is on it.
     */
    private suspend fun pushHandle(board: CloudBoard, slot: String, request: PushTokensRequest, token: String): String {
        val body = buildJsonObject {
            put("platform", request.alertPlatform)
            if (request.alertPlatform == "ios") put("apns_env", request.apnsEnvironment)
            put("token", token)
        }
        return change(board, HttpMethod.Post, "/devices/$slot", body).getOrThrow()
            ?.text("handle")?.takeIf { it.startsWith(PUSH_HANDLE_PREFIX) }
            ?: throw HostUnreachableException("The relay gave no push handle")
    }

    private fun mutesSlot(board: CloudBoard, phoneSlot: String) =
        board.slot(CloudItemKind.DEVICE, "mutes|$phoneSlot")

    /** The machines send the alerts, so they have to know which sessions to keep quiet about. */
    private suspend fun writeMutes(board: CloudBoard, config: PairedHostConfig, store: CloudAccessStore): Result<Unit> =
        write(board, mutesSlot(board, config.deviceToken), store) {
            buildJsonObject { put("muted", JsonArray(store.read().muted.map { JsonPrimitive(it) })) }
        }

    /** Writes the [item] of this phone, unless the user removed the board meanwhile. */
    private suspend fun write(
        board: CloudBoard,
        slot: String,
        store: CloudAccessStore,
        item: suspend () -> JsonObject,
    ): Result<Unit> = writing.withLock {
        if (!store.isKept()) return@withLock Result.success(Unit)
        try {
            val plain = item().toString().encodeToByteArray()
            // A clock that was set back would lose against the entry from before, so its number counts.
            val known = put(board, slot, nowMs(), plain)
            if (known != null && put(board, slot, known + 1, plain) != null) {
                throw HostUnreachableException("The relay kept an older entry")
            }
            Result.success(Unit)
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(t)
        }
    }

    /** Null once written, or the number of the entry that is newer for the relay. */
    private suspend fun put(board: CloudBoard, slot: String, seq: Long, plain: ByteArray): Long? {
        val body = buildJsonObject {
            put("seq", seq)
            put("e", board.seal(CloudItemKind.DEVICE, slot, seq, plain))
        }
        val answer = change(board, HttpMethod.Put, "/devices/$slot", body).getOrThrow()
        if (answer?.text("stale") != "true") return null
        return answer.number("seq") ?: throw HostUnreachableException("The relay kept an older entry")
    }

    /** What the relay said to an accepted request. */
    private suspend fun change(
        board: CloudBoard,
        method: HttpMethod,
        path: String,
        body: JsonObject? = null,
    ): Result<JsonObject?> = send(board, method, path, body).mapCatching { answer ->
        when (answer.status) {
            200 -> parse(answer.text)
            STATUS_CLOSED -> throw DeviceRevokedException("Cloud link closed")
            429 -> throw HostRefusedException(HostProblem.BUSY.code, "Too many requests")
            else -> throw HostUnreachableException("The relay answered ${answer.status}")
        }
    }

    private class Answer(val status: Int, val text: String)

    /** The answer, or why the relay could not be asked. */
    private suspend fun send(
        board: CloudBoard,
        method: HttpMethod,
        path: String,
        body: JsonObject? = null,
    ): Result<Answer> {
        val client = httpClientFactory(CONNECT_TIMEOUT_MS)
        return try {
            val answer = withTimeoutOrNull(REQUEST_TIMEOUT_MS) {
                val response = client.request(board.url(path)) {
                    this.method = method
                    headers { board.authHeaders.forEach { (name, value) -> append(name, value) } }
                    if (body != null) {
                        contentType(ContentType.Application.Json)
                        setBody(body.toString())
                    }
                }
                Answer(response.status.value, response.bodyAsText())
            }
            answer?.let { Result.success(it) } ?: Result.failure(HostUnreachableException())
        } catch (ce: CancellationException) {
            throw ce
        } catch (t: Throwable) {
            Result.failure(HostUnreachableException(t.message ?: "The relay is not reachable"))
        } finally {
            client.close()
        }
    }

    private fun board(config: PairedHostConfig): CloudBoard =
        CloudBoard.of(crypto, config) ?: throw IllegalStateException("Damaged cloud link")

    private fun <T> refused(): Result<T> =
        Result.failure(HostRefusedException(HostProblem.NOT_LISTENING.code, "Not available for cloud sessions"))

    private companion object {
        const val MAX_MARKED = 100

        /** The board forgets a phone after 60 days without a word from it. */
        const val ALERTS_REFRESH_MS = 15 * 24 * 60 * 60_000L

        /** Sessions leave the board after days, their marks would stay forever. */
        fun Set<String>.plusLatest(key: String): Set<String> = (this - key + key).toList().takeLast(MAX_MARKED).toSet()
    }
}
