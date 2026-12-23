package dev.herdall.shared.model

import dev.herdall.shared.relay.Base64Url

/** The daemon's `MAX_PREVIEW_IMAGE_BYTES`. */
private const val MAX_IMAGE_BYTES = 5L * 1024 * 1024
private const val MAX_IMAGE_SIDE = 65_535
private const val MAX_IMAGE_PIXELS = 100_000_000L

/**
 * A whole image from the computer, not decoded. [width] and [height] come from the file's header, for
 * the text alternative and to choose a sample size; a photo that is stored turned may show them
 * swapped. Decode it to about screen size, off the main thread.
 */
class PreviewImage(
    /** `image/png`, `image/jpeg`, `image/gif` or `image/webp`. */
    val mediaType: String,
    val bytes: ByteArray,
    val width: Int,
    val height: Int,
)

/** [image] is only set when [response] is ok and the file is an image; then there is no text and no diff. */
class FilePreviewResult(
    val response: FilePreviewResponse,
    val image: PreviewImage? = null,
)

/** Error codes that only the phone finds out. The others are in `src/file_preview.rs`. */
object PreviewImageError {
    /** The image is there, but its data makes no sense. */
    const val DAMAGED = "image_damaged"

    /** Small as a file, but too many pixels to open safely. */
    const val TOO_MANY_PIXELS = "image_too_many_pixels"
}

/**
 * Asks for an image part by part. [fetch] gets the offset and the tag of the first part. When the file
 * changes in between it starts again once and then gives up with `file_changed`.
 */
internal suspend fun loadPreview(
    fetch: suspend (offset: Long, tag: String?) -> FilePreviewResponse,
): FilePreviewResult {
    var last = FilePreviewResponse()
    repeat(2) {
        val first = fetch(0L, null)
        last = first
        var part = first.image
        if (!first.ok || part == null) return FilePreviewResult(first)
        val total = part.totalBytes
        if (total > MAX_IMAGE_BYTES) return first.failed("image_too_large")
        if (total <= 0L) return first.failed(PreviewImageError.DAMAGED)
        val tag = part.tag
        val bytes = ByteArray(total.toInt())
        var filled = 0
        while (part != null && part.tag == tag && part.totalBytes == total) {
            val data = Base64Url.decode(part.data.trimEnd('=').replace('+', '-').replace('/', '_'))
            if (part.offset != filled.toLong() || data == null || data.isEmpty() || data.size > bytes.size - filled) {
                return first.failed(PreviewImageError.DAMAGED)
            }
            data.copyInto(bytes, filled)
            filled += data.size
            if (filled == bytes.size) return first.withImage(part.mediaType, bytes)
            val next = fetch(filled.toLong(), tag)
            if (!next.ok && next.errorCode != "file_changed") return FilePreviewResult(next)
            part = next.image
        }
    }
    return last.failed("file_changed")
}

private fun FilePreviewResponse.withImage(mediaType: String, bytes: ByteArray): FilePreviewResult {
    val (width, height) = imageSize(bytes) ?: return failed(PreviewImageError.DAMAGED)
    if (width <= 0 || height <= 0) return failed(PreviewImageError.DAMAGED)
    if (width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE || width.toLong() * height > MAX_IMAGE_PIXELS) {
        return failed(PreviewImageError.TOO_MANY_PIXELS)
    }
    return FilePreviewResult(copy(image = null), PreviewImage(mediaType, bytes, width, height))
}

private fun FilePreviewResponse.failed(code: String) = FilePreviewResult(
    copy(ok = false, availableModes = emptyList(), errorCode = code, errorMessage = null, image = null),
)

/** Width and height from the header of a PNG, JPEG, GIF or WebP; null when it cannot be read. */
internal fun imageSize(bytes: ByteArray): Pair<Int, Int>? {
    fun at(index: Int) = bytes[index].toInt() and 0xFF
    fun text(index: Int, value: String) =
        bytes.size >= index + value.length && value.indices.all { at(index + it) == value[it].code }
    fun big16(index: Int) = (at(index) shl 8) or at(index + 1)
    fun little16(index: Int) = at(index) or (at(index + 1) shl 8)
    fun big32(index: Int) = (big16(index) shl 16) or big16(index + 2)
    fun little24(index: Int) = little16(index) or (at(index + 2) shl 16)

    return when {
        text(1, "PNG") -> if (bytes.size >= 24) big32(16) to big32(20) else null
        text(0, "GIF8") -> if (bytes.size >= 10) little16(6) to little16(8) else null
        text(0, "RIFF") && text(8, "WEBP") -> when {
            bytes.size < 30 -> null
            text(12, "VP8X") -> little24(24) + 1 to little24(27) + 1
            text(12, "VP8L") -> {
                val bits = little16(21) or (little16(23) shl 16)
                (bits and 0x3FFF) + 1 to ((bits ushr 14) and 0x3FFF) + 1
            }
            text(12, "VP8 ") -> (little16(26) and 0x3FFF) to (little16(28) and 0x3FFF)
            else -> null
        }
        bytes.size > 2 && at(0) == 0xFF && at(1) == 0xD8 -> {
            var index = 2
            var size: Pair<Int, Int>? = null
            while (size == null && index + 9 <= bytes.size && at(index) == 0xFF) {
                val marker = at(index + 1)
                when {
                    // Fill bytes before a marker.
                    marker == 0xFF -> index += 1
                    marker in 0xC0..0xCF && marker != 0xC4 && marker != 0xC8 && marker != 0xCC ->
                        size = big16(index + 7) to big16(index + 5)
                    marker == 0xD9 || marker == 0xDA -> return null
                    else -> index += 2 + big16(index + 2)
                }
            }
            size
        }
        else -> null
    }
}
