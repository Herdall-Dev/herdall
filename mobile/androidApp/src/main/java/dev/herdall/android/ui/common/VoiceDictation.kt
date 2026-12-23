package dev.herdall.android.ui.common

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Mic
import androidx.compose.material.icons.outlined.StopCircle
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.core.content.ContextCompat
import dev.herdall.android.R
import dev.herdall.android.ui.theme.herdallColors

@Stable
class OnDeviceVoiceDictatorState(
    val isListening: Boolean,
    val errorMessage: String?,
    private val onToggle: (String) -> Unit,
    private val onStop: () -> Unit,
) {
    fun toggle(currentText: String) = onToggle(currentText)
    fun stop() = onStop()
}

/**
 * Strictly on-device Android speech dictation (API 31+ `SpeechRecognizer.createOnDeviceSpeechRecognizer`).
 * Fails closed on Android 10-11 or when offline speech packs are missing so audio never leaves the device.
 *
 * [owner] is what the words are for: a session, a request, a picture. When it changes, listening ends,
 * and words that were on their way still go to the field they were spoken for.
 */
@Composable
fun rememberOnDeviceVoiceDictator(
    owner: Any?,
    onTranscript: (String) -> Unit,
): OnDeviceVoiceDictatorState {
    val context = LocalContext.current
    val latestOnTranscript by rememberUpdatedState(onTranscript)
    var isListening by remember { mutableStateOf(false) }
    var errorMessage by remember(owner) { mutableStateOf<Int?>(null) }
    var pendingBasePrefix by remember(owner) { mutableStateOf<String?>(null) }
    var activeRecognizer by remember { mutableStateOf<SpeechRecognizer?>(null) }

    fun stopInternal() {
        val rec = activeRecognizer
        activeRecognizer = null
        if (rec != null) {
            runCatching { rec.stopListening() }
            runCatching { rec.cancel() }
            runCatching { rec.destroy() }
        }
        isListening = false
    }

    fun startOnDeviceInternal(basePrefix: String) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            errorMessage = R.string.dictation_old_android
            return
        }
        if (!SpeechRecognizer.isOnDeviceRecognitionAvailable(context)) {
            errorMessage = R.string.dictation_not_installed
            return
        }
        stopInternal()
        val recognizer = runCatching {
            SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
        }.getOrNull()
        if (recognizer == null) {
            errorMessage = R.string.dictation_not_installed
            return
        }

        val deliver = latestOnTranscript
        val emitCombined: (String) -> Unit = { spoken ->
            val trimmed = spoken.trim()
            if (trimmed.isNotEmpty()) {
                val combined = if (basePrefix.isEmpty()) trimmed else "$basePrefix $trimmed"
                deliver(combined)
            }
        }

        recognizer.setRecognitionListener(object : RecognitionListener {
            override fun onReadyForSpeech(params: Bundle?) {
                isListening = true
                errorMessage = null
            }
            override fun onBeginningOfSpeech() {}
            override fun onRmsChanged(rmsdB: Float) {}
            override fun onBufferReceived(buffer: ByteArray?) {}
            override fun onEndOfSpeech() {
                isListening = false
            }
            override fun onError(error: Int) {
                stopInternal()
                errorMessage = when (error) {
                    SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS ->
                        R.string.dictation_no_microphone
                    SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED,
                    SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE,
                    -> R.string.dictation_no_language
                    SpeechRecognizer.ERROR_NO_MATCH,
                    SpeechRecognizer.ERROR_SPEECH_TIMEOUT,
                    -> null
                    else -> R.string.dictation_stopped
                }
            }
            override fun onResults(results: Bundle?) {
                val spoken = results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()
                if (!spoken.isNullOrBlank()) emitCombined(spoken)
                stopInternal()
            }
            override fun onPartialResults(partialResults: Bundle?) {
                val spoken = partialResults?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()
                if (!spoken.isNullOrBlank()) emitCombined(spoken)
            }
            override fun onEvent(eventType: Int, params: Bundle?) {}
        })

        val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
            putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
            putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)
        }
        activeRecognizer = recognizer
        val started = runCatching {
            recognizer.startListening(intent)
            true
        }.getOrDefault(false)
        if (started) {
            isListening = true
            errorMessage = null
        } else {
            stopInternal()
            errorMessage = R.string.dictation_stopped
        }
    }

    val micPermissionLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.RequestPermission(),
    ) { granted ->
        val prefix = pendingBasePrefix
        pendingBasePrefix = null
        if (granted && prefix != null) {
            startOnDeviceInternal(prefix)
        } else if (!granted) {
            errorMessage = R.string.dictation_no_microphone
        }
    }

    DisposableEffect(owner) {
        onDispose { stopInternal() }
    }

    return OnDeviceVoiceDictatorState(
        isListening = isListening,
        errorMessage = errorMessage?.let { stringResource(it) },
        onToggle = { currentText ->
            if (isListening) {
                stopInternal()
                return@OnDeviceVoiceDictatorState
            }
            errorMessage = null
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
                errorMessage = R.string.dictation_old_android
                return@OnDeviceVoiceDictatorState
            }
            if (!SpeechRecognizer.isOnDeviceRecognitionAvailable(context)) {
                errorMessage = R.string.dictation_not_installed
                return@OnDeviceVoiceDictatorState
            }
            val basePrefix = currentText.trim()
            val hasMic = ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.RECORD_AUDIO,
            ) == PackageManager.PERMISSION_GRANTED
            if (hasMic) {
                startOnDeviceInternal(basePrefix)
            } else {
                pendingBasePrefix = basePrefix
                micPermissionLauncher.launch(Manifest.permission.RECORD_AUDIO)
            }
        },
        onStop = { stopInternal() },
    )
}

/** Starts and stops dictation. 48 dp target; the icon and the label change together. */
@Composable
fun VoiceDictationButton(
    voice: OnDeviceVoiceDictatorState,
    currentText: String,
    modifier: Modifier = Modifier,
) {
    IconButton(onClick = { voice.toggle(currentText) }, modifier = modifier) {
        Icon(
            imageVector = if (voice.isListening) Icons.Outlined.StopCircle else Icons.Outlined.Mic,
            contentDescription = stringResource(
                if (voice.isListening) R.string.dictation_stop else R.string.dictation_start,
            ),
            tint = if (voice.isListening) herdallColors.fail else MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
