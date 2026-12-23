package dev.herdall.android.ui.common

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.coerceAtMost
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.herdall.android.ui.theme.herdallColors
import dev.herdall.shared.model.InboxSection

/** The size of a state mark: 20 dp at the default text size, a bit larger with larger text. */
@Composable
fun markSize(): Dp = with(LocalDensity.current) { 20.sp.toDp() }.coerceAtMost(32.dp)

/**
 * The state of a session as a shape: circle with "!", square with "x", dot, open ring, check.
 * Decorative for TalkBack because every row starts with the state word.
 */
@Composable
fun StateMark(section: InboxSection, modifier: Modifier = Modifier, size: Dp = markSize()) {
    val colors = herdallColors
    val quiet = MaterialTheme.colorScheme.onSurfaceVariant
    val primary = MaterialTheme.colorScheme.primary
    val turn = if (section == InboxSection.WORKING) rememberRingAngle() else 0f
    Canvas(modifier.size(size)) {
        when (section) {
            InboxSection.NEEDS_YOU -> {
                drawCircle(colors.ask, radius = this.size.minDimension * 0.47f)
                exclamation(colors.onAsk)
            }
            InboxSection.FAILED -> {
                val side = this.size.minDimension * 0.88f
                val inset = (this.size.minDimension - side) / 2f
                drawRoundRect(
                    color = colors.fail,
                    topLeft = Offset(inset, inset),
                    size = Size(side, side),
                    cornerRadius = CornerRadius(side * 0.24f),
                )
                cross(colors.onFail)
            }
            InboxSection.DONE -> drawCircle(primary, radius = this.size.minDimension * 0.29f)
            InboxSection.WORKING -> openRing(quiet, turn)
            InboxSection.EARLIER -> check(quiet)
        }
    }
}

@Composable
private fun rememberRingAngle(): Float {
    if (rememberReducedMotion()) return 0f
    val transition = rememberInfiniteTransition(label = "working")
    val angle by transition.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(tween(2_400, easing = LinearEasing), RepeatMode.Restart),
        label = "ring",
    )
    return angle
}

private fun DrawScope.exclamation(color: Color) {
    val u = size.minDimension / 20f
    drawLine(color, Offset(10f * u, 5.4f * u), Offset(10f * u, 10.8f * u), 2.2f * u, StrokeCap.Round)
    drawCircle(color, radius = 1.3f * u, center = Offset(10f * u, 14.4f * u))
}

private fun DrawScope.cross(color: Color) {
    val u = size.minDimension / 20f
    drawLine(color, Offset(7f * u, 7f * u), Offset(13f * u, 13f * u), 2f * u, StrokeCap.Round)
    drawLine(color, Offset(13f * u, 7f * u), Offset(7f * u, 13f * u), 2f * u, StrokeCap.Round)
}

private fun DrawScope.openRing(color: Color, angle: Float) {
    val u = size.minDimension / 20f
    val inset = 3f * u
    rotate(angle) {
        drawArc(
            color = color,
            startAngle = 20f,
            sweepAngle = 280f,
            useCenter = false,
            topLeft = Offset(inset, inset),
            size = Size(size.width - 2 * inset, size.height - 2 * inset),
            style = Stroke(width = 2f * u, cap = StrokeCap.Round),
        )
    }
}

private fun DrawScope.check(color: Color) {
    val u = size.minDimension / 20f
    val path = Path().apply {
        moveTo(4.5f * u, 10.6f * u)
        lineTo(8.4f * u, 14.4f * u)
        lineTo(15.5f * u, 6.2f * u)
    }
    drawPath(path, color, style = Stroke(width = 2f * u, cap = StrokeCap.Round, join = StrokeJoin.Round))
}

enum class StepState { DONE, ACTIVE, PENDING, FAILED }

/** A step in a plan: check, dot, cross, or nothing for what has not started. */
@Composable
fun StepMark(state: StepState, modifier: Modifier = Modifier, size: Dp = markSize()) {
    val quiet = MaterialTheme.colorScheme.onSurfaceVariant
    val strong = MaterialTheme.colorScheme.onSurface
    val fail = herdallColors.fail
    Canvas(modifier.size(size)) {
        when (state) {
            StepState.DONE -> check(quiet)
            StepState.ACTIVE -> drawCircle(strong, radius = this.size.minDimension * 0.2f)
            StepState.FAILED -> cross(fail)
            StepState.PENDING -> drawCircle(quiet, radius = this.size.minDimension * 0.1f)
        }
    }
}
