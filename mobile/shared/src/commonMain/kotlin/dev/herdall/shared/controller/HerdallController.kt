package dev.herdall.shared.controller

import dev.herdall.shared.a2ui.A2uiStore
import dev.herdall.shared.a2ui.MISSION_CONTROL_SURFACE_ID
import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.a2ui.SESSION_DETAIL_SURFACE_PREFIX
import dev.herdall.shared.a2ui.SessionDetailUiState
import dev.herdall.shared.crypto.PlatformCrypto
import dev.herdall.shared.demo.DemoMissionData
import dev.herdall.shared.cloud.CLOUD_LINK_PREFIX
import dev.herdall.shared.cloud.CloudAccessStore
import dev.herdall.shared.cloud.CloudBoardClient
import dev.herdall.shared.i18n.HerdallSharedStrings
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.CatchUpDigest
import dev.herdall.shared.model.CloudAccess
import dev.herdall.shared.model.CloudLeave
import dev.herdall.shared.model.ConnectionState
import dev.herdall.shared.model.FilePreviewRequest
import dev.herdall.shared.model.FilePreviewResponse
import dev.herdall.shared.model.FilePreviewResult
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.HandoffCandidate
import dev.herdall.shared.model.HandoffResponse
import dev.herdall.shared.model.HistoryState
import dev.herdall.shared.model.HostAction
import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.HostNoReplyException
import dev.herdall.shared.model.HostProblem
import dev.herdall.shared.model.HostUnreachableException
import dev.herdall.shared.model.hostProblemText
import dev.herdall.shared.model.loadPreview
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PairedHostsStoreState
import dev.herdall.shared.model.PairingUriParser
import dev.herdall.shared.model.ProactiveHandoffSignal
import dev.herdall.shared.model.SessionStatus
import dev.herdall.shared.model.SteeringMode
import dev.herdall.shared.model.TransportKind
import dev.herdall.shared.model.classifyTouchedPath
import dev.herdall.shared.model.classifyTransport
import dev.herdall.shared.model.cleanDiscoveredServiceName
import dev.herdall.shared.net.DeviceRevokedException
import dev.herdall.shared.net.DirectProbeResult
import dev.herdall.shared.net.HerdallClient
import dev.herdall.shared.net.PushTokensRequest
import dev.herdall.shared.net.constantTimeEquals
import dev.herdall.shared.net.fingerprintShortHex
import dev.herdall.shared.relay.Base64Url
import dev.herdall.shared.relay.PushCapabilityTokenInput
import dev.herdall.shared.relay.RelaySessionHandle
import dev.herdall.shared.relay.RelayStreamClient
import dev.herdall.shared.storage.HostConfigStorage
import dev.herdall.shared.util.PlatformLock
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.datetime.Clock
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlin.math.min
import kotlin.random.Random

private const val DIRECT_PROBE_BUDGET_MS = 2_500L
private const val BACKGROUND_LIVE_TRANSPORT_BUDGET_MS = 2_500L
private const val BACKGROUND_DIRECT_PROBE_BUDGET_MS = 1_500L
private const val BACKGROUND_RELAY_BUDGET_MS = 6_000L
private const val COLD_START_TRANSPORT_WAIT_MS = 8_000L
private const val LAN_UPGRADE_PROBE_TIMEOUT_MS = 2_000L
private const val LAN_PROBE_BACKOFF_INITIAL_MS = 60_000L
private const val LAN_PROBE_BACKOFF_MAX_MS = 300_000L
private const val GRANT_REFRESH_WINDOW_SEC = 15L * 86_400L

/** The board forgets a phone by itself after this time (`DEVICE_TTL_MS` in the relay). */
private const val CLOUD_DEVICE_TTL_MS = 60L * 24L * 60L * 60_000L

/** Demo-mode "More time" step; mirrors the daemon's `GATE_EXTEND_STEP_SEC`. */
private const val GATE_EXTEND_STEP_MS = 60_000L

private class RelayChunkAbortException : Exception()

private sealed class ActiveTransport {
    data class Direct(val host: String) : ActiveTransport()
    data class Relay(val handle: RelaySessionHandle) : ActiveTransport()
}

private data class LanProbeFailureState(
    val nextAllowedAtMs: Long,
    val backoffMs: Long,
)

/**
 * Shared cross-platform controller consumed by both SwiftUI (via SKIE AsyncSequence) and
 * Jetpack Compose ViewModel. Owns pinned TLS 1.3 SSE, 2.5s parallel direct probing -> E2EE Relay
 * failover, probe-before-switch LAN upgrade, universal pairing, A2UI v1.0 projection, push
 * capability grant caching, and safe action dispatch.
 */
