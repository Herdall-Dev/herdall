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
import androidx.compose.runtime.mutableStateMapOf
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import dev.herdall.android.service.AlertSettings
import dev.herdall.android.ui.pairing.isPairingLink
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.FilePreviewResult
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.MessageBox
import dev.herdall.shared.model.MessageBoxKind
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.hasUnseenOutcome
import dev.herdall.shared.model.pruneSeenOutcomes
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import java.io.ByteArrayOutputStream
import java.util.concurrent.atomic.AtomicLong

/**
 * Staged screenshot awaiting optional red-pen annotation, voice/text caption, and target session
 * selection (used by both Android Share Sheet `ACTION_SEND` and in-app image picker).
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

/** A note or reply that is not sent yet. [startedAs] is what the box was for when it was begun. */
internal data class MessageDraft(val text: String, val startedAs: MessageBoxKind) {
    /** It began as a note for a working agent; by now sending it would start a new turn. */
    fun isNowReply(kind: MessageBoxKind): Boolean =
        startedAs == MessageBoxKind.RUNNING_NOTE && kind == MessageBoxKind.REPLY
}

/** The draft after an edit; an empty box starts over. */
internal fun MessageDraft?.edited(text: String, kind: MessageBoxKind): MessageDraft? =
    if (text.isEmpty()) null else MessageDraft(text, this?.startedAs ?: kind)

/** What the shared handoff error belongs to. */
internal data class HandoffAttempt(val sessionKey: String, val isPlan: Boolean)

class HerdallAndroidViewModel(app: Application) : AndroidViewModel(app) {
    private val runtime = (app as HerdallApplication).runtime
    private val controller = runtime.controller
    private val notifier = runtime.notifier
    private val lanDiscovery = runtime.lanDiscovery

    private val prefs = app.getSharedPreferences("herdall_ui_prefs", Context.MODE_PRIVATE)

    val missionState = controller.missionState
    val historyState = controller.historyState
    val detailState = controller.detailState
    val connectionState = controller.connectionState
    val pairedHost = controller.pairedHost
    val pairedHosts = controller.pairedHosts
    val activeHostId = controller.activeHostId
    val actionError = controller.actionError
    val canRetryActionError = controller.canRetryActionError
    val gateBusyIds = controller.gateBusyIds
    val deliveredGateIds = controller.deliveredGateIds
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
    val alertSettings = runtime.alertSettings.state
    val crashReports = runtime.crashReports

    /** Whether a session offers another agent when a limit runs low or the agent goes in circles. */
    private val _suggestHandoff = MutableStateFlow(prefs.getBoolean("show_handoff_prompts", true))
    val suggestHandoff: StateFlow<Boolean> = _suggestHandoff.asStateFlow()

    private val _seenOutcomes = MutableStateFlow<Map<String, Long>>(loadSeenOutcomes())
    val seenOutcomes: StateFlow<Map<String, Long>> = _seenOutcomes.asStateFlow()

    /** The session whose handoff sheet is open. */
    private val _handoffSheetSession = MutableStateFlow<String?>(null)
    val handoffSheetSession: StateFlow<String?> = _handoffSheetSession.asStateFlow()

    private val _handoffTarget = MutableStateFlow<AgentKind?>(null)
    val handoffTarget: StateFlow<AgentKind?> = _handoffTarget.asStateFlow()

    /** The last handoff request; the controller's error does not say which session it is about. */
    private val _handoffAttempt = MutableStateFlow<HandoffAttempt?>(null)
    internal val handoffAttempt: StateFlow<HandoffAttempt?> = _handoffAttempt.asStateFlow()

    /** Unsent text per session. It outlives the box, which gives way to a request, and the screen. */
    private val messageDrafts = mutableStateMapOf<String, MessageDraft>()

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

    private val _pendingOpenLimits = MutableStateFlow(false)
    val pendingOpenLimits: StateFlow<Boolean> = _pendingOpenLimits.asStateFlow()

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

    fun clearPairingError() {
        _pairingError.value = null
    }

    fun setLiveMonitorEnabled(enabled: Boolean) {
        runtime.setLiveMonitorEnabled(enabled)
    }

    fun setSuggestHandoff(enabled: Boolean) {
        _suggestHandoff.value = enabled
        prefs.edit().putBoolean("show_handoff_prompts", enabled).apply()
    }

    fun updateAlertSettings(change: (AlertSettings) -> AlertSettings) {
        runtime.alertSettings.update(change)
    }

    /** A tap on a low limit notification. */
    fun requestOpenLimits(hostId: String?) {
        if (!hostId.isNullOrBlank() && controller.selectHostByIdOrRoom(hostId)) notifier.reset()
        _pendingOpenLimits.value = true
    }

