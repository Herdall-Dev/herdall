package dev.herdall.android

import android.app.Application
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color as AndroidColor
import android.graphics.ImageDecoder
import android.graphics.Paint
import android.graphics.Path
import android.net.Uri
import android.os.Build
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.FilePreviewResponse
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SteeringMode
import dev.herdall.shared.model.hasUnseenOutcome
import dev.herdall.shared.model.pruneSeenOutcomes
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import java.io.ByteArrayOutputStream
import java.util.concurrent.atomic.AtomicLong

/**
 * Staged screenshot awaiting optional red-pen annotation, voice/text caption, and target session
 * selection (used by both Android Share Sheet `ACTION_SEND` and in-app Post-It image picker).
 * Holds already-decoded normalized image bytes so temporary `ACTION_SEND` URI read grants never
 * expire while waiting for cold-start LAN/Relay hydration or user annotation.
 */
data class PendingInboxDraft(
    val id: Long,
    val previewJpegBytes: ByteArray,
    val width: Int,
    val height: Int,
    val preferredSessionKey: String?,
    val initialCaption: String,
    val fromShareSheet: Boolean,
) {
    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is PendingInboxDraft) return false
        return id == other.id &&
            width == other.width &&
            height == other.height &&
            preferredSessionKey == other.preferredSessionKey &&
            initialCaption == other.initialCaption &&
            fromShareSheet == other.fromShareSheet &&
            previewJpegBytes.contentEquals(other.previewJpegBytes)
    }

    override fun hashCode(): Int {
        var result = id.hashCode()
        result = 31 * result + previewJpegBytes.contentHashCode()
        result = 31 * result + width
        result = 31 * result + height
        result = 31 * result + (preferredSessionKey?.hashCode() ?: 0)
        result = 31 * result + initialCaption.hashCode()
        result = 31 * result + fromShareSheet.hashCode()
        return result
    }
}

/** Normalized [0..1] red-pen stroke polyline recorded on the screenshot annotator canvas. */
data class NormalizedStroke(val points: List<Pair<Float, Float>>)

class HerdallAndroidViewModel(app: Application) : AndroidViewModel(app) {
    private val runtime = (app as HerdallApplication).runtime
    private val controller = runtime.controller
    private val notifier = runtime.notifier
    private val lanDiscovery = runtime.lanDiscovery

    private val prefs = app.getSharedPreferences("herdall_ui_prefs", Context.MODE_PRIVATE)

    val missionState = controller.missionState
    val detailState = controller.detailState
    val connectionState = controller.connectionState
    val pairedHost = controller.pairedHost
    val pairedHosts = controller.pairedHosts
    val activeHostId = controller.activeHostId
    val actionError = controller.actionError
    val canRetryActionError = controller.canRetryActionError
    val gateBusyIds = controller.gateBusyIds
    val gateExtendBusyIds = controller.gateExtendBusyIds
    val hostCapabilities = controller.hostCapabilities
    val steeringBusy = controller.steeringBusy
    val catchUpDigest = controller.catchUpDigest
    val ruleRevokeBusyKeys = controller.ruleRevokeBusyKeys
    val inboxBusy = controller.inboxBusy
    val inboxNotice = controller.inboxNotice
    val handoffState = controller.handoffState
    val handoffBusy = controller.handoffBusy
    val handoffError = controller.handoffError
    val discoveredLanHost = controller.discoveredLanHost
    val isDemoMode = controller.isDemoMode
    val liveMonitorEnabled = runtime.liveMonitorEnabled
    val fcmTokenSynced = runtime.fcmTokenSynced

    private val _showRunway = MutableStateFlow(prefs.getBoolean("show_runway", true))
    val showRunway: StateFlow<Boolean> = _showRunway.asStateFlow()

    private val _showIdleFlightLog = MutableStateFlow(prefs.getBoolean("show_idle_flight_log", true))
    val showIdleFlightLog: StateFlow<Boolean> = _showIdleFlightLog.asStateFlow()

    // Host `can_approve` capability is the single source of truth for remote approvals.
    private val _showApprovalCards = MutableStateFlow(true)
    val showApprovalCards: StateFlow<Boolean> = _showApprovalCards.asStateFlow()

    private val _showHandoffPrompts = MutableStateFlow(prefs.getBoolean("show_handoff_prompts", true))
    val showHandoffPrompts: StateFlow<Boolean> = _showHandoffPrompts.asStateFlow()

