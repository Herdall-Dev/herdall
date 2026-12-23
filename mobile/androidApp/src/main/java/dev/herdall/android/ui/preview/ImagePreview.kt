package dev.herdall.android.ui.preview

import android.app.ActivityManager
import android.content.Context
import android.graphics.ImageDecoder
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.center
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.util.lerp
import dev.herdall.android.R
import dev.herdall.shared.model.PreviewImage
import dev.herdall.shared.model.PreviewImageError
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import java.io.IOException
import java.nio.ByteBuffer
import kotlin.math.max
import kotlin.math.min

/** A decoded image. [width] and [height] are those of the file, already turned the right way up. */
internal class Picture(val bitmap: ImageBitmap, val width: Int, val height: Int, val isSeeThrough: Boolean)

internal sealed interface DecodedImage {
    class Ready(val picture: Picture) : DecodedImage
    class Failed(val errorCode: String) : DecodedImage
}

/** Longer sides are not safe to draw on every phone. */
private const val MAX_BITMAP_SIDE = 8_192

/** The power of two that brings an image down to about two screens of pixels, enough to zoom in. */
internal fun imageSampleSize(width: Int, height: Int, screenPixels: Long): Int {
    var sample = 1
    while (
        max(width, height) / sample > MAX_BITMAP_SIDE ||
        (width / sample).toLong() * (height / sample) > 2L * screenPixels
    ) {
        sample *= 2
    }
    return sample
}

/** Decodes to about the size of the screen. Not for the main thread. */
internal fun decodePreviewImage(context: Context, image: PreviewImage): DecodedImage {
    // Some files (interlaced PNG, lossless WebP) are unpacked in full before they are made smaller.
    val memory = ActivityManager.MemoryInfo()
    context.getSystemService(ActivityManager::class.java).getMemoryInfo(memory)
    if (4L * image.width * image.height > memory.availMem / 2) {
        return DecodedImage.Failed(PreviewImageError.TOO_MANY_PIXELS)
    }
    val screen = context.resources.displayMetrics
    return try {
        var width = image.width
        var height = image.height
        val bitmap = ImageDecoder.decodeBitmap(ImageDecoder.createSource(ByteBuffer.wrap(image.bytes))) { decoder, info, _ ->
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            width = info.size.width
            height = info.size.height
            decoder.setTargetSampleSize(
                imageSampleSize(width, height, screen.widthPixels.toLong() * screen.heightPixels),
            )
        }
        DecodedImage.Ready(Picture(bitmap.asImageBitmap(), width, height, bitmap.hasAlpha()))
    } catch (_: IOException) {
        DecodedImage.Failed(PreviewImageError.DAMAGED)
    } catch (_: OutOfMemoryError) {
        DecodedImage.Failed(PreviewImageError.TOO_MANY_PIXELS)
    }
}

/** How an image of [size] is shown in [view]: [fitted] at first, then up to [max] times that. */
internal class ImageFrame(size: Size, val view: Size, density: Float) {
    /** All of it, but a small icon is not blown up to the whole screen. */
    val fitted: Size

    /** What a double tap leads to: the whole width or height is used, and details can be read. */
    val close: Float
    val max: Float

    init {
        val fill = min(view.width / size.width, view.height / size.height)
        val scale = min(fill, density)
        fitted = size * scale
        val cover = max(view.width / fitted.width, view.height / fitted.height)
        close = if (fill / scale > 1.5f) fill / scale else max(2.5f, cover)
        max = 2f * close
    }
}

internal data class ImageZoom(val scale: Float = 1f, val offset: Offset = Offset.Zero) {
    /** Keeps the point under [around] in place, and the image inside [frame]. */
    fun moved(factor: Float, around: Offset, pan: Offset, frame: ImageFrame): ImageZoom {
        val next = (scale * factor).coerceIn(1f, frame.max)
        val center = around - frame.view.center
        val free = center + pan - (center - offset) * (next / scale)
        val x = max(0f, (frame.fitted.width * next - frame.view.width) / 2f)
        val y = max(0f, (frame.fitted.height * next - frame.view.height) / 2f)
        return ImageZoom(next, Offset(free.x.coerceIn(-x, x), free.y.coerceIn(-y, y)))
    }
}

/** The whole image, with pinch and double tap to come closer. An animation shows its first picture. */
@Composable
internal fun ImagePreview(picture: Picture, name: String, modifier: Modifier = Modifier) {
    val density = LocalDensity.current
    val description = stringResource(R.string.preview_image_spoken, name, picture.width, picture.height)
    val closer = stringResource(R.string.preview_zoom_in)
    val whole = stringResource(R.string.preview_zoom_out)
    // The page above it stays free; below, a zoomed image may run behind the navigation bar.
    BoxWithConstraints(
        modifier
            .fillMaxSize()
            .clipToBounds()
            .navigationBarsPadding(),
        contentAlignment = Alignment.Center,
    ) {
        val view = Size(constraints.maxWidth.toFloat(), constraints.maxHeight.toFloat())
        if (view.minDimension <= 0f) return@BoxWithConstraints
        val frame = remember(picture, view, density.density) {
            ImageFrame(Size(picture.width.toFloat(), picture.height.toFloat()), view, density.density)
        }
        var zoom by remember(frame) { mutableStateOf(ImageZoom()) }
        val scope = rememberCoroutineScope()
        val moving = remember { mutableStateOf<Job?>(null) }
        fun toggle(at: Offset): Boolean {
            val from = zoom
            val to = if (from.scale > 1f) ImageZoom() else from.moved(frame.close, at, Offset.Zero, frame)
            moving.value?.cancel()
            moving.value = scope.launch {
                animate(0f, 1f, animationSpec = tween(220)) { part, _ ->
                    zoom = ImageZoom(lerp(from.scale, to.scale, part), lerp(from.offset, to.offset, part))
                }
            }
            return true
        }
        Image(
            bitmap = picture.bitmap,
            contentDescription = description,
            contentScale = ContentScale.FillBounds,
            modifier = Modifier
                .pointerInput(frame) { detectTapGestures(onDoubleTap = { toggle(it) }) }
                .pointerInput(frame) {
                    detectTransformGestures { around, pan, factor, _ ->
                        moving.value?.cancel()
                        zoom = zoom.moved(factor, around, pan, frame)
                    }
                }
                .fillMaxSize()
                .semantics {
                    customActions = listOf(
                        CustomAccessibilityAction(if (zoom.scale > 1f) whole else closer) { toggle(view.center) },
                    )
                }
                .graphicsLayer {
                    scaleX = zoom.scale
                    scaleY = zoom.scale
                    translationX = zoom.offset.x
                    translationY = zoom.offset.y
                }
                .requiredSize(with(density) { frame.fitted.width.toDp() }, with(density) { frame.fitted.height.toDp() })
                // Black or white lettering on nothing would vanish on one of the two themes.
                .then(if (picture.isSeeThrough) Modifier.background(MaterialTheme.colorScheme.outline) else Modifier),
        )
    }
}