class HerdallController internal constructor(
    private val storage: HostConfigStorage,
    private val client: HerdallClient,
    private val store: A2uiStore,
    private val crypto: PlatformCrypto?,
    private val relayClient: RelayStreamClient?,
    private val cloudClient: CloudBoardClient?,
) {
    constructor(
        storage: HostConfigStorage,
        client: HerdallClient = HerdallClient(),
        store: A2uiStore = A2uiStore(),
        crypto: PlatformCrypto? = null,
        relayClient: RelayStreamClient? = crypto?.let { RelayStreamClient(it) },
    ) : this(storage, client, store, crypto, relayClient, crypto?.let { CloudBoardClient(it) })

    private val lock = PlatformLock()
    private val pushFlushMutex = Mutex()
    private val dormantSyncMutex = Mutex()
    private val cloudLeaveMutex = Mutex()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val grantJson = Json { ignoreUnknownKeys = true; isLenient = true }

    private var streamJob: Job? = null
    private var lanUpgradeJob: Job? = null
    private var lastEventId: String? = null
    private var watchedDetailSession: String? = null
    private var activeHost: String? = null
    private var activeTransport: ActiveTransport? = null
    private var cachedPushTokens: PushTokensRequest? = null
    private var pendingClearLiveActivityToken: Boolean = false
    private var wasBackgrounded: Boolean = false
    private val lanProbeBackoff = mutableMapOf<String, LanProbeFailureState>()

    val missionState: StateFlow<MissionControlUiState> = store.missionState
    val detailState: StateFlow<SessionDetailUiState?> = store.detailState

    /** True while the saved computers cannot be read yet, which is not the same as having none. */
    private var fleetLocked = false
    private val initialFleet = storage.loadFleetOrNull() ?: PairedHostsStoreState().also { fleetLocked = true }
    private var cloudLeaves = initialFleet.cloudLeaves
    private val _pairedHosts = MutableStateFlow(initialFleet.hosts)
    val pairedHosts: StateFlow<List<PairedHostConfig>> = _pairedHosts.asStateFlow()

    private val _activeHostId = MutableStateFlow(initialFleet.activeHost?.hostId)
    val activeHostId: StateFlow<String?> = _activeHostId.asStateFlow()

    private val _pairedHost = MutableStateFlow(initialFleet.activeHost)
    val pairedHost: StateFlow<PairedHostConfig?> = _pairedHost.asStateFlow()

    private val _fcmTokenSynced = MutableStateFlow(
        !_pairedHost.value?.syncedFcmToken.isNullOrBlank()
    )
    val fcmTokenSynced: StateFlow<Boolean> = _fcmTokenSynced.asStateFlow()

    private val _connectionState = MutableStateFlow<ConnectionState>(
        if (_pairedHost.value == null && !fleetLocked) ConnectionState.Unpaired
        else ConnectionState.Connecting(_pairedHost.value?.hosts?.firstOrNull().orEmpty())
    )
    val connectionState: StateFlow<ConnectionState> = _connectionState.asStateFlow()

    private val _actionError = MutableStateFlow<String?>(null)
    val actionError: StateFlow<String?> = _actionError.asStateFlow()

    private val _canRetryActionError = MutableStateFlow(false)
    val canRetryActionError: StateFlow<Boolean> = _canRetryActionError.asStateFlow()

    private var lastRetryableAction: (() -> Unit)? = null

    private val _gateBusyIds = MutableStateFlow<Set<String>>(emptySet())
    val gateBusyIds: StateFlow<Set<String>> = _gateBusyIds.asStateFlow()

    /**
     * Requests whose answer the computer accepted; set before the id leaves [gateBusyIds]. Only this
     * proves that an answer arrived: a missing [actionError] or a request that went away does not.
     */
    private val _deliveredGateIds = MutableStateFlow<Set<String>>(emptySet())
    val deliveredGateIds: StateFlow<Set<String>> = _deliveredGateIds.asStateFlow()

    /**
     * Gates with a "More time" request in flight. Separate from [gateBusyIds] so an extend never
     * swallows an Allow/Deny tap (decideGate drops taps for ids in [gateBusyIds]).
     */
    private val _gateExtendBusyIds = MutableStateFlow<Set<String>>(emptySet())
    val gateExtendBusyIds: StateFlow<Set<String>> = _gateExtendBusyIds.asStateFlow()

    private val _hostCapabilities = MutableStateFlow(HostCapabilities())
    val hostCapabilities: StateFlow<HostCapabilities> = _hostCapabilities.asStateFlow()

    private val _steeringBusy = MutableStateFlow(false)
    val steeringBusy: StateFlow<Boolean> = _steeringBusy.asStateFlow()

    /** Whether the last note or reply arrived. Final once [steeringBusy] is false again. */
    private val _messageDelivered = MutableStateFlow(false)
    val messageDelivered: StateFlow<Boolean> = _messageDelivered.asStateFlow()

    private val _inboxBusy = MutableStateFlow(false)
    val inboxBusy: StateFlow<Boolean> = _inboxBusy.asStateFlow()
    private val inboxUploadMutex = Mutex()

    private val _ruleRevokeBusyKeys = MutableStateFlow<Set<String>>(emptySet())
    val ruleRevokeBusyKeys: StateFlow<Set<String>> = _ruleRevokeBusyKeys.asStateFlow()

    private val _inboxNotice = MutableStateFlow<String?>(null)
    val inboxNotice: StateFlow<String?> = _inboxNotice.asStateFlow()

    private val _catchUpDigest = MutableStateFlow<CatchUpDigest?>(null)
    val catchUpDigest: StateFlow<CatchUpDigest?> = _catchUpDigest.asStateFlow()

    private var lastBackgroundedAtMs: Long? = null
    private var pendingCatchUpSinceMs: Long? = null
    private var relayTransferCounter: Long = 0L

    /** Counts brief requests: only the latest one may change what is shown. */
    private var handoffRequest = 0

    /** The brief for [HandoffResponse.briefTarget], which can still be the agent picked before. */
    private val _handoffState = MutableStateFlow<HandoffResponse?>(null)
    val handoffState: StateFlow<HandoffResponse?> = _handoffState.asStateFlow()

    private val _handoffBusy = MutableStateFlow(false)
    val handoffBusy: StateFlow<Boolean> = _handoffBusy.asStateFlow()

    private val _handoffError = MutableStateFlow<String?>(null)
    val handoffError: StateFlow<String?> = _handoffError.asStateFlow()

    /** Counts history requests: an answer for another computer or to an older request is dropped. */
    private var historyRequest = 0
    private val _historyState = MutableStateFlow(HistoryState())
    val historyState: StateFlow<HistoryState> = _historyState.asStateFlow()

    private val _discoveredLanHost = MutableStateFlow<String?>(null)
    val discoveredLanHost: StateFlow<String?> = _discoveredLanHost.asStateFlow()

    private val _isDemoMode = MutableStateFlow(false)
    val isDemoMode: StateFlow<Boolean> = _isDemoMode.asStateFlow()

    fun onLanHostHint(serviceName: String) {
        if (_pairedHost.value != null) return
        val cleaned = cleanDiscoveredServiceName(serviceName)
        if (cleaned.isNotBlank()) {
            _discoveredLanHost.value = cleaned
        }
    }

    fun enterDemoMode() = lock.withLock {
        streamJob?.cancel()
        streamJob = null
        lanUpgradeJob?.cancel()
        lanUpgradeJob = null
        activeTransport = null
        _isDemoMode.value = true
        _hostCapabilities.value = HostCapabilities(
            gateEnabled = true,
            canApprove = true,
            steeringEnabled = true,
            canSteer = true,
            inboxEnabled = true,
            remoteHandoffEnabled = true,
            remoteIdleReplyEnabled = true,
            openReplyEnabled = true,
            remoteOpenReplyEnabled = true,
            historyEnabled = true,
            filePreviewMode = "all_touched",
        )
        val demoState = DemoMissionData.buildInitialMissionState()
        store.setDirectMissionState(demoState)
        store.setDirectDetailState(null)
    }

    fun exitDemoMode() = lock.withLock {
        if (!_isDemoMode.value) return@withLock
        _isDemoMode.value = false
        _hostCapabilities.value = HostCapabilities()
        clearHandoff()
        clearHistory()
        store.reset()
        val cfg = _pairedHost.value
        if (cfg == null) {
            _connectionState.value = ConnectionState.Unpaired
        } else {
            launchStreamLoopLocked(cfg)
        }
    }

    fun start() = lock.withLock {
        leaveCloudBoards()
        if (_isDemoMode.value) return@withLock
        if (_connectionState.value is ConnectionState.Revoked) return@withLock
        readLockedFleetLocked()
        val cfg = _pairedHost.value
        if (cfg == null) {
            if (!fleetLocked) _connectionState.value = ConnectionState.Unpaired
            return@withLock
        }
        if (streamJob?.isActive == true) return@withLock
        launchStreamLoopLocked(cfg)
    }

    fun stop() = lock.withLock {
        streamJob?.cancel()
        streamJob = null
        lanUpgradeJob?.cancel()
        lanUpgradeJob = null
        activeTransport = null
    }

    fun onAppBackground() = lock.withLock {
        wasBackgrounded = true
        markAppBackgrounded()
    }

    private fun persistFleetLocked(
        hosts: List<PairedHostConfig>,
        activeId: String?,
    ): PairedHostConfig? {
        val effectiveActive = hosts.firstOrNull { it.hostId == activeId } ?: hosts.firstOrNull()
        val state = PairedHostsStoreState(
            hosts = hosts,
            activeHostId = effectiveActive?.hostId,
            cloudLeaves = cloudLeaves,
        )
        runCatching { storage.saveFleet(state) }
        _pairedHosts.value = hosts
        _activeHostId.value = effectiveActive?.hostId
        _pairedHost.value = effectiveActive
        return effectiveActive
    }

    private fun upsertHostInFleetLocked(
        updated: PairedHostConfig,
        makeActive: Boolean = false,
    ): PairedHostConfig {
        val current = _pairedHosts.value
        val existingIdx = current.indexOfFirst {
            it.hostId == updated.hostId ||
                (updated.fingerprintB64Url.isNotBlank() && it.fingerprintB64Url == updated.fingerprintB64Url)
        }
        val nextHosts = if (existingIdx >= 0) {
            current.toMutableList().apply { this[existingIdx] = updated }
        } else {
            current + updated
        }
        val nextActiveId = if (makeActive) updated.hostId else (_activeHostId.value ?: updated.hostId)
        persistFleetLocked(nextHosts, nextActiveId)
        return updated
    }

    /** Keeps how the computer names itself in limit alerts, so a tap finds it also while it is away. */
    private fun rememberAlertTag(hostId: String, caps: HostCapabilities) = lock.withLock {
        val host = _pairedHosts.value.firstOrNull { it.hostId == hostId } ?: return@withLock
        val updated = host.withAlertTag(caps)
        if (updated != host) upsertHostInFleetLocked(updated)
    }

    private fun PairedHostConfig.withAlertTag(caps: HostCapabilities): PairedHostConfig =
        caps.alertHostTag?.takeIf { it.isNotBlank() }?.let { copy(alertHostTag = it) } ?: this

    /** Reads the computers that were still locked away when the app started. */
    private fun readLockedFleetLocked() {
        if (!fleetLocked) return
        val fleet = storage.loadFleetOrNull() ?: return
        fleetLocked = false
        cloudLeaves = fleet.cloudLeaves
        leaveCloudBoards()
        _pairedHosts.value = fleet.hosts
        _activeHostId.value = fleet.activeHost?.hostId
        _pairedHost.value = fleet.activeHost
        recomputeFcmSyncedLocked()
    }

    private fun resolveHostLocked(hostIdOrRoomId: String?): PairedHostConfig? {
        readLockedFleetLocked()
        val query = hostIdOrRoomId?.trim()?.takeIf { it.isNotEmpty() } ?: return _pairedHost.value
        return _pairedHosts.value.firstOrNull { it.hostId == query || it.roomId == query }
            ?: _pairedHost.value
    }

    fun onAppForeground() {
        checkCatchUpDigestOnResume()
        leaveCloudBoards()
        val result = lock.withLock {
            if (_isDemoMode.value || _connectionState.value is ConnectionState.Revoked) {
                return@withLock null
            }
            readLockedFleetLocked()
            val c = _pairedHost.value
            if (c == null) {
                if (!fleetLocked) _connectionState.value = ConnectionState.Unpaired
                return@withLock null
            }
            val restart = wasBackgrounded || streamJob?.isActive != true
            wasBackgrounded = false
            if (restart) {
                restartStreamLocked(c)
            }
            Triple(c, activeTransport, restart)
        } ?: return
        val (cfg, transport, shouldRestart) = result
        if (!shouldRestart && transport != null) {
            flushCachedPushTokens(cfg, transport)
        }
        syncDormantHostsAlertTokensIfNeeded()
    }

    fun destroy() {
        stop()
        scope.cancel()
    }

    fun clearError() {
        lock.withLock { lastRetryableAction = null }
        _canRetryActionError.value = false
        _actionError.value = null
    }

    private fun setActionError(message: String, retryAction: (() -> Unit)? = null) {
        lock.withLock { lastRetryableAction = retryAction }
        _canRetryActionError.value = retryAction != null
        _actionError.value = message
    }

    /** An answer, note, reply or picture did not arrive. Always leaves an error, also when this phone was removed. */
    private fun reportUndelivered(
        cfg: PairedHostConfig,
        err: Throwable,
        message: String,
        retryAction: (() -> Unit)? = null,
    ) {
        if (err is DeviceRevokedException) {
            handleRevoked(cfg.hostId)
            setActionError(hostProblemText(err, HostAction.OTHER))
        } else {
            setActionError(message, retryAction)
        }
    }

    fun retryLastAction() {
        val action = lock.withLock {
            val next = lastRetryableAction
            lastRetryableAction = null
            next
        }
        _canRetryActionError.value = false
        _actionError.value = null
        action?.invoke()
    }

    fun retryNow() = lock.withLock {
        if (_connectionState.value is ConnectionState.Revoked) return@withLock
        val cfg = _pairedHost.value ?: return@withLock
        lanProbeBackoff.clear()
        restartStreamLocked(cfg)
    }

    /**
     * Called by native Bonjour/NSD discovery when `_herdall._tcp` resolves a live LAN IP.
     * Verifies `fp` TXT prefix constant-time, then performs an out-of-band pinned TLS
     * `/v1/health` probe BEFORE switching off `RELAY`/`TAILSCALE` (preventing AP-isolation thrashing).
     */
    fun onLanEndpointDiscovered(lanIp: String, port: Int, fpPrefix: String? = null) {
        val cleanedIp = lanIp.trim()
        val jobToStart = lock.withLock {
            val candidateFp = fpPrefix?.trim()?.lowercase()
            if (candidateFp.isNullOrBlank()) return@withLock null
            val matched = _pairedHosts.value.firstOrNull { host ->
                host.tlsPort == port &&
                    fingerprintShortHex(host.fingerprintB64Url)?.let { constantTimeEquals(it, candidateFp) } == true
            } ?: return@withLock null

            val updated = matched.withPrioritizedHost(cleanedIp)
            if (updated != matched) {
                upsertHostInFleetLocked(updated, makeActive = (updated.hostId == _activeHostId.value))
            }

            // Only run probe-before-switch LAN upgrade for the currently active host.
            if (updated.hostId != _activeHostId.value) return@withLock null

            if (_isDemoMode.value || _connectionState.value is ConnectionState.Revoked || streamJob?.isActive != true) {
                return@withLock null
            }

            val conn = _connectionState.value
            val shouldProbeUpgrade = when (conn) {
                is ConnectionState.Connected -> conn.transport == TransportKind.RELAY || conn.transport == TransportKind.TAILSCALE
                is ConnectionState.HostOffline, is ConnectionState.Reconnecting -> true
                else -> false
            }
            if (!shouldProbeUpgrade) return@withLock null

            val nowMs = Clock.System.now().toEpochMilliseconds()
            val failState = lanProbeBackoff[cleanedIp]
            if (failState != null && nowMs < failState.nextAllowedAtMs) return@withLock null
            if (lanUpgradeJob?.isActive == true) return@withLock null

            val candidateCfg = updated
            val job = scope.launch(start = CoroutineStart.LAZY) {
                when (val probe = client.probeHealth(candidateCfg, cleanedIp, LAN_UPGRADE_PROBE_TIMEOUT_MS)) {
                    is DirectProbeResult.Revoked -> {
                        val stillMatches = lock.withLock {
                            !_isDemoMode.value && _pairedHost.value?.deviceId == candidateCfg.deviceId
                        }
                        if (stillMatches) {
                            handleRevoked(candidateCfg.hostId)
                        }
                    }
                    is DirectProbeResult.Reachable -> {
                        lock.withLock {
                            if (!isActive ||
                                _isDemoMode.value ||
                                _connectionState.value is ConnectionState.Revoked ||
                                streamJob?.isActive != true
                            ) {
                                return@withLock
                            }
                            val latestBase = _pairedHost.value ?: return@withLock
                            if (latestBase.deviceId != candidateCfg.deviceId) return@withLock
                            lanProbeBackoff.remove(cleanedIp)
                            _hostCapabilities.value = probe.capabilities
                            val latest = latestBase.withPrioritizedHost(cleanedIp).withAlertTag(probe.capabilities)
                            upsertHostInFleetLocked(latest, makeActive = true)
                            activeHost = cleanedIp
                            restartStreamLocked(latest)
                        }
                    }
                    is DirectProbeResult.Unreachable -> {
                        lock.withLock {
                            if (_pairedHost.value?.deviceId != candidateCfg.deviceId) return@withLock
                            val nowMsInner = Clock.System.now().toEpochMilliseconds()
                            val prev = lanProbeBackoff[cleanedIp]
                            val nextBackoff = if (prev == null) {
                                LAN_PROBE_BACKOFF_INITIAL_MS
                            } else {
                                min(LAN_PROBE_BACKOFF_MAX_MS, prev.backoffMs * 2L)
                            }
                            lanProbeBackoff[cleanedIp] = LanProbeFailureState(
                                nextAllowedAtMs = nowMsInner + nextBackoff,
                                backoffMs = nextBackoff,
                            )
                        }
                    }
                }
            }
            lanUpgradeJob = job
            job
        }
        jobToStart?.start()
    }

    /**
     * Universal QR pairing: probes direct LAN/Tailscale hosts in parallel within 2.5s (without
     * burning the single-use pairing code), POSTs `/v1/pair/exchange` ONCE to the winner, or falls
     * back to forward-secret P-256 ECDH pairing over `relay.herdall.dev`.
     */
    suspend fun pairWithUri(
        rawUri: String,
        deviceName: String,
        platform: String,
    ): Result<PairedHostConfig> {
        if (rawUri.trim().startsWith(CLOUD_LINK_PREFIX)) return addCloudLink(rawUri)
        val parsed = PairingUriParser.parse(rawUri).getOrElse { return Result.failure(it) }

        val directWinner = client.findFirstReachablePairingHost(parsed, DIRECT_PROBE_BUDGET_MS)
        val exchangedResult = if (directWinner != null) {
            client.exchangePairingCodeOnHost(parsed, directWinner, deviceName, platform)
        } else if (parsed.hasRelay && relayClient != null) {
            relayClient.exchangePairingCodeViaRelay(parsed, deviceName, platform)
        } else {
            Result.failure(IllegalStateException("Could not reach your host over LAN/Tailscale within 2.5s"))
        }

        return useNewHost(exchangedResult.getOrElse { return Result.failure(it) })
    }

    /** Shows the user's cloud sessions on this phone, next to its computers. There is one such entry. */
    private suspend fun addCloudLink(rawUri: String): Result<PairedHostConfig> {
        val cloud = cloudClient ?: return Result.failure(HostUnreachableException())
        val host = cloud.open(rawUri).getOrElse { return Result.failure(it) }
        val earlier = _pairedHosts.value.filter { it.isCloud }
        // The same link again keeps this phone's place on the board and its marks.
        val used = useNewHost(earlier.firstOrNull { it.hostId == host.hostId } ?: host)
        if (used.isSuccess) earlier.filter { it.hostId != host.hostId }.forEach { unpairHost(it.hostId) }
        return used
    }

    private fun useNewHost(exchanged: PairedHostConfig): Result<PairedHostConfig> {
        val nowMs = Clock.System.now().toEpochMilliseconds()
        val enrichedExchanged = exchanged.copy(lastConnectedAtMs = nowMs)
        var previousActive: PairedHostConfig? = null
        val saveResult = runCatching {
            lock.withLock {
                previousActive = _pairedHost.value
                upsertHostInFleetLocked(enrichedExchanged, makeActive = true)
                _isDemoMode.value = false
                _discoveredLanHost.value = null
                activeHost = enrichedExchanged.hosts.firstOrNull()
                activeTransport = null
                lastEventId = null
                lanProbeBackoff.clear()
                _hostCapabilities.value = HostCapabilities()
                clearHandoff()
                clearHistory()
                clearError()
                recomputeFcmSyncedLocked()
                store.reset()
                restartStreamLocked(enrichedExchanged)
            }
        }
        val prevToDemote = previousActive
        if (saveResult.isSuccess && prevToDemote != null && prevToDemote.hostId != enrichedExchanged.hostId) {
            demoteDormantHostLiveActivity(prevToDemote)
        }
        return saveResult.fold(
            onSuccess = { Result.success(enrichedExchanged) },
            onFailure = { Result.failure(it) },
        )
    }

    @Throws(Exception::class)
    suspend fun pairWithUriOrThrow(
        rawUri: String,
        deviceName: String,
        platform: String,
    ): PairedHostConfig = pairWithUri(rawUri, deviceName, platform).getOrThrow()

    fun switchHost(hostId: String) {
        val cleanId = hostId.trim()
        if (cleanId.isEmpty()) return
        val prevToDemote = lock.withLock {
            val target = _pairedHosts.value.firstOrNull { it.hostId == cleanId || it.roomId == cleanId }
                ?: return@withLock null
            if (!_isDemoMode.value && _activeHostId.value == target.hostId && streamJob?.isActive == true) {
                return@withLock null
            }
            val prev = _pairedHost.value
            val nowMs = Clock.System.now().toEpochMilliseconds()
            val updatedTarget = target.copy(lastConnectedAtMs = nowMs)
            upsertHostInFleetLocked(updatedTarget, makeActive = true)
            _isDemoMode.value = false
            lanUpgradeJob?.cancel()
            lanUpgradeJob = null
            activeHost = updatedTarget.hosts.firstOrNull()
            activeTransport = null
            lastEventId = null
            watchedDetailSession = null
            lanProbeBackoff.clear()
            _hostCapabilities.value = HostCapabilities()
            clearHandoff()
            clearHistory()
            clearError()
            recomputeFcmSyncedLocked()
            store.setWatchedDetailSession(null)
            store.reset()
            restartStreamLocked(updatedTarget)
            prev?.takeIf { it.hostId != updatedTarget.hostId }
        }
        if (prevToDemote != null) {
            demoteDormantHostLiveActivity(prevToDemote)
        }
    }

    fun selectHostByIdOrRoom(hostIdOrRoomId: String?): Boolean {
        val query = hostIdOrRoomId?.trim()?.takeIf { it.isNotEmpty() } ?: return false
        val matched = lock.withLock {
            _pairedHosts.value.firstOrNull { it.hostId == query || it.roomId == query }
        } ?: return false
        if (_activeHostId.value == matched.hostId && !_isDemoMode.value) {
            return false
        }
        switchHost(matched.hostId)
        return true
    }

    /**
     * The paired computer a low-limit alert came from. The alert only names it in its identifier,
     * `herdall.quota.<computer>.<limit>[.<period>]` (`build_quota_alert` in src/apns.rs). The computer
     * tells the phone its tag; for one that has not yet, it is the start of the SHA-256 of its room or name.
     */
    fun hostIdForLimitAlert(alertId: String): String? {
        val wanted = alertId.removePrefix("herdall.quota.").substringBefore('.')
        if (wanted.isBlank()) return null
        _pairedHosts.value.firstOrNull { it.alertHostTag == wanted }?.let { return it.hostId }
        val sha = crypto ?: return null
        fun matches(name: String?) = !name.isNullOrBlank() && wanted == sha.sha256(name.encodeToByteArray())
            .take(8).joinToString("") { (it.toInt() and 0xFF).toString(16).padStart(2, '0') }
        return _pairedHosts.value.firstOrNull { matches(it.roomId) || matches(it.hostName) }?.hostId
    }

    fun unpairHost(hostId: String) = lock.withLock {
        val cleanId = hostId.trim()
        if (cleanId.isEmpty()) return@withLock
        val current = _pairedHosts.value
        val target = current.firstOrNull { it.hostId == cleanId || it.roomId == cleanId } ?: return@withLock
        val access = target.cloud
        val relayUrl = target.relayUrl
        if (access != null && relayUrl != null) {
            // Kept until it worked: without the key this phone could never take itself off again.
            val nowMs = Clock.System.now().toEpochMilliseconds()
            cloudLeaves = cloudLeaves + CloudLeave(access.key, relayUrl, target.deviceToken, nowMs)
            leaveCloudBoards()
        }
        val wasActive = target.hostId == _activeHostId.value
        val remaining = current.filterNot { it.hostId == target.hostId }
        if (!wasActive) {
            persistFleetLocked(remaining, _activeHostId.value)
            return@withLock
        }
        streamJob?.cancel()
        streamJob = null
        lanUpgradeJob?.cancel()
        lanUpgradeJob = null
        activeHost = null
        activeTransport = null
        lastEventId = null
        watchedDetailSession = null
        lanProbeBackoff.clear()
        _hostCapabilities.value = HostCapabilities()
        clearHandoff()
        clearHistory()
        store.setWatchedDetailSession(null)
        store.reset()
        val nextActive = persistFleetLocked(remaining, remaining.firstOrNull()?.hostId)
        recomputeFcmSyncedLocked()
        if (nextActive == null) {
            _connectionState.value = ConnectionState.Unpaired
        } else {
            activeHost = nextActive.hosts.firstOrNull()
            restartStreamLocked(nextActive)
        }
    }

    /** Takes this phone off the boards the user removed, as often as it needs. */
    private fun leaveCloudBoards() {
        val cloud = cloudClient ?: return
        scope.launch {
            cloudLeaveMutex.withLock {
                for (place in lock.withLock { cloudLeaves }) {
                    val age = Clock.System.now().toEpochMilliseconds() - place.sinceMs
                    if (age < CLOUD_DEVICE_TTL_MS && !cloud.leave(place)) continue
                    lock.withLock {
                        cloudLeaves = cloudLeaves - place
                        persistFleetLocked(_pairedHosts.value, _activeHostId.value)
                    }
                }
            }
        }
    }

    fun unpair() {
        val activeId = lock.withLock { _activeHostId.value }
        if (activeId != null) {
            unpairHost(activeId)
            return
        }
        lock.withLock {
            streamJob?.cancel()
            streamJob = null
            lanUpgradeJob?.cancel()
            lanUpgradeJob = null
            persistFleetLocked(emptyList(), null)
            activeHost = null
            activeTransport = null
            lastEventId = null
            watchedDetailSession = null
            lanProbeBackoff.clear()
            recomputeFcmSyncedLocked()
            store.setWatchedDetailSession(null)
            store.reset()
            _connectionState.value = ConnectionState.Unpaired
        }
    }

    fun openSessionDetail(sessionKey: String) {
        if (_isDemoMode.value) {
            mutateDemoSessions { map ->
                map[sessionKey]?.let { map[sessionKey] = DemoMissionData.withFreshGate(it, DemoMissionData.nowMs()) }
            }
            val sess = missionState.value.sessions[sessionKey] ?: _historyState.value.session(sessionKey)
            store.setDirectDetailState(sess?.let { DemoMissionData.buildDetailState(it) })
            return
        }
        val (cfg, transport) = lock.withLock {
            watchedDetailSession = sessionKey
            store.setWatchedDetailSession(sessionKey)
            val c = _pairedHost.value
            val t = activeTransport
            if (c != null && t !is ActiveTransport.Relay && _connectionState.value !is ConnectionState.Revoked) {
                restartStreamLocked(c)
            }
            c to t
        }
        if (cfg == null) return
        when (transport) {
            is ActiveTransport.Relay -> {
                scope.launch {
                    transport.handle.sendDetailWatch(sessionKey)
                }
            }
            is ActiveTransport.Direct -> {
                scope.launch {
                    client.fetchSurface(cfg, transport.host, "$SESSION_DETAIL_SURFACE_PREFIX$sessionKey")
                        .onSuccess { store.applyMessage(it) }
                        .onFailure { err ->
                            if (err is DeviceRevokedException) handleRevoked(cfg.hostId)
                        }
                }
            }
            null -> {
                val host = lock.withLock { activeHost ?: cfg.hosts.firstOrNull() } ?: return
                scope.launch {
                    client.fetchSurface(cfg, host, "$SESSION_DETAIL_SURFACE_PREFIX$sessionKey")
                        .onSuccess { store.applyMessage(it) }
                        .onFailure { err ->
                            if (err is DeviceRevokedException) handleRevoked(cfg.hostId)
                        }
                }
            }
        }
    }

    fun closeSessionDetail() {
        val relayHandle = lock.withLock {
            if (_isDemoMode.value) {
                store.setDirectDetailState(null)
                return@withLock null
            }
            if (watchedDetailSession == null) return@withLock null
            watchedDetailSession = null
            store.setWatchedDetailSession(null)
            val t = activeTransport
            if (t is ActiveTransport.Relay) {
                t.handle
            } else {
                val cfg = _pairedHost.value
                if (cfg != null && _connectionState.value !is ConnectionState.Revoked) {
                    restartStreamLocked(cfg)
                }
                null
            }
        }
        if (relayHandle != null) {
            scope.launch { relayHandle.sendDetailWatch(null) }
        }
    }

    fun pinSession(sessionKey: String, pinned: Boolean) {
        if (_isDemoMode.value) {
            mutateDemoSessions { map ->
                map[sessionKey]?.let { map[sessionKey] = it.copy(pinned = pinned) }
            }
            return
        }
        dispatchSafeAction(if (pinned) "pin_session" else "unpin_session", sessionKey)
    }

    fun muteSession(sessionKey: String, muted: Boolean) {
        if (_isDemoMode.value) {
            mutateDemoSessions { map ->
                map[sessionKey]?.let { map[sessionKey] = it.copy(muted = muted) }
            }
            return
        }
        dispatchSafeAction(if (muted) "mute_session" else "unmute_session", sessionKey)
    }

    /**
     * Suspending background-safe mute for BroadcastReceiver `goAsync()` / lock-screen actions.
     * Uses the live transport when foregrounded, otherwise probes LAN briefly and falls back to
     * a short-lived one-shot E2EE Relay session so 5G lock-screen taps succeed before OS freeze.
     */
    suspend fun muteSessionBackground(
        sessionKey: String,
        muted: Boolean = true,
        hostId: String? = null,
    ): Boolean {
        if (sessionKey.isBlank()) return false
        if (_isDemoMode.value) {
            muteSession(sessionKey, muted)
            return true
        }
        val cfg = lock.withLock { resolveHostLocked(hostId) } ?: return false
        val fn = if (muted) "mute_session" else "unmute_session"
        val res = executeBackgroundRpc(
            cfg = cfg,
            directCall = { host ->
                client.sendAction(cfg, host, MISSION_CONTROL_SURFACE_ID, fn, sessionKey).map { }
            },
            relayCall = { handle ->
                handle.sendAction(MISSION_CONTROL_SURFACE_ID, fn, sessionKey)
            },
        )
        if (res.exceptionOrNull() is DeviceRevokedException) handleRevoked(cfg.hostId)
        return res.isSuccess
    }

    /**
     * Suspending background-safe `On Host` (`DEFER_LOCAL`) gate action for BroadcastReceiver `goAsync()`.
     * ARCHITECTURAL RED LINE: strictly defers locally; never allows from lock screen or notifications.
     */
    suspend fun deferGateBackground(
        gateId: String,
        payloadDigest: String,
        hostId: String? = null,
    ): Boolean {
        if (gateId.isBlank() || payloadDigest.isBlank()) return false
        if (_isDemoMode.value) {
            decideGate(gateId, payloadDigest, GateDecision.DEFER_LOCAL)
            return true
        }
        val cfg = lock.withLock {
            if (gateId in _gateBusyIds.value) return@withLock null
            _gateBusyIds.value = _gateBusyIds.value + gateId
            resolveHostLocked(hostId)
        } ?: return false
        return try {
            val res = executeBackgroundRpc(
                cfg = cfg,
                directCall = { host ->
                    client.decideGate(
                        config = cfg,
                        host = host,
                        gateId = gateId,
                        payloadDigest = payloadDigest,
                        decision = GateDecision.DEFER_LOCAL,
                    )
                },
                relayCall = { handle ->
                    handle.sendGateDecision(
                        gateId = gateId,
                        payloadDigest = payloadDigest,
                        decision = GateDecision.DEFER_LOCAL,
                    )
                },
            )
            if (res.exceptionOrNull() is DeviceRevokedException) handleRevoked(cfg.hostId)
            res.isSuccess
        } finally {
            lock.withLock { _gateBusyIds.value = _gateBusyIds.value - gateId }
        }
    }

    private suspend fun executeBackgroundRpc(
        cfg: PairedHostConfig,
        directCall: suspend (String) -> Result<Unit>,
        relayCall: suspend (RelaySessionHandle) -> Result<Unit>,
    ): Result<Unit> {
        val (liveTransport, preferredHost, isCurrentActive) = lock.withLock {
            Triple(activeTransport, activeHost, _activeHostId.value == cfg.hostId)
        }
        if (isCurrentActive && liveTransport != null) {
            val liveRes = withTimeoutOrNull(BACKGROUND_LIVE_TRANSPORT_BUDGET_MS) {
                when (liveTransport) {
                    is ActiveTransport.Relay -> relayCall(liveTransport.handle)
                    is ActiveTransport.Direct -> directCall(liveTransport.host)
                }
            }
            if (liveRes != null) {
                if (liveRes.isSuccess) return liveRes
                if (liveRes.exceptionOrNull() is DeviceRevokedException) return liveRes
            }
            // Stale/frozen live transport (e.g., Wi-Fi->5G handoff or iOS background freeze):
            // fall through to fresh direct probe + one-shot E2EE Relay.
        }

        val rawHosts = cfg.hosts
        val orderedHosts = if (isCurrentActive && preferredHost != null && preferredHost in rawHosts) {
            listOf(preferredHost) + rawHosts.filter { it != preferredHost }
        } else {
            rawHosts
        }
        if (orderedHosts.isNotEmpty()) {
            when (val probe = probeDirectHostsParallel(cfg, orderedHosts, BACKGROUND_DIRECT_PROBE_BUDGET_MS)) {
                is DirectProbeResult.Revoked -> {
                    handleRevoked(cfg.hostId)
                    return Result.failure(DeviceRevokedException("Device revoked"))
                }
                is DirectProbeResult.Reachable -> {
                    if (isCurrentActive) {
                        lock.withLock { activeHost = probe.host }
                    }
                    val directRes = directCall(probe.host)
                    if (directRes.isSuccess || directRes.exceptionOrNull() is DeviceRevokedException) {
                        return directRes
                    }
                }
                is DirectProbeResult.Unreachable -> {}
            }
        }

        if (cfg.hasRelay && relayClient != null) {
            return executeOneShotOverRelay(cfg, BACKGROUND_RELAY_BUDGET_MS, relayCall)
        }
        return Result.failure(HostUnreachableException("Host unreachable"))
    }

    private suspend fun <T> executeOneShotOverRelay(
        cfg: PairedHostConfig,
        timeoutMs: Long,
        op: suspend (RelaySessionHandle) -> Result<T>,
    ): Result<T> {
        if (cfg.isCloud) {
            val cloud = cloudClient ?: return Result.failure(HostUnreachableException("Relay unavailable"))
            return withTimeoutOrNull(timeoutMs) { op(cloud.handle(cfg, cloudAccess(cfg))) }
                ?: Result.failure(HostNoReplyException("Relay background action timed out"))
        }
        val rc = relayClient ?: return Result.failure(HostUnreachableException("Relay unavailable"))
        if (!cfg.hasRelay) return Result.failure(HostUnreachableException("Relay not configured"))
        val outcome = CompletableDeferred<Result<T>>()
        val job = scope.launch {
            val streamScope = this
            try {
                rc.streamOverRelay(
                    config = cfg,
                    includeEnded = false,
                    getDetailSession = { null },
                    onHostOffline = {
                        outcome.complete(Result.failure(HostUnreachableException("Host is offline")))
                    },
                    onSessionReady = { handle ->
                        // Launch on streamScope so the incoming loop keeps reading the RPC ack frame!
                        streamScope.launch {
                            val res = try {
                                op(handle)
                            } catch (ce: CancellationException) {
                                throw ce
                            } catch (t: Throwable) {
                                Result.failure(t)
                            }
                            outcome.complete(res)
                        }
                    },
                    onA2uiRawJson = {},
                )
                outcome.complete(Result.failure(HostNoReplyException("Relay stream ended before ack")))
            } catch (ce: CancellationException) {
                throw ce
            } catch (e: DeviceRevokedException) {
                handleRevoked(cfg.hostId)
                outcome.complete(Result.failure(e))
            } catch (t: Throwable) {
                outcome.complete(Result.failure(t))
            }
        }
        return try {
            withTimeoutOrNull(timeoutMs) { outcome.await() }
                ?: Result.failure(HostNoReplyException("Relay background action timed out"))
        } finally {
            job.cancel()
        }
    }

    fun dismissEnded(sessionKey: String) {
        if (_isDemoMode.value) {
            mutateDemoSessions { map -> map.remove(sessionKey) }
            return
        }
        dispatchSafeAction("dismiss_ended", sessionKey)
    }

    fun watchTurn(sessionKey: String, watched: Boolean) {
        if (_isDemoMode.value) {
            mutateDemoSessions { map ->
                map[sessionKey]?.let { map[sessionKey] = it.copy(watched = watched) }
            }
            return
        }
        dispatchSafeAction(if (watched) "watch_turn" else "unwatch_turn", sessionKey)
    }

    /** False when nothing was sent because another message, pause or cancel is still on its way. */
    fun enqueueSteering(sessionKey: String, mode: SteeringMode, text: String): Boolean {
        val clean = text.trim()
        if (clean.isEmpty()) return false
        if (_isDemoMode.value) {
            _messageDelivered.value = true
            mutateDemoSessions { map ->
                map[sessionKey]?.let {
                    map[sessionKey] = it.copy(pendingSteeringCount = (it.pendingSteeringCount + 1).coerceAtMost(3))
                }
            }
            continueDemoSession(sessionKey) { sess, now ->
                if (sess.pendingSteeringCount == 0) sess
                else sess.copy(
                    pendingSteeringCount = sess.pendingSteeringCount - 1,
                    lastSteeringDeliveredAtMs = now,
                )
            }
            return true
        }
        val (cfg, transport) = startMessage() ?: return false
        if (cfg == null) {
            setActionError(HerdallSharedStrings.errNotConnected())
            _steeringBusy.value = false
            return true
        }
        clearError()
        scope.launch {
            try {
                val err = when (transport) {
                    is ActiveTransport.Relay -> transport.handle.sendSteeringEnqueue(sessionKey, mode, clean).exceptionOrNull()
                    is ActiveTransport.Direct -> client.enqueueSteering(cfg, transport.host, sessionKey, mode, clean).exceptionOrNull()
                    null -> {
                        val h = lock.withLock { activeHost ?: cfg.hosts.firstOrNull() }
                        if (h != null) client.enqueueSteering(cfg, h, sessionKey, mode, clean).exceptionOrNull()
                        else HostUnreachableException()
                    }
                }
                // No retry: the apps put the text back into the box, and a second way to send it
                // would deliver it twice.
                if (err == null) _messageDelivered.value = true
                else reportUndelivered(cfg, err, hostProblemText(err, HostAction.NOTE))
            } finally {
                _steeringBusy.value = false
            }
        }
        return true
    }

    /** Takes the one slot for messages; null when it is in use. [messageDelivered] is about this one now. */
    private fun startMessage(): Pair<PairedHostConfig?, ActiveTransport?>? = lock.withLock {
        if (_steeringBusy.value) return@withLock null
        _messageDelivered.value = false
        _steeringBusy.value = true
        _pairedHost.value to activeTransport
    }

    /** Pause and Clear notes. Their own flag: a reply may be on its way for half a minute, and Pause must not wait. */
    private var isControlBusy = false

    fun cancelSteering(sessionKey: String) {
        if (_isDemoMode.value) {
            mutateDemoSessions { map ->
                map[sessionKey]?.let { map[sessionKey] = it.copy(pendingSteeringCount = 0, brakePending = false) }
            }
            return
        }
        val (cfg, transport) = lock.withLock {
            if (isControlBusy) return@withLock null
            isControlBusy = true
            _pairedHost.value to activeTransport
        } ?: return
        if (cfg == null) {
            isControlBusy = false
            return
        }
        clearError()
        scope.launch {
            try {
                val err = when (transport) {
                    is ActiveTransport.Relay -> transport.handle.sendSteeringCancel(sessionKey, null).exceptionOrNull()
                    is ActiveTransport.Direct -> client.cancelSteering(cfg, transport.host, sessionKey, null).exceptionOrNull()
                    null -> {
                        val h = lock.withLock { activeHost ?: cfg.hosts.firstOrNull() }
                        if (h != null) client.cancelSteering(cfg, h, sessionKey, null).exceptionOrNull()
                        else HostUnreachableException()
                    }
                }
                if (err != null) {
                    if (err is DeviceRevokedException) handleRevoked(cfg.hostId)
                    else setActionError(hostProblemText(err, HostAction.CLEAR_NOTES)) {
                        cancelSteering(sessionKey)
                    }
                }
            } finally {
                isControlBusy = false
            }
        }
    }

    fun requestSafeBrake(sessionKey: String) {
        requestSafeBrake(sessionKey, null)
    }

    fun requestSafeBrake(sessionKey: String, reason: String?) {
        if (_isDemoMode.value) {
            mutateDemoSessions { map ->
                map[sessionKey]?.let { map[sessionKey] = it.copy(brakePending = true) }
            }
            return
        }
        val (cfg, transport) = lock.withLock {
            if (isControlBusy) return@withLock null
            isControlBusy = true
            _pairedHost.value to activeTransport
        } ?: return
        if (cfg == null) {
            isControlBusy = false
            return
        }
        clearError()
        scope.launch {
            try {
                val err = when (transport) {
                    is ActiveTransport.Relay -> transport.handle.sendSteeringBrake(sessionKey, reason).exceptionOrNull()
                    is ActiveTransport.Direct -> client.requestSafeBrake(cfg, transport.host, sessionKey, reason).exceptionOrNull()
                    null -> {
                        val h = lock.withLock { activeHost ?: cfg.hosts.firstOrNull() }
                        if (h != null) client.requestSafeBrake(cfg, h, sessionKey, reason).exceptionOrNull()
                        else HostUnreachableException()
                    }
                }
                if (err != null) {
                    if (err is DeviceRevokedException) handleRevoked(cfg.hostId)
                    else setActionError(hostProblemText(err, HostAction.PAUSE)) {
                        requestSafeBrake(sessionKey, reason)
                    }
                }
            } finally {
                isControlBusy = false
            }
        }
    }

    fun markAppBackgrounded() {
        lock.withLock {
            lastBackgroundedAtMs = Clock.System.now().toEpochMilliseconds()
        }
    }

    fun checkCatchUpDigestOnResume() {
        val nowMs = Clock.System.now().toEpochMilliseconds()
        val bgAt = lock.withLock {
            val prev = lastBackgroundedAtMs
            lastBackgroundedAtMs = null
            prev
        } ?: return
        if (nowMs - bgAt < 15 * 60 * 1000L) return
        lock.withLock { pendingCatchUpSinceMs = bgAt }
        // Try immediately if live data already arrived, but keep `pendingCatchUpSinceMs` armed
        // until the post-resume fresh snapshot arrives (or LAN `/v1/digest` responds).
        tryResolvePendingCatchUpDigest(nowMs, isFreshSnapshot = false)
        val (cfg, transport) = lock.withLock { _pairedHost.value to activeTransport }
        if (cfg != null && transport is ActiveTransport.Direct) {
            scope.launch {
                val res = client.fetchCatchUpDigest(cfg, transport.host, bgAt)
                res.getOrNull()?.let { remoteDigest ->
                    val stillPending = lock.withLock {
                        val armed = pendingCatchUpSinceMs == bgAt
                        if (armed) pendingCatchUpSinceMs = null
                        armed
                    }
                    if (stillPending && remoteDigest.hasNoteworthyActivity) {
                        _catchUpDigest.value = remoteDigest
                    }
                }
            }
        }
    }

    private fun tryResolvePendingCatchUpDigest(nowMs: Long, isFreshSnapshot: Boolean) {
        val sinceMs = lock.withLock { pendingCatchUpSinceMs } ?: return
        val mission = store.missionState.value
        if (!mission.isInitialLoaded) return
        val digest = CatchUpDigest.synthesize(mission.sessions.values, sinceMs, nowMs)
        if (digest.hasNoteworthyActivity) {
            lock.withLock { pendingCatchUpSinceMs = null }
            _catchUpDigest.value = digest
        } else if (isFreshSnapshot) {
            // Fresh post-resume snapshot arrived with nothing noteworthy; clear armed check.
            lock.withLock { pendingCatchUpSinceMs = null }
        }
    }

    fun dismissCatchUpDigest() {
        lock.withLock { pendingCatchUpSinceMs = null }
        _catchUpDigest.value = null
    }

    fun clearInboxNotice() {
        _inboxNotice.value = null
    }

    fun reportActionError(message: String) {
        if (message.isNotBlank()) {
            setActionError(message, retryAction = null)
        }
    }

    /**
     * Phase 6 "AirDrop to Agent": uploads a PNG/JPEG/WebP screenshot to Mac `~/.herdall/inbox/`
     * over LAN TLS (single POST) or E2EE Relay (pipelined chunks at <= 14 KiB raw so every
     * double-base64url encrypted C2H WebSocket frame stays safely under the Relay's 32 KiB cap
     * while surviving high-RTT 5G links).
     */
    fun uploadInboxImage(sessionKey: String, imageBytes: ByteArray, caption: String?) {
        if (imageBytes.isEmpty()) return
        if (imageBytes.size > MAX_MOBILE_INBOX_BYTES) {
            setActionError(HerdallSharedStrings.errScreenshotTooLarge(), retryAction = null)
            return
        }
        if (_isDemoMode.value) {
            _inboxNotice.value = HerdallSharedStrings.noticeScreenshotSent(demo = true)
            return
        }
        val cfg = lock.withLock { _pairedHost.value }
        if (cfg == null) {
            setActionError(HerdallSharedStrings.errNotConnected())
            return
        }
        val cleanCaption = caption?.trim()?.take(MAX_INBOX_CAPTION_CHARS)?.takeIf { it.isNotEmpty() }
        clearError()
        _inboxNotice.value = null
        scope.launch {
            // One after the other. A second picture waits; dropping it would lose the drawing.
            inboxUploadMutex.withLock {
                _inboxBusy.value = true
                try {
                    // Cold-start safeguard: if the stream loop is actively connecting (LAN probe -> Relay),
                    // await transport establishment instead of prematurely failing against a LAN-only host.
                    val transport = lock.withLock { activeTransport } ?: awaitTransportIfConnecting()
                    if (lock.withLock { _activeHostId.value } != cfg.hostId) {
                        // Another computer was picked while this waited: the picture is not for it.
                        setActionError(HerdallSharedStrings.errOtherComputerPicked())
                        return@withLock
                    }
                    val err: Throwable? = when (transport) {
                        is ActiveTransport.Relay -> {
                            val chunks = chunkRawBytes(imageBytes, RELAY_INBOX_RAW_CHUNK_BYTES)
                            val seqNum = lock.withLock {
                                relayTransferCounter += 1L
                                relayTransferCounter
                            }
                            val transferId = "img-${Clock.System.now().toEpochMilliseconds()}-$seqNum"
                            uploadRelayChunksPipelined(
                                chunks = chunks,
                                caption = cleanCaption,
                                maxInFlight = RELAY_INBOX_PIPELINE_WINDOW,
                            ) { idx, total, dataB64, chunkCaption ->
                                transport.handle.sendInboxChunk(
                                    transferId = transferId,
                                    sessionKey = sessionKey,
                                    chunkIndex = idx,
                                    totalChunks = total,
                                    dataB64 = dataB64,
                                    caption = chunkCaption,
                                )
                            }
                        }
                        is ActiveTransport.Direct -> {
                            val b64 = Base64Url.encode(imageBytes)
                            client.uploadInboxImage(cfg, transport.host, sessionKey, b64, cleanCaption).exceptionOrNull()
                        }
                        null -> {
                            if (_connectionState.value is ConnectionState.HostOffline) {
                                HostUnreachableException()
                            } else {
                                val h = lock.withLock { activeHost ?: cfg.hosts.firstOrNull() }
                                if (h != null) {
                                    val b64 = Base64Url.encode(imageBytes)
                                    client.uploadInboxImage(cfg, h, sessionKey, b64, cleanCaption).exceptionOrNull()
                                } else {
                                    HostUnreachableException()
                                }
                            }
                        }
                    }
                    if (err != null) {
                        reportUndelivered(cfg, err, hostProblemText(err, HostAction.SCREENSHOT)) {
                            uploadInboxImage(sessionKey, imageBytes, cleanCaption)
                        }
                    } else {
                        _inboxNotice.value = HerdallSharedStrings.noticeScreenshotSent(demo = false)
                    }
                } finally {
                    _inboxBusy.value = false
                }
            }
        }
    }

    private suspend fun awaitTransportIfConnecting(): ActiveTransport? {
        val (current, connecting) = lock.withLock {
            activeTransport to (streamJob?.isActive == true)
        }
        if (current != null || !connecting) return current
        withTimeoutOrNull(COLD_START_TRANSPORT_WAIT_MS) {
            _connectionState.first { state ->
                state !is ConnectionState.Connecting && state !is ConnectionState.Reconnecting
            }
        }
        return lock.withLock { activeTransport }
    }

    /** Convenience bridge for iOS Swift (accepts base64-encoded image string directly). */
    fun uploadInboxImageBase64(sessionKey: String, dataB64: String, caption: String?) {
        val raw = Base64Url.decode(dataB64.replace('+', '-').replace('/', '_').trimEnd('='))
        if (raw == null || raw.isEmpty()) {
            setActionError(HerdallSharedStrings.errDecodeImage(), retryAction = null)
            return
        }
        uploadInboxImage(sessionKey, raw, caption)
    }

    private fun planLaunchedNotice(sessionKey: String, targetAgent: AgentKind): String {
        val handoff = _handoffState.value?.takeIf { it.sessionKey == sessionKey }
        return HerdallSharedStrings.planLaunched(handoff?.nameInSentence(targetAgent) ?: targetAgent.plainName)
    }

    /** Phase 6 Baton Pass 2.0 Stage 2: Launch a Tier-1 CLI backup agent in strictly Read-Only Plan Mode. */
    fun launchRemotePlanHandoff(sessionKey: String, targetAgent: AgentKind) {
        if (_isDemoMode.value) {
            _handoffError.value = null
            _inboxNotice.value = planLaunchedNotice(sessionKey, targetAgent)
            return
        }
        val (cfg, transport) = lock.withLock {
            if (_handoffBusy.value) return@withLock null
            _handoffBusy.value = true
            _pairedHost.value to activeTransport
        } ?: return
        if (cfg == null) {
            _handoffBusy.value = false
            return
        }
        _handoffError.value = null
        scope.launch {
            try {
                val err = when (transport) {
                    is ActiveTransport.Relay ->
                        transport.handle.sendHandoffLaunch(sessionKey, targetAgent).exceptionOrNull()
                    is ActiveTransport.Direct ->
                        client.launchPlanModeHandoff(cfg, transport.host, sessionKey, targetAgent).exceptionOrNull()
                    null -> {
                        val h = lock.withLock { activeHost ?: cfg.hosts.firstOrNull() }
                        if (h != null) client.launchPlanModeHandoff(cfg, h, sessionKey, targetAgent).exceptionOrNull()
                        else HostUnreachableException()
                    }
                }
                if (err != null) {
                    if (err is DeviceRevokedException) handleRevoked(cfg.hostId)
                    else _handoffError.value = hostProblemText(err, HostAction.PLAN)
                } else {
                    _inboxNotice.value = planLaunchedNotice(sessionKey, targetAgent)
                }
            } finally {
                _handoffBusy.value = false
            }
        }
    }

    /**
     * The next request for a finished session. The computer puts it into the open session, or starts a
     * new run if that is closed. False when nothing was sent, as for [enqueueSteering].
     */
    fun replyIdleSession(sessionKey: String, text: String): Boolean {
        val clean = text.trim()
        if (clean.isEmpty()) return false
        val known = missionState.value.sessions[sessionKey] ?: _historyState.value.session(sessionKey)
        val agentName = known?.plainAgentName ?: HerdallSharedStrings.genericAgentName()
        if (_isDemoMode.value) {
            _messageDelivered.value = true
            _actionError.value = null
            mutateDemoSessions { map ->
                known?.let { map[sessionKey] = DemoMissionData.afterReply(it, clean, DemoMissionData.nowMs()) }
            }
            _inboxNotice.value = HerdallSharedStrings.replyResumedNotice(agentName, demo = true)
            return true
        }
        val (cfg, transport) = startMessage() ?: return false
        if (cfg == null) {
            setActionError(HerdallSharedStrings.errNotConnected())
            _steeringBusy.value = false
            return true
        }
        clearError()
        scope.launch {
            try {
                val err = when (transport) {
                    is ActiveTransport.Relay ->
                        transport.handle.sendSessionReply(sessionKey, clean).exceptionOrNull()
                    is ActiveTransport.Direct ->
                        client.replyIdleSession(cfg, transport.host, sessionKey, clean).exceptionOrNull()
                    null -> {
                        val h = lock.withLock { activeHost ?: cfg.hosts.firstOrNull() }
                        if (h != null) client.replyIdleSession(cfg, h, sessionKey, clean).exceptionOrNull()
                        else HostUnreachableException()
                    }
                }
                if (err != null) {
                    // No retry, as for notes: a reply starts a turn, so twice would run it twice.
                    reportUndelivered(cfg, err, hostProblemText(err, HostAction.REPLY))
                } else {
                    _messageDelivered.value = true
                    _inboxNotice.value = HerdallSharedStrings.replyResumedNotice(agentName)
                }
            } finally {
                _steeringBusy.value = false
            }
        }
        return true
    }

    companion object {
        const val MAX_MOBILE_INBOX_BYTES = 2 * 1024 * 1024
        const val MAX_INBOX_CAPTION_CHARS = 500
        const val RELAY_INBOX_RAW_CHUNK_BYTES = 14 * 1024
        const val RELAY_INBOX_PIPELINE_WINDOW = 4
        private const val DEMO_NEXT_STEP_MS = 6_000L

        fun chunkRawBytes(bytes: ByteArray, maxChunkSize: Int = RELAY_INBOX_RAW_CHUNK_BYTES): List<ByteArray> {
            if (bytes.isEmpty()) return emptyList()
            val out = mutableListOf<ByteArray>()
            var offset = 0
            while (offset < bytes.size) {
                val end = (offset + maxChunkSize).coerceAtMost(bytes.size)
                out.add(bytes.copyOfRange(offset, end))
                offset = end
            }
            return out
        }

        /**
         * Pipelines up to [maxInFlight] Relay inbox chunks concurrently (bounded well inside
         * `RelayStreamClient`'s 64-frame send queue) and aborts sibling workers immediately on first error.
         */
        internal suspend fun uploadRelayChunksPipelined(
            chunks: List<ByteArray>,
            caption: String?,
            maxInFlight: Int = RELAY_INBOX_PIPELINE_WINDOW,
            sendChunk: suspend (chunkIndex: Int, totalChunks: Int, dataB64: String, chunkCaption: String?) -> Result<Unit>,
        ): Throwable? {
            if (chunks.isEmpty()) return null
            val gateMutex = Mutex()
            var nextIdx = 0
            var firstError: Throwable? = null
            try {
                coroutineScope {
                    val workerCount = min(maxInFlight.coerceAtLeast(1), chunks.size)
                    repeat(workerCount) {
                        launch {
                            while (true) {
                                val idx = gateMutex.withLock {
                                    if (firstError != null || nextIdx >= chunks.size) -1
                                    else nextIdx++
                                }
                                if (idx < 0) break
                                val b64 = Base64Url.encode(chunks[idx])
                                val res = sendChunk(
                                    idx,
                                    chunks.size,
                                    b64,
                                    if (idx == 0) caption else null,
                                )
                                val err = res.exceptionOrNull()
                                if (err != null) {
                                    gateMutex.withLock {
                                        if (firstError == null) firstError = err
                                    }
                                    throw RelayChunkAbortException()
                                }
                            }
                        }
                    }
                }
            } catch (_: RelayChunkAbortException) {
                // Expected abort cancelling sibling workers promptly on first chunk failure.
            }
            return firstError
        }
    }

    fun decideGate(gateId: String, payloadDigest: String, decision: GateDecision) {
        decideGate(gateId, payloadDigest, decision, null, null, false)
    }

    fun decideGate(gateId: String, payloadDigest: String, decision: GateDecision, reason: String?) {
        decideGate(gateId, payloadDigest, decision, reason, null, false)
    }

    fun decideGate(
        gateId: String,
        payloadDigest: String,
        decision: GateDecision,
        reason: String?,
        answers: Map<String, String>?,
        rememberForSession: Boolean,
    ) {
        val cleanReason = reason?.trim()?.takeIf { it.isNotEmpty() }
        val cleanAnswers = answers?.filterValues { it.isNotBlank() }?.takeIf { it.isNotEmpty() }
        if (_isDemoMode.value) {
            val key = missionState.value.sessions.values
                .firstOrNull { it.waiting?.gate?.gateId == gateId }?.sessionKey ?: return
            mutateDemoSessions { map ->
                map[key]?.let {
                    map[key] = DemoMissionData.afterDecision(
                        session = it,
                        decision = decision,
                        hasReason = cleanReason != null,
                        rememberForSession = rememberForSession,
                        now = DemoMissionData.nowMs(),
                    )
                }
            }
            if (decision == GateDecision.ALLOW) {
                when (gateId) {
                    DemoMissionData.LOGIN_EDIT_GATE_ID -> continueDemoSession(key, DemoMissionData::askForPush)
                    DemoMissionData.LOGIN_PUSH_GATE_ID -> continueDemoSession(key, DemoMissionData::afterPush)
                }
            }
            lock.withLock { _deliveredGateIds.value = _deliveredGateIds.value + gateId }
            return
        }
        val (cfg, transport) = lock.withLock {
            if (gateId in _gateBusyIds.value) return@withLock null
            _gateBusyIds.value = _gateBusyIds.value + gateId
            _deliveredGateIds.value = _deliveredGateIds.value - gateId
            _pairedHost.value to activeTransport
        } ?: return
        if (cfg == null) {
            lock.withLock { _gateBusyIds.value = _gateBusyIds.value - gateId }
            setActionError(HerdallSharedStrings.errNotConnected())
            return
        }
        clearError()
        scope.launch {
            try {
                val err = when (transport) {
                    is ActiveTransport.Relay ->
                        transport.handle.sendGateDecision(
                            gateId = gateId,
                            payloadDigest = payloadDigest,
                            decision = decision,
                            reason = cleanReason,
                            answers = cleanAnswers,
                            rememberForSession = rememberForSession,
                        ).exceptionOrNull()
                    is ActiveTransport.Direct ->
                        client.decideGate(
                            config = cfg,
                            host = transport.host,
                            gateId = gateId,
                            payloadDigest = payloadDigest,
                            decision = decision,
                            reason = cleanReason,
                            answers = cleanAnswers,
                            rememberForSession = rememberForSession,
                        ).exceptionOrNull()
                    null -> {
                        val h = lock.withLock { activeHost ?: cfg.hosts.firstOrNull() }
                        if (h != null) {
                            client.decideGate(
                                config = cfg,
                                host = h,
                                gateId = gateId,
                                payloadDigest = payloadDigest,
                                decision = decision,
                                reason = cleanReason,
                                answers = cleanAnswers,
                                rememberForSession = rememberForSession,
                            ).exceptionOrNull()
                        } else {
                            HostUnreachableException()
                        }
                    }
                }
                if (err == null) {
                    lock.withLock { _deliveredGateIds.value = _deliveredGateIds.value + gateId }
                } else {
                    // SECURITY: Never auto-replay a gate decision (especially Allow); Retry
                    // reconnects and refreshes live gate state so the user decides explicitly.
                    reportUndelivered(cfg, err, hostProblemText(err, HostAction.ANSWER)) {
                        retryNow()
                    }
                }
            } finally {
                lock.withLock { _gateBusyIds.value = _gateBusyIds.value - gateId }
            }
        }
    }

    /**
     * "More time" on a lease-capable gate: asks the daemon to move the deadline by one step (capped
     * at `maxExpiresAtMs`) and applies the returned deadline locally. Stays in-app only; it is never
     * offered from the lock screen or notifications.
     */
    fun extendGate(gateId: String, payloadDigest: String) {
        if (gateId.isBlank() || payloadDigest.isBlank()) return
        if (_isDemoMode.value) {
            val now = DemoMissionData.nowMs()
            mutateDemoSessions { map ->
                for ((k, sess) in map.entries.toList()) {
                    val waiting = sess.waiting ?: continue
                    val gate = waiting.gate ?: continue
                    val cap = gate.maxExpiresAtMs ?: continue
                    if (gate.gateId != gateId || !gate.isExtendable) continue
                    val next = (maxOf(gate.expiresAtMs, now) + GATE_EXTEND_STEP_MS).coerceAtMost(cap)
                    map[k] = sess.copy(waiting = waiting.copy(gate = gate.copy(expiresAtMs = next)))
                }
            }
            return
        }
        val (cfg, transport) = lock.withLock {
            if (gateId in _gateExtendBusyIds.value) return@withLock null
            _gateExtendBusyIds.value = _gateExtendBusyIds.value + gateId
            _pairedHost.value to activeTransport
        } ?: return
        if (cfg == null) {
            lock.withLock { _gateExtendBusyIds.value = _gateExtendBusyIds.value - gateId }
            return
        }
        clearError()
        scope.launch {
            try {
                val result = when (transport) {
                    is ActiveTransport.Relay -> transport.handle.sendGateExtend(gateId, payloadDigest)
                    is ActiveTransport.Direct -> client.extendGate(cfg, transport.host, gateId, payloadDigest)
                    null -> {
                        val h = lock.withLock { activeHost ?: cfg.hosts.firstOrNull() }
                        if (h != null) {
                            client.extendGate(cfg, h, gateId, payloadDigest)
                        } else {
                            Result.failure(HostUnreachableException())
                        }
                    }
                }
                result.fold(
                    onSuccess = { resp ->
                        if (resp.expiresAtMs > 0L) {
                            store.applyGateExpiry(gateId, resp.expiresAtMs, resp.maxExpiresAtMs)
                        }
                    },
                    onFailure = { err ->
                        if (err is DeviceRevokedException) {
                            handleRevoked(cfg.hostId)
                        } else {
                            setActionError(hostProblemText(err, HostAction.MORE_TIME)) {
                                extendGate(gateId, payloadDigest)
                            }
                        }
                    },
                )
            } finally {
                lock.withLock { _gateExtendBusyIds.value = _gateExtendBusyIds.value - gateId }
            }
        }
    }

    /**
     * Revokes one active RAM-only low-risk session allow rule (`pattern != null`) or clears all
     * rules for [sessionKey] (`pattern == null`). Guarded by the device's remote-approval permission.
     */
    fun revokeSessionRule(sessionKey: String, pattern: String? = null) {
        if (sessionKey.isBlank()) return
        val busyKey = if (pattern.isNullOrBlank()) "$sessionKey:*" else "$sessionKey:$pattern"
        if (_isDemoMode.value) {
            mutateDemoSessions { map ->
                val sess = map[sessionKey] ?: return@mutateDemoSessions
                val nextRules = if (pattern.isNullOrBlank()) {
                    emptyList()
                } else {
                    sess.activeAllowRules.filterNot { it.pattern == pattern }
                }
                map[sessionKey] = sess.copy(activeAllowRules = nextRules)
            }
            return
        }
        val (cfg, transport) = lock.withLock {
            if (busyKey in _ruleRevokeBusyKeys.value) return@withLock null
            _ruleRevokeBusyKeys.value = _ruleRevokeBusyKeys.value + busyKey
            _pairedHost.value to activeTransport
        } ?: return
        if (cfg == null) {
            lock.withLock { _ruleRevokeBusyKeys.value = _ruleRevokeBusyKeys.value - busyKey }
            return
        }
        clearError()
        scope.launch {
            try {
                val result = when (transport) {
                    is ActiveTransport.Relay -> transport.handle.sendGateRuleRevoke(sessionKey, pattern)
                    is ActiveTransport.Direct -> client.revokeSessionRule(cfg, transport.host, sessionKey, pattern)
                    null -> {
                        val h = lock.withLock { activeHost ?: cfg.hosts.firstOrNull() }
                        if (h != null) {
                            client.revokeSessionRule(cfg, h, sessionKey, pattern)
                        } else {
                            Result.failure(HostUnreachableException())
                        }
                    }
                }
                result.onFailure { err ->
                    if (err is DeviceRevokedException) {
                        handleRevoked(cfg.hostId)
                    } else {
                        setActionError(hostProblemText(err, HostAction.REVOKE_RULE)) {
                            revokeSessionRule(sessionKey, pattern)
                        }
                    }
                }
            } finally {
                lock.withLock { _ruleRevokeBusyKeys.value = _ruleRevokeBusyKeys.value - busyKey }
            }
        }
    }

    init {
        scope.launch {
            store.missionState.collect { mission -> _historyState.update { it.following(mission.sessions) } }
        }
    }

    /** Loads the newest page of the history again; what is on screen stays until it is here. */
    fun loadHistory() = requestHistory(older = false)

    fun loadOlderHistory() = requestHistory(older = true)

    /** Repeats the request that failed. */
    fun retryHistory() = requestHistory(older = _historyState.value.failedOlder)

    private fun requestHistory(older: Boolean) {
        if (_isDemoMode.value) {
            if (!_historyState.value.isLoaded) {
                _historyState.value = HistoryState(sessions = DemoMissionData.history(), isLoaded = true)
            }
            return
        }
        val before = _historyState.value
        if (older && (before.isBusy || !before.hasMore)) return
        val (request, target) = lock.withLock {
            ++historyRequest to (_pairedHost.value to activeTransport)
        }
        val (cfg, transport) = target
        if (cfg == null) return
        _historyState.update { it.copy(isBusy = true, error = null) }
        val beforeMs = if (older) before.sessions.lastOrNull()?.lastEventAtMs else null
        scope.launch {
            val res = when (transport) {
                is ActiveTransport.Relay -> transport.handle.fetchHistory(beforeMs)
                is ActiveTransport.Direct -> client.fetchHistory(cfg, transport.host, beforeMs)
                null -> {
                    val h = lock.withLock { activeHost ?: cfg.hosts.firstOrNull() }
                    if (h != null) client.fetchHistory(cfg, h, beforeMs) else Result.failure(HostUnreachableException())
                }
            }
            lock.withLock {
                if (request != historyRequest) return@withLock
                res.onSuccess { page ->
                    _historyState.update { it.withPage(page, older) }
                }.onFailure { err ->
                    val text = hostProblemText(err, HostAction.HISTORY)
                    _historyState.update { it.copy(isBusy = false, error = text, failedOlder = older) }
                    if (err is DeviceRevokedException) handleRevoked(cfg.hostId)
                }
            }
        }
    }

    private fun clearHistory() = lock.withLock {
        historyRequest++
        _historyState.value = HistoryState()
    }

    fun clearHandoff() = lock.withLock {
        handoffRequest++
        _handoffState.value = null
        _handoffError.value = null
        _handoffBusy.value = false
    }

    /**
     * Fetches a read-only preview (diff or content) of a file touched by [sessionKey].
     * Always returns a structured [FilePreviewResponse] so mobile UI never crashes on errors.
     */
    suspend fun fetchFilePreview(
        sessionKey: String,
        path: String,
        mode: String = "auto",
    ): FilePreviewResponse =
        if (_isDemoMode.value) DemoMissionData.previewFor(path, mode)
        else fetchPreviewPart(sessionKey, FilePreviewRequest(path = path, mode = mode))

    /**
     * As [fetchFilePreview], but a PNG, JPEG, GIF or WebP comes as a whole image. Computers from before
     * images still answer `binary_file`.
     */
    suspend fun fetchFilePreviewWithImage(
        sessionKey: String,
        path: String,
        mode: String = "auto",
    ): FilePreviewResult {
        if (_isDemoMode.value) {
            return DemoMissionData.imagePreviewFor(path) ?: FilePreviewResult(DemoMissionData.previewFor(path, mode))
        }
        val hostId = _activeHostId.value
        return loadPreview { offset, tag ->
            // The rest of an image never comes from another computer that was picked meanwhile.
            if (_activeHostId.value != hostId) FilePreviewResponse(path = path, errorCode = "offline")
            else fetchPreviewPart(sessionKey, FilePreviewRequest(path, mode, acceptImages = true, offset, tag))
        }
    }

    private suspend fun fetchPreviewPart(sessionKey: String, request: FilePreviewRequest): FilePreviewResponse {
        val path = request.path
        val displayName = path.substringAfterLast('/')
        val fileClass = classifyTouchedPath(path).fileClass.wireName
        if (_hostCapabilities.value.filePreviewMode.isNullOrBlank()) {
            return FilePreviewResponse(
                ok = false,
                path = path,
                displayName = displayName,
                fileClass = fileClass,
                errorCode = "unsupported_daemon",
                errorMessage = "Update Herdall on your Mac to preview files.",
            )
        }
        val (cfg, transport, connState) = lock.withLock {
            Triple(_pairedHost.value, activeTransport, _connectionState.value)
        }
        if (cfg == null || transport == null || connState is ConnectionState.HostOffline || connState is ConnectionState.Revoked) {
            return FilePreviewResponse(
                ok = false,
                path = path,
                displayName = displayName,
                fileClass = fileClass,
                errorCode = "offline",
                errorMessage = "Mac host is offline. Reconnect to preview files.",
            )
        }
        return when (transport) {
            is ActiveTransport.Relay -> {
                val resp = try {
                    if (request.acceptImages) transport.handle.fetchFilePreviewPart(sessionKey, request)
                    else transport.handle.fetchFilePreview(sessionKey, path, request.mode)
                } catch (ce: CancellationException) {
                    throw ce
                } catch (t: Throwable) {
                    FilePreviewResponse(
                        ok = false,
                        path = path,
                        displayName = displayName,
                        fileClass = fileClass,
                        errorCode = "offline",
                        errorMessage = t.message?.takeIf { it.isNotBlank() }
                            ?: "Mac host is offline. Reconnect to preview files.",
                    )
                }
                if (resp.errorCode == "device_revoked") {
                    handleRevoked(cfg.hostId)
                }
                resp
            }
            is ActiveTransport.Direct -> {
                val res =
                    if (request.acceptImages) client.fetchFilePreviewPart(cfg, transport.host, sessionKey, request)
                    else client.fetchFilePreview(cfg, transport.host, sessionKey, path, request.mode)
                res.fold(
                    onSuccess = { it },
                    onFailure = { err ->
                        when {
                            err is DeviceRevokedException -> {
                                handleRevoked(cfg.hostId)
                                FilePreviewResponse(
                                    ok = false,
                                    path = path,
                                    displayName = displayName,
                                    fileClass = fileClass,
                                    errorCode = "device_revoked",
                                    errorMessage = "This device has been revoked on your Mac.",
                                )
                            }
                            err.message?.contains("timed out", ignoreCase = true) == true ||
                                err.message?.contains("timeout", ignoreCase = true) == true -> {
                                FilePreviewResponse(
                                    ok = false,
                                    path = path,
                                    displayName = displayName,
                                    fileClass = fileClass,
                                    errorCode = "timeout",
                                    errorMessage = "Preview request timed out. Try again.",
                                )
                            }
                            else -> {
                                FilePreviewResponse(
                                    ok = false,
                                    path = path,
                                    displayName = displayName,
                                    fileClass = fileClass,
                                    errorCode = "offline",
                                    errorMessage = err.message?.takeIf { it.isNotBlank() }
                                        ?: "Mac host is offline. Reconnect to preview files.",
                                )
                            }
                        }
                    },
                )
            }
        }
    }

    /** Loads the brief for [targetAgent], or for the agent the computer suggests. The last call wins. */
    fun requestHandoff(sessionKey: String? = null, targetAgent: AgentKind? = null) {
        val request = lock.withLock { ++handoffRequest }
        if (_isDemoMode.value) {
            val mission = store.missionState.value
            val sess = if (sessionKey == null) mission.stageSessions.firstOrNull()
            else mission.sessions[sessionKey] ?: _historyState.value.session(sessionKey)
            if (sess == null) {
                _handoffError.value = HerdallSharedStrings.hostProblem(HostProblem.SESSION_GONE, HostAction.BRIEF)
                return
            }
            val src = if (sess.agent == AgentKind.CUSTOM) AgentKind.CLAUDE else sess.agent
            val limits = mission.limitSummaries(DemoMissionData.nowMs())
            fun candidate(agent: AgentKind): HandoffCandidate {
                val limit = limits.firstOrNull { it.agent == agent }
                return HandoffCandidate(
                    agent = agent,
                    displayName = agent.displayName,
                    bindingWindowLabel = limit?.headline?.label,
                    bindingRemainingPct = limit?.percentLeft,
                    exhausted = limit?.percentLeft == 0,
                )
            }
            // Most left first; an agent without limit data comes last.
            val others = listOf(AgentKind.CODEX, AgentKind.CLAUDE, AgentKind.GEMINI)
                .filter { it != src }
                .map { candidate(it) }
                .sortedByDescending { it.bindingRemainingPct ?: -1 }
            // Like the daemon: the same agent in a fresh session comes first when the session itself is
            // the problem, else last, and never when its limit is used up.
            val sameAgent = listOfNotNull(
                candidate(src).takeIf { !it.exhausted && !sess.isQuotaLimitError && !sess.isCustomRun },
            )
            val needsFreshSession = when (sess.proactiveHandoffSignal(mission.quotas, DemoMissionData.nowMs())) {
                ProactiveHandoffSignal.FIX_LOOP,
                ProactiveHandoffSignal.TOOL_STALL,
                ProactiveHandoffSignal.CONTEXT_ROT,
                -> true
                else -> false
            }
            val candidates = if (needsFreshSession) sameAgent + others else others + sameAgent
            val chosen = targetAgent?.takeIf { it != AgentKind.CUSTOM }
                ?: candidates.firstOrNull()?.agent
                ?: AgentKind.CODEX
            val filesList = sess.filesTouched.ifEmpty { listOf("src/main.rs") }
                .joinToString("\n") { "- `$it`" }
            val brief = buildString {
                appendLine("# Task Handoff — ${sess.displayTitle}")
                appendLine()
                appendLine("- **From:** ${src.displayName} → **To:** ${chosen.displayName}${if (chosen == src) " (new session)" else ""}")
                sess.gitBranch?.takeIf { it.isNotBlank() }?.let { appendLine("- **Branch:** `$it`") }
                appendLine("- **Status:** ${sess.stageCaptionLine}")
                appendLine()
                appendLine("## Recently Touched Files")
                appendLine(filesList)
                appendLine()
                appendLine("## Next Step")
                appendLine("Verify `git status` and `git diff`, then continue from the current checkpoint.")
            }
            _handoffError.value = null
            _handoffBusy.value = false
            _handoffState.value = HandoffResponse(
                ok = true,
                sessionKey = sess.sessionKey,
                sourceAgent = src,
                sourceStillRunning = sess.status.isActive,
                recommendedTarget = chosen,
                briefMarkdown = brief,
                candidates = candidates,
                briefTarget = chosen,
            )
            return
        }

        val (cfg, transport) = lock.withLock { _pairedHost.value to activeTransport }
        if (cfg == null) {
            _handoffError.value = HerdallSharedStrings.errNotConnected()
            return
        }
        _handoffBusy.value = true
        _handoffError.value = null
        scope.launch {
            try {
                val res = when (transport) {
                    is ActiveTransport.Relay -> transport.handle.fetchHandoff(sessionKey, targetAgent)
                    is ActiveTransport.Direct -> client.fetchHandoff(cfg, transport.host, sessionKey, targetAgent)
                    null -> {
                        val h = lock.withLock { activeHost ?: cfg.hosts.firstOrNull() }
                        if (h != null) client.fetchHandoff(cfg, h, sessionKey, targetAgent)
                        else Result.failure(HostUnreachableException())
                    }
                }
                lock.withLock {
                    if (request == handoffRequest) {
                        res.onSuccess { resp ->
                            _handoffState.value = resp.copy(briefTarget = targetAgent ?: resp.recommendedTarget)
                            _handoffError.value = null
                        }.onFailure { err ->
                            if (err is DeviceRevokedException) {
                                handleRevoked(cfg.hostId)
                            } else {
                                _handoffError.value = hostProblemText(err, HostAction.BRIEF)
                            }
                        }
                    }
                }
            } finally {
                lock.withLock { if (request == handoffRequest) _handoffBusy.value = false }
            }
        }
    }

    fun dismissAllErrors() {
        val keys = missionState.value.dismissibleErrorSessions.map { it.sessionKey }
        if (keys.isEmpty()) return
        if (_isDemoMode.value) {
            mutateDemoSessions { map -> keys.forEach { map.remove(it) } }
            return
        }
        val (cfg, transport) = lock.withLock {
            _pairedHost.value to activeTransport
        }
        if (cfg == null) return
        scope.launch {
            for (sessionKey in keys) {
                val err = when (transport) {
                    is ActiveTransport.Relay ->
                        transport.handle.sendAction(MISSION_CONTROL_SURFACE_ID, "dismiss_ended", sessionKey)
                            .exceptionOrNull()
                    is ActiveTransport.Direct ->
                        client.sendAction(cfg, transport.host, MISSION_CONTROL_SURFACE_ID, "dismiss_ended", sessionKey)
                            .exceptionOrNull()
                    null -> {
                        val h = lock.withLock { activeHost ?: cfg.hosts.firstOrNull() }
                        if (h != null) {
                            client.sendAction(cfg, h, MISSION_CONTROL_SURFACE_ID, "dismiss_ended", sessionKey)
                                .exceptionOrNull()
                        } else {
                            HostUnreachableException()
                        }
                    }
                }
                if (err != null) {
                    if (err is DeviceRevokedException) {
                        handleRevoked(cfg.hostId)
                        return@launch
                    } else {
                        setActionError(hostProblemText(err, HostAction.CLEAR_ERROR, cfg.isCloud)) {
                            dismissAllErrors()
                        }
                    }
                }
            }
        }
    }

    /** Lets a working demo session take its next step after a moment, unless something else happened. */
    private fun continueDemoSession(
        sessionKey: String,
        next: (dev.herdall.shared.model.SessionSnapshot, Long) -> dev.herdall.shared.model.SessionSnapshot,
    ) {
        scope.launch {
            delay(DEMO_NEXT_STEP_MS)
            lock.withLock {
                if (!_isDemoMode.value) return@withLock
                val current = missionState.value.sessions[sessionKey] ?: return@withLock
                if (current.status != SessionStatus.RUNNING) return@withLock
                mutateDemoSessions { map -> map[sessionKey] = next(current, DemoMissionData.nowMs()) }
            }
        }
    }

    private fun mutateDemoSessions(
        transform: (MutableMap<String, dev.herdall.shared.model.SessionSnapshot>) -> Unit,
    ) = lock.withLock {
        val nextMap = missionState.value.sessions.toMutableMap()
        transform(nextMap)
        val rebuilt = DemoMissionData.rebuildState(nextMap, missionState.value.quotas, missionState.value.flightLog)
        store.setDirectMissionState(rebuilt)
        val openKey = detailState.value?.session?.sessionKey
        if (openKey != null) {
            store.setDirectDetailState(nextMap[openKey]?.let { DemoMissionData.buildDetailState(it) })
        }
    }

    fun registerPushTokens(
        apnsEnv: String,
        alertToken: String? = null,
        liveActivityToken: String? = null,
        liveActivityStartedAtMs: Long? = null,
        pushToStartToken: String? = null,
        clearLiveActivityToken: Boolean = false,
    ) {
        val normAlert = alertToken?.trim()?.lowercase()?.takeIf { it.isNotEmpty() }
        val normLa = liveActivityToken?.trim()?.lowercase()?.takeIf { it.isNotEmpty() }
        val normPts = pushToStartToken?.trim()?.lowercase()?.takeIf { it.isNotEmpty() }
        val (cfg, transport, alertChanged) = lock.withLock {
            val prev = cachedPushTokens
            val next = PushTokensRequest(
                apnsEnv = apnsEnv.ifBlank { prev?.apnsEnv ?: "sandbox" },
                alertToken = normAlert ?: prev?.alertToken,
                liveActivityToken = if (clearLiveActivityToken) null else (normLa ?: prev?.liveActivityToken),
                liveActivityStartedAtMs = if (clearLiveActivityToken) null else (
                    liveActivityStartedAtMs ?: prev?.liveActivityStartedAtMs
                ),
                pushToStartToken = normPts ?: prev?.pushToStartToken,
                clearLiveActivityToken = clearLiveActivityToken,
                fcmToken = prev?.fcmToken,
            )
            val changedAlert = normAlert != null && normAlert != prev?.alertToken
            cachedPushTokens = next.copy(clearLiveActivityToken = false)
            if (clearLiveActivityToken) {
                pendingClearLiveActivityToken = true
            } else if (normLa != null) {
                pendingClearLiveActivityToken = false
            }
            Triple(_pairedHost.value, activeTransport, changedAlert)
        }
        if (cfg != null && !_isDemoMode.value && transport != null) {
            flushCachedPushTokens(cfg, transport)
        }
        if (alertChanged && !_isDemoMode.value) {
            syncDormantHostsAlertTokensIfNeeded()
        }
    }

    fun updateAndroidPushToken(fcmToken: String) {
        val cleaned = fcmToken.trim()
        if (cleaned.length < 64) return
        val (cfg, transport, fcmChanged) = lock.withLock {
            val prev = cachedPushTokens
            val changed = prev?.fcmToken != cleaned
            cachedPushTokens = (prev ?: PushTokensRequest()).copy(fcmToken = cleaned)
            recomputeFcmSyncedLocked()
            Triple(_pairedHost.value, activeTransport, changed)
        }
        if (cfg != null && !_isDemoMode.value && transport != null) {
            flushCachedPushTokens(cfg, transport)
        }
        if (fcmChanged && !_isDemoMode.value) {
            syncDormantHostsAlertTokensIfNeeded()
        }
    }

    /**
     * Clears Live Activity & Push-to-Start ownership on a previously active host when switching
     * hosts, while preserving its alert/FCM push token so background alerts keep arriving.
     */
    private fun demoteDormantHostLiveActivity(oldHost: PairedHostConfig) {
        // A cloud board never had them.
        if (oldHost.isCloud) return
        val base = lock.withLock { cachedPushTokens } ?: return
        if (base.alertToken.isNullOrBlank() && base.fcmToken.isNullOrBlank() && base.pushToStartToken.isNullOrBlank()) {
            return
        }
        scope.launch {
            val demoteReq = PushTokensRequest(
                apnsEnv = base.apnsEnv,
                alertToken = base.alertToken,
                liveActivityToken = null,
                liveActivityStartedAtMs = null,
                pushToStartToken = null,
                clearLiveActivityToken = true,
                clearPushToStartToken = true,
                fcmToken = base.fcmToken,
            )
            val enriched = enrichWithCapabilityGrants(oldHost, demoteReq)
            val res = executeBackgroundRpc(
                cfg = oldHost,
                directCall = { host -> client.registerPushTokens(oldHost, host, enriched) },
                relayCall = { handle -> handle.sendPushTokens(enriched) },
            )
            if (res.isSuccess && !enriched.fcmToken.isNullOrBlank() && !enriched.fcmGrant.isNullOrBlank()) {
                lock.withLock {
                    val latest = _pairedHosts.value.firstOrNull { it.hostId == oldHost.hostId }
                    if (latest != null && latest.syncedFcmToken != enriched.fcmToken) {
                        upsertHostInFleetLocked(
                            latest.copy(syncedFcmToken = enriched.fcmToken),
                            makeActive = (latest.hostId == _activeHostId.value),
                        )
                    }
                }
            }
        }
    }

    /**
     * Refreshes alert/FCM tokens and 30-day capability grants on dormant paired hosts without
     * opening persistent streams or granting them iOS Live Activity ownership.
     */
    private fun syncDormantHostsAlertTokensIfNeeded() {
        scope.launch {
            dormantSyncMutex.withLock {
                val (dormantHosts, tokens) = lock.withLock {
                    if (_isDemoMode.value) return@withLock emptyList<PairedHostConfig>() to null
                    val activeId = _activeHostId.value
                    val base = cachedPushTokens
                    _pairedHosts.value.filter { it.hostId != activeId } to base
                }
                if (dormantHosts.isEmpty() || tokens == null) return@withLock
                val hasAlert = !tokens.alertToken.isNullOrBlank()
                val hasFcm = !tokens.fcmToken.isNullOrBlank()
                if (!hasAlert && !hasFcm) return@withLock

                val nowSec = Clock.System.now().epochSeconds
                val c = crypto
                for (host in dormantHosts) {
                    if (!needsDormantAlertSync(host, tokens, nowSec, c)) continue
                    val req = PushTokensRequest(
                        apnsEnv = tokens.apnsEnv,
                        alertToken = tokens.alertToken,
                        liveActivityToken = null,
                        liveActivityStartedAtMs = null,
                        pushToStartToken = null,
                        clearLiveActivityToken = hasAlert,
                        clearPushToStartToken = hasAlert,
                        fcmToken = tokens.fcmToken,
                    )
                    val enriched = enrichWithCapabilityGrants(host, req)
                    val res = executeBackgroundRpc(
                        cfg = host,
                        directCall = { h -> client.registerPushTokens(host, h, enriched) },
                        relayCall = { handle -> handle.sendPushTokens(enriched) },
                    )
                    if (res.isSuccess && host.canAlertWith(enriched)) {
                        lock.withLock {
                            val latest = _pairedHosts.value.firstOrNull { it.hostId == host.hostId }
                            if (latest != null && latest.syncedFcmToken != enriched.fcmToken) {
                                upsertHostInFleetLocked(
                                    latest.copy(syncedFcmToken = enriched.fcmToken),
                                    makeActive = (latest.hostId == _activeHostId.value),
                                )
                            }
                        }
                    }
                }
            }
        }
    }

    private fun needsDormantAlertSync(
        host: PairedHostConfig,
        tokens: PushTokensRequest,
        nowSec: Long,
        c: PlatformCrypto?,
    ): Boolean {
        host.cloud?.let { return cloudClient?.needsAlerts(it, tokens) == true }
        val fcmTok = tokens.fcmToken
        if (!fcmTok.isNullOrBlank() && host.syncedFcmToken != fcmTok) {
            return true
        }
        val roomId = host.roomId ?: return false
        if (!host.hasRelay || c == null) return false
        fun grantFresh(platform: String, env: String, kind: String, tok: String): Boolean {
            val th = Base64Url.encode(c.sha256(tok.encodeToByteArray()))
            val key = "$roomId:$platform:$env:$kind:$th"
            val grant = host.cachedPushGrants[key] ?: return false
            val exp = parseGrantExpSec(grant) ?: return false
            return exp - nowSec >= GRANT_REFRESH_WINDOW_SEC
        }
        if (!fcmTok.isNullOrBlank() && !grantFresh("android", "prod", "fcm", fcmTok)) {
            return true
        }
        val alertTok = tokens.alertToken
        if (!alertTok.isNullOrBlank()) {
            val shortEnv = if (tokens.apnsEnv.equals("production", ignoreCase = true)) "prod" else "sbx"
            if (!grantFresh("ios", shortEnv, "alert", alertTok)) {
                return true
            }
        }
        return false
    }

    /** A cloud board has no grants: the relay made a handle for the token instead. */
    private fun PairedHostConfig.canAlertWith(request: PushTokensRequest): Boolean =
        !request.fcmToken.isNullOrBlank() && (isCloud || !request.fcmGrant.isNullOrBlank())

    private fun recomputeFcmSyncedLocked() {
        val synced = _pairedHost.value?.syncedFcmToken?.takeIf { it.isNotBlank() }
        val cached = cachedPushTokens?.fcmToken?.takeIf { it.isNotBlank() }
        _fcmTokenSynced.value = synced != null && (cached == null || cached == synced)
    }

    private fun flushCachedPushTokens(
        @Suppress("UNUSED_PARAMETER") fallbackCfg: PairedHostConfig,
        @Suppress("UNUSED_PARAMETER") fallbackTransport: ActiveTransport,
    ) {
        scope.launch {
            pushFlushMutex.withLock {
                val (cfg, transport, snapshot) = lock.withLock {
                    val curCfg = _pairedHost.value ?: return@withLock null
                    val curTransport = activeTransport ?: return@withLock null
                    if (_isDemoMode.value || _connectionState.value is ConnectionState.Revoked) {
                        return@withLock null
                    }
                    val base = cachedPushTokens ?: return@withLock null
                    val hasAnyToken = base.alertToken != null ||
                        base.liveActivityToken != null ||
                        base.pushToStartToken != null ||
                        base.fcmToken != null ||
                        pendingClearLiveActivityToken
                    if (!hasAnyToken) return@withLock null
                    Triple(
                        curCfg,
                        curTransport,
                        base.copy(clearLiveActivityToken = pendingClearLiveActivityToken),
                    )
                } ?: return@withLock

                val enriched = enrichWithCapabilityGrants(cfg, snapshot)
                val result = when (transport) {
                    is ActiveTransport.Relay -> transport.handle.sendPushTokens(enriched)
                    is ActiveTransport.Direct -> client.registerPushTokens(cfg, transport.host, enriched)
                }
                result.onSuccess {
                    lock.withLock {
                        if (snapshot.clearLiveActivityToken && cachedPushTokens?.liveActivityToken == null) {
                            pendingClearLiveActivityToken = false
                        }
                        if (cfg.canAlertWith(enriched)) {
                            val cur = _pairedHosts.value.firstOrNull { it.hostId == cfg.hostId }
                            if (cur != null && cur.deviceId == cfg.deviceId && cur.syncedFcmToken != enriched.fcmToken) {
                                upsertHostInFleetLocked(
                                    cur.copy(syncedFcmToken = enriched.fcmToken),
                                    makeActive = (cur.hostId == _activeHostId.value),
                                )
                            }
                        }
                        recomputeFcmSyncedLocked()
                    }
                }.onFailure { err ->
                    if (err is DeviceRevokedException) {
                        handleRevoked(cfg.hostId)
                    }
                }
            }
        }
    }

    /**
     * Attaches persisted 30-day HMAC push grants (refreshing via `/v1/push/capability` only when
     * missing, rotated, or `< 15d` left). Offline-resilient: if capability fetch fails on a LAN
     * without WAN, still returns [request] with raw tokens so Direct `.p8` keeps working!
     */
    private suspend fun enrichWithCapabilityGrants(
        cfg: PairedHostConfig,
        request: PushTokensRequest,
    ): PushTokensRequest {
        val relayUrl = cfg.relayUrl
        val roomId = cfg.roomId
        val rc = relayClient
        val c = crypto
        // A grant works for whoever has the token, so none is made for a cloud board.
        if (cfg.isCloud || !cfg.hasRelay || relayUrl == null || roomId == null || rc == null || c == null) {
            return request
        }

        val nowSec = Clock.System.now().epochSeconds
        val latestCfg = lock.withLock {
            _pairedHosts.value.firstOrNull { it.hostId == cfg.hostId } ?: cfg
        }
        val existingCache = latestCfg.cachedPushGrants
        val newlyFetched = mutableMapOf<String, String>()

        fun tokenHash(tok: String): String = Base64Url.encode(c.sha256(tok.encodeToByteArray()))
        fun cacheKey(platform: String, env: String, kind: String, tok: String): String =
            "$roomId:$platform:$env:$kind:${tokenHash(tok)}"

        fun cachedValidGrant(key: String): String? {
            val grant = existingCache[key] ?: return null
            val exp = parseGrantExpSec(grant) ?: return null
            return if (exp - nowSec >= GRANT_REFRESH_WINDOW_SEC) grant else null
        }

        // iOS grants
        val iosEnv = if (request.apnsEnv.equals("production", ignoreCase = true)) "production" else "sandbox"
        val iosShortEnv = if (iosEnv == "production") "prod" else "sbx"
        val iosNeeded = mutableListOf<PushCapabilityTokenInput>()
        val iosKeys = mutableMapOf<String, String>()

        fun checkIos(kind: String, tok: String?): String? {
            if (tok.isNullOrBlank()) return null
            val k = cacheKey("ios", iosShortEnv, kind, tok)
            iosKeys[kind] = k
            val existing = cachedValidGrant(k)
            if (existing == null) {
                iosNeeded.add(PushCapabilityTokenInput(kind, tok))
            }
            return existing
        }

        var alertGrant = checkIos("alert", request.alertToken)
        var laGrant = checkIos("la", request.liveActivityToken)
        var ptsGrant = checkIos("pts", request.pushToStartToken)

        if (iosNeeded.isNotEmpty()) {
            rc.fetchPushCapabilities(
                relayUrl = relayUrl,
                roomId = roomId,
                platform = "ios",
                apnsEnv = iosEnv,
                tokens = iosNeeded,
                clientTicket = cfg.clientTicket,
            ).onSuccess { entries ->
                for (entry in entries) {
                    val key = iosKeys[entry.kind] ?: continue
                    newlyFetched[key] = entry.grant
                    when (entry.kind) {
                        "alert" -> alertGrant = entry.grant
                        "la" -> laGrant = entry.grant
                        "pts" -> ptsGrant = entry.grant
                    }
                }
            }
        }

        // Android FCM grant
        var fcmGrant: String? = null
        val fcmTok = request.fcmToken
        if (!fcmTok.isNullOrBlank()) {
            val fcmKey = cacheKey("android", "prod", "fcm", fcmTok)
            fcmGrant = cachedValidGrant(fcmKey)
            if (fcmGrant == null) {
                rc.fetchPushCapabilities(
                    relayUrl = relayUrl,
                    roomId = roomId,
                    platform = "android",
                    apnsEnv = null,
                    tokens = listOf(PushCapabilityTokenInput("fcm", fcmTok)),
                    clientTicket = cfg.clientTicket,
                ).onSuccess { entries ->
                    val g = entries.firstOrNull { it.kind == "fcm" }?.grant
                    if (g != null) {
                        newlyFetched[fcmKey] = g
                        fcmGrant = g
                    }
                }
            }
        }

        if (newlyFetched.isNotEmpty()) {
            lock.withLock {
                val cur = _pairedHosts.value.firstOrNull { it.hostId == latestCfg.hostId }
                if (cur != null && cur.deviceId == latestCfg.deviceId) {
                    val merged = cur.cachedPushGrants + newlyFetched
                    val pruned = if (merged.size > 16) {
                        merged.entries.toList().takeLast(16).associate { it.key to it.value }
                    } else {
                        merged
                    }
                    upsertHostInFleetLocked(
                        cur.copy(cachedPushGrants = pruned),
                        makeActive = (cur.hostId == _activeHostId.value),
                    )
                }
            }
        }

        return request.copy(
            alertGrant = alertGrant,
            liveActivityGrant = laGrant,
            pushToStartGrant = ptsGrant,
            fcmGrant = fcmGrant,
        )
    }

    private fun parseGrantExpSec(grant: String): Long? {
        val payloadB64 = grant.substringBefore('.', missingDelimiterValue = "")
        if (payloadB64.isEmpty()) return null
        val raw = Base64Url.decode(payloadB64) ?: return null
        return runCatching {
            grantJson.parseToJsonElement(raw.decodeToString())
                .jsonObject["exp"]?.jsonPrimitive?.longOrNull
        }.getOrNull()
    }

    private fun dispatchSafeAction(function: String, sessionKey: String) {
        val (cfg, transport) = lock.withLock {
            _pairedHost.value to activeTransport
        }
        if (cfg == null) return
        scope.launch {
            val err = when (transport) {
                is ActiveTransport.Relay ->
                    transport.handle.sendAction(MISSION_CONTROL_SURFACE_ID, function, sessionKey)
                        .exceptionOrNull()
                is ActiveTransport.Direct ->
                    client.sendAction(cfg, transport.host, MISSION_CONTROL_SURFACE_ID, function, sessionKey)
                        .exceptionOrNull()
                null -> {
                    val h = lock.withLock { activeHost ?: cfg.hosts.firstOrNull() }
                    if (h != null) {
                        client.sendAction(cfg, h, MISSION_CONTROL_SURFACE_ID, function, sessionKey)
                            .exceptionOrNull()
                    } else {
                        HostUnreachableException()
                    }
                }
            }
            if (err != null) {
                if (err is DeviceRevokedException) {
                    handleRevoked(cfg.hostId)
                } else {
                    setActionError(hostProblemText(err, HostAction.OTHER, cfg.isCloud)) {
                        dispatchSafeAction(function, sessionKey)
                    }
                }
            }
        }
    }

    private fun cloudAccess(cfg: PairedHostConfig) = object : CloudAccessStore {
        /** The same link added again is another place on the board. */
        private fun entry() = _pairedHosts.value
            .firstOrNull { it.hostId == cfg.hostId && it.deviceToken == cfg.deviceToken }

        override fun isKept(): Boolean = lock.withLock { entry() != null }

        override fun read(): CloudAccess = lock.withLock { entry()?.cloud ?: checkNotNull(cfg.cloud) }

        override fun write(change: (CloudAccess) -> CloudAccess): Unit = lock.withLock {
            val host = entry() ?: return@withLock
            upsertHostInFleetLocked(host.copy(cloud = host.cloud?.let(change)))
        }
    }

    private suspend fun streamCloud(cfg: PairedHostConfig, onReady: () -> Unit) {
        val cloud = cloudClient ?: throw HostUnreachableException("Relay unavailable")
        cloud.stream(
            config = cfg,
            store = cloudAccess(cfg),
            getDetailSession = { lock.withLock { watchedDetailSession } },
            onSessionReady = { handle ->
                onReady()
                val tr = ActiveTransport.Relay(handle)
                lock.withLock { activeTransport = tr }
                _hostCapabilities.value = HostCapabilities(filePreviewMode = "off")
                _connectionState.value = ConnectionState.Connected(cfg.hostName, TransportKind.RELAY)
                flushCachedPushTokens(cfg, tr)
            },
            onA2uiRawJson = { rawJson ->
                store.applyRawJson(rawJson)
                tryResolvePendingCatchUpDigest(Clock.System.now().toEpochMilliseconds(), isFreshSnapshot = true)
            },
        )
    }

    /**
     * [hostId] is the entry that refused, not always the one that is open: the user may have switched
     * while the request was on its way. Another computer says it again when it is opened.
     */
    private fun handleRevoked(hostId: String) = lock.withLock {
        val host = _pairedHosts.value.firstOrNull { it.hostId == hostId } ?: return@withLock
        if (host.isCloud) {
            unpairHost(hostId)
            setActionError(HerdallSharedStrings.cloudLinkClosed())
            return@withLock
        }
        if (hostId != _activeHostId.value) return@withLock
        streamJob?.cancel()
        streamJob = null
        lanUpgradeJob?.cancel()
        lanUpgradeJob = null
        activeTransport = null
        _connectionState.value = ConnectionState.Revoked
    }

    private fun restartStreamLocked(cfg: PairedHostConfig) {
        streamJob?.cancel()
        activeTransport = null
        launchStreamLoopLocked(cfg)
    }

    private suspend fun probeDirectHostsParallel(
        config: PairedHostConfig,
        hosts: List<String>,
        budgetMs: Long = DIRECT_PROBE_BUDGET_MS,
    ): DirectProbeResult = coroutineScope {
        if (hosts.isEmpty()) return@coroutineScope DirectProbeResult.Unreachable("No hosts")
        val winner = CompletableDeferred<DirectProbeResult>()
        val jobs = hosts.map { host ->
            launch {
                when (val res = client.probeHealth(config, host, budgetMs)) {
                    is DirectProbeResult.Reachable -> winner.complete(res)
                    is DirectProbeResult.Revoked -> winner.complete(res)
                    is DirectProbeResult.Unreachable -> {}
                }
            }
        }
        val watcher = launch {
            jobs.forEach { it.join() }
            winner.complete(DirectProbeResult.Unreachable("Direct hosts unreachable within ${budgetMs}ms"))
        }
        val result = withTimeoutOrNull(budgetMs) { winner.await() }
            ?: DirectProbeResult.Unreachable("Direct probe timed out after ${budgetMs}ms")
        jobs.forEach { it.cancel() }
        watcher.cancel()
        result
    }

    private fun launchStreamLoopLocked(cfg: PairedHostConfig) {
        streamJob = scope.launch {
            var attempt = 0
            while (isActive) {
                val (currentCfg, preferredHost) = lock.withLock {
                    (_pairedHost.value ?: cfg) to activeHost
                }
                val rawHosts = currentCfg.hosts
                if (rawHosts.isEmpty() && !currentCfg.hasRelay) {
                    _connectionState.value = ConnectionState.Unpaired
                    return@launch
                }
                val hosts = if (preferredHost != null && preferredHost in rawHosts) {
                    listOf(preferredHost) + rawHosts.filter { it != preferredHost }
                } else {
                    rawHosts
                }

                var lastErr: String? = null
                var connectedOnce = false

                // 1. If Relay is available, run a single 2.5s parallel direct probe (LAN/Tailscale)
                //    first so home users stay 0ms LAN while 5G users fail over to Relay in <= 2.5s!
                val rc = relayClient
                if (currentCfg.isCloud) {
                    _connectionState.value = ConnectionState.Connecting(currentCfg.hostName)
                    try {
                        streamCloud(currentCfg) {
                            connectedOnce = true
                            attempt = 0
                        }
                    } catch (ce: CancellationException) {
                        throw ce
                    } catch (_: DeviceRevokedException) {
                        handleRevoked(currentCfg.hostId)
                        return@launch
                    } catch (t: Throwable) {
                        lastErr = t.message ?: t::class.simpleName
                    } finally {
                        lock.withLock { activeTransport = null }
                    }
                } else if (currentCfg.hasRelay && rc != null) {
                    _connectionState.value = ConnectionState.Connecting(currentCfg.hostName)
                    val directTarget: String? = if (hosts.isNotEmpty()) {
                        when (val probe = probeDirectHostsParallel(currentCfg, hosts, DIRECT_PROBE_BUDGET_MS)) {
                            is DirectProbeResult.Revoked -> {
                                handleRevoked(currentCfg.hostId)
                                return@launch
                            }
                            is DirectProbeResult.Reachable -> {
                                _hostCapabilities.value = probe.capabilities
                                rememberAlertTag(cfg.hostId, probe.capabilities)
                                probe.host
                            }
                            is DirectProbeResult.Unreachable -> {
                                lastErr = probe.reason
                                null
                            }
                        }
                    } else null

                    if (directTarget != null) {
                        val (detailSnap, lastIdSnap, latestCfg) = lock.withLock {
                            Triple(watchedDetailSession, lastEventId, _pairedHost.value ?: cfg)
                        }
                        try {
                            client.streamA2ui(
                                config = latestCfg,
                                host = directTarget,
                                includeEnded = false,
                                detailSession = detailSnap,
                                lastEventId = lastIdSnap,
                                onConnected = {
                                    connectedOnce = true
                                    attempt = 0
                                    val tr = ActiveTransport.Direct(directTarget)
                                    lock.withLock {
                                        activeHost = directTarget
                                        activeTransport = tr
                                    }
                                    _connectionState.value =
                                        ConnectionState.Connected(directTarget, classifyTransport(directTarget))
                                    flushCachedPushTokens(latestCfg, tr)
                                },
                                onFrame = { frame ->
                                    if (!frame.id.isNullOrBlank()) {
                                        lock.withLock { lastEventId = frame.id }
                                    }
                                    store.applyRawJson(frame.data)
                                    tryResolvePendingCatchUpDigest(
                                        Clock.System.now().toEpochMilliseconds(),
                                        isFreshSnapshot = true,
                                    )
                                },
                            )
                        } catch (ce: CancellationException) {
                            throw ce
                        } catch (_: DeviceRevokedException) {
                            handleRevoked(latestCfg.hostId)
                            return@launch
                        } catch (t: Throwable) {
                            lastErr = t.message ?: t::class.simpleName
                        } finally {
                            lock.withLock { activeTransport = null }
                        }
                    } else {
                        // Direct unreachable in 2.5s -> immediately connect E2EE Relay!
                        val latestCfg = lock.withLock { _pairedHost.value ?: cfg }
                        try {
                            rc.streamOverRelay(
                                config = latestCfg,
                                includeEnded = false,
                                getDetailSession = { lock.withLock { watchedDetailSession } },
                                onHostOffline = {
                                    connectedOnce = true
                                    attempt = 0
                                    lock.withLock { activeTransport = null }
                                    _connectionState.value = ConnectionState.HostOffline(latestCfg.hostName)
                                },
                                onSessionReady = { handle ->
                                    connectedOnce = true
                                    attempt = 0
                                    val tr = ActiveTransport.Relay(handle)
                                    lock.withLock { activeTransport = tr }
                                    _connectionState.value =
                                        ConnectionState.Connected(latestCfg.hostName, TransportKind.RELAY)
                                    flushCachedPushTokens(latestCfg, tr)
                                },
                                onA2uiRawJson = { rawJson ->
                                    store.applyRawJson(rawJson)
                                    tryResolvePendingCatchUpDigest(
                                        Clock.System.now().toEpochMilliseconds(),
                                        isFreshSnapshot = true,
                                    )
                                },
                                onCapabilities = { caps ->
                                    _hostCapabilities.value = caps
                                    rememberAlertTag(cfg.hostId, caps)
                                },
                            )
                        } catch (ce: CancellationException) {
                            throw ce
                        } catch (_: DeviceRevokedException) {
                            handleRevoked(latestCfg.hostId)
                            return@launch
                        } catch (t: Throwable) {
                            lastErr = t.message ?: t::class.simpleName
                        } finally {
                            lock.withLock { activeTransport = null }
                        }
                    }
                } else {
                    // Legacy LAN/Tailscale-only config without relay credentials
                    for (host in hosts) {
                        if (!isActive) return@launch
                        _connectionState.value = ConnectionState.Connecting(host)
                        val (detailSnap, lastIdSnap, latestCfg) = lock.withLock {
                            Triple(watchedDetailSession, lastEventId, _pairedHost.value ?: cfg)
                        }
                        when (val probe = client.probeHealth(latestCfg, host, DIRECT_PROBE_BUDGET_MS)) {
                            is DirectProbeResult.Revoked -> {
                                handleRevoked(latestCfg.hostId)
                                return@launch
                            }
                            is DirectProbeResult.Reachable -> {
                                _hostCapabilities.value = probe.capabilities
                                rememberAlertTag(cfg.hostId, probe.capabilities)
                            }
                            is DirectProbeResult.Unreachable -> {
                                lastErr = probe.reason
                                continue
                            }
                        }
                        try {
                            client.streamA2ui(
                                config = latestCfg,
                                host = host,
                                includeEnded = false,
                                detailSession = detailSnap,
                                lastEventId = lastIdSnap,
                                onConnected = {
                                    connectedOnce = true
                                    attempt = 0
                                    val tr = ActiveTransport.Direct(host)
                                    lock.withLock {
                                        activeHost = host
                                        activeTransport = tr
                                    }
                                    _connectionState.value =
                                        ConnectionState.Connected(host, classifyTransport(host))
                                    flushCachedPushTokens(latestCfg, tr)
                                },
                                onFrame = { frame ->
                                    if (!frame.id.isNullOrBlank()) {
                                        lock.withLock { lastEventId = frame.id }
                                    }
                                    store.applyRawJson(frame.data)
                                    tryResolvePendingCatchUpDigest(
                                        Clock.System.now().toEpochMilliseconds(),
                                        isFreshSnapshot = true,
                                    )
                                },
                            )
                        } catch (ce: CancellationException) {
                            throw ce
                        } catch (_: DeviceRevokedException) {
                            handleRevoked(latestCfg.hostId)
                            return@launch
                        } catch (t: Throwable) {
                            lastErr = t.message ?: t::class.simpleName
                        } finally {
                            lock.withLock { activeTransport = null }
                        }
                        if (connectedOnce) break
                    }
                }

                if (!isActive) return@launch
                attempt += 1
                _connectionState.value = ConnectionState.Reconnecting(attempt, lastErr)
                val baseMs = min(30_000L, 1_000L shl min(attempt - 1, 5))
                val jitterMs = Random.nextLong(0L, 500L)
                delay(baseMs + jitterMs)
            }
        }
    }
}