    private val _seenOutcomes = MutableStateFlow<Map<String, Long>>(loadSeenOutcomes())
    val seenOutcomes: StateFlow<Map<String, Long>> = _seenOutcomes.asStateFlow()

    private val _showFlightLog = MutableStateFlow(false)
    val showFlightLog: StateFlow<Boolean> = _showFlightLog.asStateFlow()

    private val _showHandoffSheet = MutableStateFlow(false)
    val showHandoffSheet: StateFlow<Boolean> = _showHandoffSheet.asStateFlow()

    private val _pairingBusy = MutableStateFlow(false)
    val pairingBusy: StateFlow<Boolean> = _pairingBusy.asStateFlow()

    private val _pairingError = MutableStateFlow<String?>(null)
    val pairingError: StateFlow<String?> = _pairingError.asStateFlow()

    private val _pairUriInput = MutableStateFlow("")
    val pairUriInput: StateFlow<String> = _pairUriInput.asStateFlow()

    private val _navigateToPair = MutableStateFlow(false)
    val navigateToPair: StateFlow<Boolean> = _navigateToPair.asStateFlow()

    private val _pendingSessionDeepLinkKey = MutableStateFlow<String?>(null)
    val pendingSessionDeepLinkKey: StateFlow<String?> = _pendingSessionDeepLinkKey.asStateFlow()

    private val _pendingSessionDeepLinkGateId = MutableStateFlow<String?>(null)
    val pendingSessionDeepLinkGateId: StateFlow<String?> = _pendingSessionDeepLinkGateId.asStateFlow()

    private val draftIdSeq = AtomicLong(0L)
    private val _pendingInboxDraft = MutableStateFlow<PendingInboxDraft?>(null)
    val pendingInboxDraft: StateFlow<PendingInboxDraft?> = _pendingInboxDraft.asStateFlow()

    fun onForeground() {
        runtime.onAppForeground()
    }

    fun onBackground() {
        runtime.onAppBackground()
    }

    fun onNotificationPermissionGranted() {
        runtime.onNotificationPermissionGranted()
    }

    fun setLiveMonitorEnabled(enabled: Boolean) {
        runtime.setLiveMonitorEnabled(enabled)
    }

    fun setShowRunway(enabled: Boolean) {
        _showRunway.value = enabled
        prefs.edit().putBoolean("show_runway", enabled).apply()
    }

    fun setShowIdleFlightLog(enabled: Boolean) {
        _showIdleFlightLog.value = enabled
        prefs.edit().putBoolean("show_idle_flight_log", enabled).apply()
    }

    fun setShowApprovalCards(@Suppress("UNUSED_PARAMETER") enabled: Boolean) {
        _showApprovalCards.value = true
    }

    fun setShowHandoffPrompts(enabled: Boolean) {
        _showHandoffPrompts.value = enabled
        prefs.edit().putBoolean("show_handoff_prompts", enabled).apply()
    }

    fun markOutcomeSeen(session: SessionSnapshot) {
        val current = _seenOutcomes.value
        if (!hasUnseenOutcome(session, current)) return
        val updated = pruneSeenOutcomes(current + (session.sessionKey to session.lastEventAtMs))
        _seenOutcomes.value = updated
        saveSeenOutcomes(updated)
    }

    private fun loadSeenOutcomes(): Map<String, Long> {
        val raw = prefs.getString("seen_outcomes_v1", null) ?: return emptyMap()
        return runCatching {
            val obj = org.json.JSONObject(raw)
            buildMap {
                val keys = obj.keys()
                while (keys.hasNext()) {
                    val k = keys.next()
                    val v = obj.optLong(k, -1L)
                    if (v >= 0L) put(k, v)
                }
            }
        }.getOrDefault(emptyMap())
    }

    private fun saveSeenOutcomes(map: Map<String, Long>) {
        val obj = org.json.JSONObject()
        map.forEach { (k, v) -> obj.put(k, v) }
        prefs.edit().putString("seen_outcomes_v1", obj.toString()).apply()
    }

    fun setShowFlightLog(show: Boolean) {
        _showFlightLog.value = show
    }

    fun openHandoff(sessionKey: String? = null, targetAgent: AgentKind? = null) {
        _showHandoffSheet.value = true
        controller.requestHandoff(sessionKey, targetAgent)
    }

