package dev.herdall.android

import android.Manifest
import android.app.Application
import android.content.BroadcastReceiver
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import com.google.firebase.FirebaseApp
import com.google.firebase.messaging.FirebaseMessaging
import dev.herdall.android.service.HerdallLiveUpdateBuilder
import dev.herdall.android.service.HerdallNotifier
import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.controller.HerdallController
import dev.herdall.shared.crypto.AndroidPlatformCrypto
import dev.herdall.shared.discovery.AndroidLanDiscovery
import dev.herdall.shared.model.ConnectionState
import dev.herdall.shared.model.LiveSurfacePhase
import dev.herdall.shared.model.LiveSurfaceSnapshot
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.storage.AndroidSecureHostStore
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch

class HerdallApplication : Application() {
    lateinit var runtime: HerdallRuntime
        private set

    override fun onCreate() {
        super.onCreate()
        runtime = HerdallRuntime(applicationContext)
    }
}

/**
 * Process-scoped runtime shared by MainActivity/ViewModel and HerdallMessagingService.
 *
 * Streams live telemetry over LAN or E2EE Relay while Herdall is in the foreground (publishing
 * Android 16 Promoted Live Updates when active), and stops the live socket cleanly on background
 * so zero foreground services are required — end-to-end encrypted FCM (`HerdallMessagingService`)
 * delivers all background attention and completion alerts with zero battery overhead.
 */
class HerdallRuntime(private val appContext: Context) {
    private val prefs = appContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    val controller = HerdallController(
        storage = AndroidSecureHostStore(appContext),
        crypto = AndroidPlatformCrypto(),
    )
    val notifier = HerdallNotifier(appContext)
    private val liveBuilder = HerdallLiveUpdateBuilder(appContext)

    val lanDiscovery = AndroidLanDiscovery(
        context = appContext,
        onServiceFoundHint = { name -> controller.onLanHostHint(name) },
    ) { ip, port, fpPrefix ->
        controller.onLanEndpointDiscovered(ip, port, fpPrefix)
    }

    private val _liveMonitorEnabled = MutableStateFlow(prefs.getBoolean(KEY_LIVE_MONITOR_ENABLED, true))
    val liveMonitorEnabled: StateFlow<Boolean> = _liveMonitorEnabled.asStateFlow()

    private val _isAppForeground = MutableStateFlow(false)
    val isAppForeground: StateFlow<Boolean> = _isAppForeground.asStateFlow()

    val fcmTokenSynced: StateFlow<Boolean> = controller.fcmTokenSynced

    private var throttledLivePostJob: Job? = null
    private var lastActiveSessionKey: String? = null
    private var lastLiveSnapshot: LiveSurfaceSnapshot? = null
    private var dismissedSessionKey: String? = null

    init {
        scope.launch {
            controller.missionState.collect { st ->
                if (st.isInitialLoaded && !controller.isDemoMode.value) {
                    val activeHost = controller.pairedHost.value
                    val resolvedHostName = activeHost?.hostName?.ifBlank { st.host.name } ?: st.host.name
                    notifier.syncAttentionAlerts(
                        items = st.attention,
                        sessions = st.sessions,
                        hostId = activeHost?.hostId,
                        hostName = resolvedHostName,
                        showHostBadge = controller.pairedHosts.value.size > 1,
                    )
                    dev.herdall.android.widget.HerdallWidgetStore.saveFromMission(
                        context = appContext,
                        mission = st,
                        hostName = resolvedHostName,
                        hostId = activeHost?.hostId,
                    )
                }
            }
        }
        scope.launch {
            val base = combine(
                controller.missionState,
                controller.connectionState,
                controller.pairedHost,
                controller.isDemoMode,
            ) { mission, conn, host, demo ->
                Quad(mission, conn, host, demo)
            }
            combine(
                base,
                _isAppForeground,
                _liveMonitorEnabled,
            ) { quad, isFg, liveEnabled ->
                LiveRenderInputs(quad.a, quad.b, quad.c, quad.d, isFg, liveEnabled)
            }.collect { input ->
                if (input.conn is ConnectionState.Unpaired ||
                    input.conn is ConnectionState.Revoked ||
                    input.host == null
                ) {
                    notifier.reset()
                    dev.herdall.android.widget.HerdallWidgetStore.clear(appContext)
                    cancelLiveUpdateCard(clearSessionTracking = true)
                    return@collect
                }
                if (input.demo || !input.isFg || !input.liveEnabled) {
                    cancelLiveUpdateCard(clearSessionTracking = input.demo)
                    return@collect
                }
                syncForegroundLiveUpdate(input.mission, input.host)
            }
        }
    }

    fun onAppForeground() {
        _isAppForeground.value = true
        dismissedSessionKey = null
        lanDiscovery.start()
        controller.checkCatchUpDigestOnResume()
        controller.start()
        fetchInitialFcmTokenIfConfigured()
    }

    fun onAppBackground() {
        _isAppForeground.value = false
        lanDiscovery.stop()
        controller.markAppBackgrounded()
        controller.stop()
        cancelLiveUpdateCard(clearSessionTracking = false)
    }

    fun onFcmTokenUpdated(token: String) {
        val cleaned = token.trim()
        if (cleaned.length < 64) return
        controller.updateAndroidPushToken(cleaned)
    }