    fun consumeOpenLimits() {
        _pendingOpenLimits.value = false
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

    /** Asks for a brief. [targetAgent] is the user's choice; without one the computer suggests one. */
    fun requestHandoff(sessionKey: String, targetAgent: AgentKind? = null) {
        _handoffTarget.value = targetAgent
        _handoffAttempt.value = HandoffAttempt(sessionKey, isPlan = false)
        controller.requestHandoff(sessionKey, targetAgent)
    }

    fun openHandoff(sessionKey: String) {
        _handoffSheetSession.value = sessionKey
        requestHandoff(sessionKey)
    }

    fun closeHandoff() {
        _handoffSheetSession.value = null
        clearHandoff()
    }

    fun loadHistory() = controller.loadHistory()
    fun loadOlderHistory() = controller.loadOlderHistory()
    fun retryHistory() = controller.retryHistory()

    fun clearHandoff() {
        _handoffTarget.value = null
        controller.clearHandoff()
    }

    fun updatePairUriInput(value: String) {
        _pairUriInput.value = value
    }

    fun onDeepLinkReceived(rawUri: String) {
        if (isPairingLink(rawUri)) {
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
    fun cancelSteering(sessionKey: String) = controller.cancelSteering(sessionKey)
    fun requestSafeBrake(sessionKey: String, reason: String? = null) =
        controller.requestSafeBrake(sessionKey, reason)
    fun dismissCatchUpDigest() = controller.dismissCatchUpDigest()
    fun clearInboxNotice() = controller.clearInboxNotice()

    /** [onLaunched] runs only when the computer took it; otherwise [handoffError] says what is wrong. */
    fun launchRemotePlanHandoff(sessionKey: String, targetAgent: AgentKind, onLaunched: () -> Unit) {
        _handoffAttempt.value = HandoffAttempt(sessionKey, isPlan = true)
        controller.launchRemotePlanHandoff(sessionKey, targetAgent)
        viewModelScope.launch {
            handoffBusy.first { !it }
            if (handoffError.value == null) onLaunched()
        }
    }

    internal fun messageDraft(sessionKey: String): MessageDraft? = messageDrafts[sessionKey]

    internal fun editMessage(sessionKey: String, text: String, kind: MessageBoxKind) {
        val draft = messageDrafts[sessionKey].edited(text, kind)
        if (draft == null) messageDrafts.remove(sessionKey) else messageDrafts[sessionKey] = draft
    }

    /** Sends a note or a reply, whatever [box] is for. Text that did not arrive comes back. */
    fun sendMessage(sessionKey: String, box: MessageBox, text: String, onDelivered: () -> Unit) {
        val mode = box.noteMode
        clearActionError()
        messageDrafts.remove(sessionKey)
        val isOnItsWay = when {
            box.kind == MessageBoxKind.REPLY -> controller.replyIdleSession(sessionKey, text)
            mode != null -> controller.enqueueSteering(sessionKey, mode, text)
            else -> false
        }
        // Another message was still on its way, so this one never left.
        if (!isOnItsWay) {
            editMessage(sessionKey, text, box.kind)
            return
        }
        viewModelScope.launch {
            steeringBusy.first { !it }
            if (controller.messageDelivered.value) {
                onDelivered()
            } else if (sessionKey !in messageDrafts) {
                editMessage(sessionKey, text, box.kind)
            }
        }
    }

    suspend fun fetchFilePreview(
        sessionKey: String,
        path: String,
        mode: String = "auto",
    ): FilePreviewResult = controller.fetchFilePreviewWithImage(sessionKey, path, mode)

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
                controller.reportActionError(app.getString(R.string.error_read_image))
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
                controller.reportActionError(getApplication<Application>().getString(R.string.error_prepare_image))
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


    fun pairWithUri(rawUri: String, onSuccess: () -> Unit = {}) {
        if (_pairingBusy.value) return
        _pairingBusy.value = true
        _pairingError.value = null
        val deviceName = "${Build.MANUFACTURER} ${Build.MODEL}".trim().ifBlank { "Android" }
        viewModelScope.launch {
            val result = controller.pairWithUri(rawUri, deviceName, "android")
            _pairingBusy.value = false
            result.onSuccess {
                _pairUriInput.value = ""
                notifier.reset()
                runtime.fetchInitialFcmTokenIfConfigured()
                onSuccess()
            }.onFailure { err ->
                _pairingError.value = err.message ?: getApplication<Application>().getString(R.string.error_pairing)
            }
        }
    }

    override fun onCleared() {
        lanDiscovery.stop()
        super.onCleared()
    }
}