    fun fetchHandoffInline(sessionKey: String? = null, targetAgent: AgentKind? = null) {
        controller.requestHandoff(sessionKey, targetAgent)
    }

    fun clearHandoff() {
        _showHandoffSheet.value = false
        controller.clearHandoff()
    }

    fun updatePairUriInput(value: String) {
        _pairUriInput.value = value
    }

    fun onDeepLinkReceived(rawUri: String) {
        if (rawUri.startsWith("herdall://pair?")) {
            _pairUriInput.value = rawUri
            _pairingError.value = null
            _navigateToPair.value = true
        }
    }

    fun onSessionDeepLink(sessionKey: String, hostId: String? = null, gateId: String? = null) {
        if (!hostId.isNullOrBlank()) {
            if (controller.selectHostByIdOrRoom(hostId)) {
                notifier.reset()
            }
        }
        if (sessionKey.isNotBlank()) {
            _pendingSessionDeepLinkGateId.value = gateId?.takeIf { it.isNotBlank() }
            _pendingSessionDeepLinkKey.value = sessionKey
        }
    }

    fun switchHost(hostId: String) {
        notifier.reset()
        controller.switchHost(hostId)
    }

    fun unpairHost(hostId: String) {
        _pairingError.value = null
        if (activeHostId.value == hostId) {
            notifier.reset()
        }
        controller.unpairHost(hostId)
    }

    fun consumeSessionDeepLink() {
        _pendingSessionDeepLinkKey.value = null
        _pendingSessionDeepLinkGateId.value = null
    }

    fun revokeSessionRule(sessionKey: String, pattern: String? = null) =
        controller.revokeSessionRule(sessionKey, pattern)

    fun consumeNavigateToPair() {
        _navigateToPair.value = false
    }

    fun retryNow() = controller.retryNow()
    fun clearActionError() = controller.clearError()

    fun retryActionError() = controller.retryLastAction()
    fun openSessionDetail(sessionKey: String) = controller.openSessionDetail(sessionKey)
    fun closeSessionDetail() = controller.closeSessionDetail()
    fun pinSession(sessionKey: String, pinned: Boolean) = controller.pinSession(sessionKey, pinned)
    fun muteSession(sessionKey: String, muted: Boolean) = controller.muteSession(sessionKey, muted)
    fun dismissEnded(sessionKey: String) = controller.dismissEnded(sessionKey)
    fun dismissAllErrors() = controller.dismissAllErrors()
    fun decideGate(
        gateId: String,
        payloadDigest: String,
        decision: GateDecision,
        reason: String? = null,
        answers: Map<String, String>? = null,
        rememberForSession: Boolean = false,
    ) = controller.decideGate(gateId, payloadDigest, decision, reason, answers, rememberForSession)

    /** "More time" on a lease-capable gate. In-app only; never offered from notifications. */
    fun extendGate(gateId: String, payloadDigest: String) = controller.extendGate(gateId, payloadDigest)

    fun watchTurn(sessionKey: String, watched: Boolean) = controller.watchTurn(sessionKey, watched)
    fun enqueueSteering(sessionKey: String, mode: SteeringMode, text: String) =
        controller.enqueueSteering(sessionKey, mode, text)
    fun cancelSteering(sessionKey: String) = controller.cancelSteering(sessionKey)
    fun requestSafeBrake(sessionKey: String, reason: String? = null) =
        controller.requestSafeBrake(sessionKey, reason)
    fun dismissCatchUpDigest() = controller.dismissCatchUpDigest()
    fun clearInboxNotice() = controller.clearInboxNotice()

    fun launchRemotePlanHandoff(sessionKey: String, targetAgent: AgentKind) =
        controller.launchRemotePlanHandoff(sessionKey, targetAgent)

    fun replyIdleSession(sessionKey: String, text: String) =
        controller.replyIdleSession(sessionKey, text)

    suspend fun fetchFilePreview(
        sessionKey: String,
        path: String,
        mode: String = "auto",
    ): FilePreviewResponse = controller.fetchFilePreview(sessionKey, path, mode)

    fun handleSharedImage(uri: Uri, caption: String?) {
        // Stage immediately while the `ACTION_SEND` read grant is alive, WITHOUT racing cold-start
        // LAN/Relay hydration or prematurely defaulting to `"shared-inbox"`.
        stageInboxImageUri(uri = uri, preferredSessionKey = null, caption = caption, fromShareSheet = true)
    }