    fun fetchInitialFcmTokenIfConfigured() {
        val hasFirebase = runCatching { FirebaseApp.getApps(appContext).isNotEmpty() }
            .getOrDefault(false)
        if (!hasFirebase) return
        runCatching {
            FirebaseMessaging.getInstance().token.addOnSuccessListener { token ->
                if (!token.isNullOrBlank()) {
                    onFcmTokenUpdated(token)
                }
            }
        }
    }

    fun hasNotificationPermission(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return true
        return ContextCompat.checkSelfPermission(
            appContext,
            Manifest.permission.POST_NOTIFICATIONS,
        ) == PackageManager.PERMISSION_GRANTED
    }

    fun setLiveMonitorEnabled(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_LIVE_MONITOR_ENABLED, enabled).apply()
        _liveMonitorEnabled.value = enabled
        if (enabled) {
            dismissedSessionKey = null
        } else {
            cancelLiveUpdateCard(clearSessionTracking = false)
        }
    }

    fun dismissLiveUpdateCard() {
        dismissedSessionKey = lastActiveSessionKey
        cancelLiveUpdateCard(clearSessionTracking = false)
    }

    /**
     * Executes a background BroadcastReceiver action (e.g., lock-screen `Decide on computer` / `Mute`) while
     * holding a `goAsync()` [BroadcastReceiver.PendingResult] so Android does not freeze the
     * process before the LAN/E2EE Relay network request completes. Always invokes `finish()`.
     */
    fun runBackgroundAction(
        pendingResult: BroadcastReceiver.PendingResult,
        timeoutMs: Long = 8_500L,
        block: suspend () -> Unit,
    ) {
        scope.launch {
            try {
                withTimeoutOrNull(timeoutMs) {
                    block()
                }
            } finally {
                runCatching { pendingResult.finish() }
            }
        }
    }

    fun onNotificationPermissionGranted() {
        val host = controller.pairedHost.value ?: return
        if (_isAppForeground.value && _liveMonitorEnabled.value && !controller.isDemoMode.value) {
            lastLiveSnapshot = null
            syncForegroundLiveUpdate(controller.missionState.value, host)
        }
    }

    private fun syncForegroundLiveUpdate(mission: MissionControlUiState, host: PairedHostConfig) {
        if (!mission.isInitialLoaded) return
        val hostName = host.hostName.ifBlank { mission.host.name }
        dev.herdall.android.widget.HerdallWidgetStore.saveFromMission(
            context = appContext,
            mission = mission,
            hostName = hostName,
            hostId = host.hostId,
        )
        if (!hasNotificationPermission()) return
        val snapshot = mission.projectLiveSurface(
            hostName = hostName,
            lastActiveSessionKey = lastActiveSessionKey,
            hostId = host.hostId,
        )

        if (snapshot == null) {
            cancelLiveUpdateCard(clearSessionTracking = true)
            return
        }

        if (snapshot.phase == LiveSurfacePhase.COMPLETED) {
            lastActiveSessionKey = null
            lastLiveSnapshot = null
            dismissedSessionKey = null
            cancelLiveUpdateCard(clearSessionTracking = false)
            liveBuilder.postCompletionSummary(snapshot)
            return
        }

        if (dismissedSessionKey == snapshot.sessionKey &&
            snapshot.phase != LiveSurfacePhase.WAITING &&
            snapshot.phase != LiveSurfacePhase.ERROR
        ) {
            return
        }

        lastActiveSessionKey = snapshot.sessionKey
        if (snapshot == lastLiveSnapshot) return

        val prev = lastLiveSnapshot
        lastLiveSnapshot = snapshot
        val urgent = prev == null ||
            prev.phase != snapshot.phase ||
            prev.sessionKey != snapshot.sessionKey ||
            snapshot.phase == LiveSurfacePhase.WAITING ||
            snapshot.phase == LiveSurfacePhase.ERROR

        throttledLivePostJob?.cancel()
        throttledLivePostJob = scope.launch {
            if (!urgent) {
                delay(800L)
            }
            if (!_isAppForeground.value || !_liveMonitorEnabled.value || !hasNotificationPermission()) {
                return@launch
            }
            try {
                NotificationManagerCompat.from(appContext).notify(
                    HerdallLiveUpdateBuilder.NOTIFICATION_ID_LIVE,
                    liveBuilder.buildActiveNotification(snapshot),
                )
            } catch (_: SecurityException) {
                // Permission revoked mid-flight; ignore safely
            }
        }
    }

    private fun cancelLiveUpdateCard(clearSessionTracking: Boolean) {
        throttledLivePostJob?.cancel()
        throttledLivePostJob = null
        lastLiveSnapshot = null
        if (clearSessionTracking) {
            lastActiveSessionKey = null
            dismissedSessionKey = null
        }
        runCatching {
            NotificationManagerCompat.from(appContext).cancel(HerdallLiveUpdateBuilder.NOTIFICATION_ID_LIVE)
        }
    }

    private data class Quad<A, B, C, D>(val a: A, val b: B, val c: C, val d: D)
    private data class LiveRenderInputs(
        val mission: MissionControlUiState,
        val conn: ConnectionState,
        val host: PairedHostConfig?,
        val demo: Boolean,
        val isFg: Boolean,
        val liveEnabled: Boolean,
    )

    companion object {
        private const val PREFS_NAME = "herdall_prefs"
        private const val KEY_LIVE_MONITOR_ENABLED = "live_monitor_enabled"
    }
}
