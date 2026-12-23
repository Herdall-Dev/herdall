package dev.herdall.android.ui.preview

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dev.herdall.shared.model.FilePreviewResponse
import dev.herdall.shared.model.FilePreviewResult
import dev.herdall.shared.model.PreviewImage
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Holds one file while its page is open, so turning the phone does not fetch up to 5 MB again. It ends
 * with the page, and so does a download that is still running.
 */
internal class FilePreviewModel : ViewModel() {
    var response by mutableStateOf<FilePreviewResponse?>(null)
        private set
    var picture by mutableStateOf<Picture?>(null)
        private set
    var isLoading by mutableStateOf(true)
        private set

    private var wantedMode: String? = null
    private var job: Job? = null

    /** Nothing happens when [mode] is already shown, on its way, or went wrong. */
    fun show(
        mode: String,
        fetch: suspend (String) -> FilePreviewResult,
        decode: (PreviewImage) -> DecodedImage,
    ) {
        if (mode == wantedMode) return
        wantedMode = mode
        job?.cancel()
        val current = response
        if (current != null && current.ok && current.activeMode.equals(mode, ignoreCase = true)) {
            isLoading = false
            return
        }
        isLoading = true
        job = viewModelScope.launch {
            // An image is put together from Base64 parts and decoded; none of that on the main thread.
            val (answer, decoded) = withContext(Dispatchers.Default) {
                val result = try {
                    fetch(mode)
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) {
                    FilePreviewResult(FilePreviewResponse(ok = false, errorCode = "offline"))
                }
                result.response to result.image?.let(decode)
            }
            response = if (decoded is DecodedImage.Failed) {
                answer.copy(ok = false, errorCode = decoded.errorCode)
            } else {
                answer
            }
            picture = (decoded as? DecodedImage.Ready)?.picture
            isLoading = false
        }
    }

    /** Before the same is asked for again. */
    fun forget() {
        wantedMode = null
        response = null
        picture = null
        isLoading = true
    }
}