    fun stageInboxImageUri(
        uri: Uri,
        preferredSessionKey: String?,
        caption: String? = null,
        fromShareSheet: Boolean = false,
    ) {
        val app = getApplication<Application>()
        viewModelScope.launch(Dispatchers.IO) {
            val staged = runCatching { decodeScaledImageForDraft(app, uri) }.getOrNull()
            if (staged != null) {
                val (jpegBytes, w, h) = staged
                _pendingInboxDraft.value = PendingInboxDraft(
                    id = draftIdSeq.incrementAndGet(),
                    previewJpegBytes = jpegBytes,
                    width = w,
                    height = h,
                    preferredSessionKey = preferredSessionKey,
                    initialCaption = caption.orEmpty().trim(),
                    fromShareSheet = fromShareSheet,
                )
            } else {
                controller.reportActionError("Could not read selected image")
            }
        }
    }

    fun dismissPendingInboxDraft() {
        _pendingInboxDraft.value = null
    }

    fun sendAnnotatedInboxDraft(
        sessionKey: String,
        strokes: List<NormalizedStroke>,
        caption: String?,
    ) {
        val draft = _pendingInboxDraft.value ?: return
        _pendingInboxDraft.value = null
        val cleanCaption = caption?.trim()?.takeIf { it.isNotEmpty() }
        val targetKey = sessionKey.trim().ifEmpty { "shared-inbox" }
        viewModelScope.launch(Dispatchers.IO) {
            val finalBytes = runCatching {
                renderAndCompressAnnotatedImage(draft.previewJpegBytes, strokes)
            }.getOrNull()
            if (finalBytes != null && finalBytes.isNotEmpty()) {
                controller.uploadInboxImage(targetKey, finalBytes, cleanCaption)
            } else {
                controller.reportActionError("Could not prepare annotated screenshot")
            }
        }
    }

    private fun decodeScaledImageForDraft(context: Context, uri: Uri): Triple<ByteArray, Int, Int>? {
        val maxDim = 1600
        val decoded: Bitmap = runCatching {
            val source = ImageDecoder.createSource(context.contentResolver, uri)
            ImageDecoder.decodeBitmap(source) { decoder, info, _ ->
                decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                val longest = maxOf(info.size.width, info.size.height)
                if (longest > maxDim && longest > 0) {
                    val scale = maxDim.toFloat() / longest.toFloat()
                    decoder.setTargetSize(
                        (info.size.width * scale).toInt().coerceAtLeast(1),
                        (info.size.height * scale).toInt().coerceAtLeast(1),
                    )
                }
            }
        }.getOrNull() ?: decodeBitmapFactoryScaled(context, uri, maxDim) ?: return null

        val w = decoded.width
        val h = decoded.height
        try {
            val out = ByteArrayOutputStream()
            decoded.compress(Bitmap.CompressFormat.JPEG, 90, out)
            val bytes = out.toByteArray()
            if (bytes.isEmpty()) return null
            return Triple(bytes, w, h)
        } finally {
            decoded.recycle()
        }
    }

    private fun decodeBitmapFactoryScaled(context: Context, uri: Uri, maxDim: Int): Bitmap? {
        val cr = context.contentResolver
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        cr.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null

        var sample = 1
        while (bounds.outWidth / sample > maxDim * 2 || bounds.outHeight / sample > maxDim * 2) {
            sample *= 2
        }
        val decodeOpts = BitmapFactory.Options().apply { inSampleSize = sample }
        val decoded = cr.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, decodeOpts) }
            ?: return null

        val longest = maxOf(decoded.width, decoded.height)
        return if (longest > maxDim) {
            val scale = maxDim.toFloat() / longest.toFloat()
            val w = (decoded.width * scale).toInt().coerceAtLeast(1)
            val h = (decoded.height * scale).toInt().coerceAtLeast(1)
            Bitmap.createScaledBitmap(decoded, w, h, true).also {
                if (it !== decoded) decoded.recycle()
            }
        } else {
            decoded
        }
    }

    private fun renderAndCompressAnnotatedImage(
        baseJpegBytes: ByteArray,
        strokes: List<NormalizedStroke>,
    ): ByteArray? {
        val hasStrokes = strokes.any { it.points.isNotEmpty() }
        if (!hasStrokes && baseJpegBytes.size <= 350 * 1024) {
            return baseJpegBytes
        }
        val opts = BitmapFactory.Options().apply { inMutable = true }
        val raw = BitmapFactory.decodeByteArray(baseJpegBytes, 0, baseJpegBytes.size, opts)
            ?: return null
        val bitmap = if (raw.isMutable) raw else raw.copy(Bitmap.Config.ARGB_8888, true).also { raw.recycle() }
        try {
            if (hasStrokes) {
                val canvas = Canvas(bitmap)
                val w = bitmap.width.toFloat()
                val h = bitmap.height.toFloat()
                val baseStrokeWidth = (maxOf(w, h) * 0.0065f).coerceIn(5f, 16f)

                val haloPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                    color = AndroidColor.argb(120, 0, 0, 0)
                    style = Paint.Style.STROKE
                    strokeWidth = baseStrokeWidth * 1.45f
                    strokeCap = Paint.Cap.ROUND
                    strokeJoin = Paint.Join.ROUND
                }
                val redPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                    color = AndroidColor.rgb(255, 59, 48)
                    style = Paint.Style.STROKE
                    strokeWidth = baseStrokeWidth
                    strokeCap = Paint.Cap.ROUND
                    strokeJoin = Paint.Join.ROUND
                }
                val dotHaloPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                    color = AndroidColor.argb(120, 0, 0, 0)
                    style = Paint.Style.FILL
                }
                val dotRedPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                    color = AndroidColor.rgb(255, 59, 48)
                    style = Paint.Style.FILL
                }

                for (stroke in strokes) {
                    val pts = stroke.points
                    if (pts.isEmpty()) continue
                    if (pts.size == 1) {
                        val cx = pts[0].first.coerceIn(0f, 1f) * w
                        val cy = pts[0].second.coerceIn(0f, 1f) * h
                        canvas.drawCircle(cx, cy, baseStrokeWidth * 0.85f, dotHaloPaint)
                        canvas.drawCircle(cx, cy, baseStrokeWidth * 0.6f, dotRedPaint)
                    } else {
                        val path = Path()
                        pts.forEachIndexed { idx, (nx, ny) ->
                            val px = nx.coerceIn(0f, 1f) * w
                            val py = ny.coerceIn(0f, 1f) * h
                            if (idx == 0) path.moveTo(px, py) else path.lineTo(px, py)
                        }
                        canvas.drawPath(path, haloPaint)
                        canvas.drawPath(path, redPaint)
                    }
                }
            }

            var quality = 82
            val out = ByteArrayOutputStream()
            while (quality >= 45) {
                out.reset()
                bitmap.compress(Bitmap.CompressFormat.JPEG, quality, out)
                if (out.size() <= 350 * 1024) break
                quality -= 12
            }
            if (out.size() > 1_900_000) {
                val longest = maxOf(bitmap.width, bitmap.height)
                if (longest > 1024) {
                    val scale = 1024f / longest.toFloat()
                    val small = Bitmap.createScaledBitmap(
                        bitmap,
                        (bitmap.width * scale).toInt().coerceAtLeast(1),
                        (bitmap.height * scale).toInt().coerceAtLeast(1),
                        true,
                    )
                    try {
                        out.reset()
                        small.compress(Bitmap.CompressFormat.JPEG, 55, out)
                    } finally {
                        if (small !== bitmap) small.recycle()
                    }
                }
            }
            return out.toByteArray()
        } finally {
            bitmap.recycle()
        }
    }

    fun enterDemoMode() {
        controller.enterDemoMode()
    }

    fun exitDemoMode() {
        controller.exitDemoMode()
    }

    fun unpair() {
        _pairingError.value = null
        notifier.reset()
        controller.unpair()
    }

    fun pairWithUri(rawUri: String, onSuccess: () -> Unit = {}) {
        if (_pairingBusy.value) return
        _pairingBusy.value = true
        _pairingError.value = null
        val deviceName = "${Build.MANUFACTURER} ${Build.MODEL}".trim().ifBlank { "Android Device" }
        viewModelScope.launch {
            val result = controller.pairWithUri(rawUri, deviceName, "android")
            _pairingBusy.value = false
            result.onSuccess {
                _pairUriInput.value = ""
                notifier.reset()
                runtime.fetchInitialFcmTokenIfConfigured()
                onSuccess()
            }.onFailure { err ->
                _pairingError.value = err.message ?: "Pairing failed"
            }
        }
    }

    override fun onCleared() {
        lanDiscovery.stop()
        super.onCleared()
    }
}
