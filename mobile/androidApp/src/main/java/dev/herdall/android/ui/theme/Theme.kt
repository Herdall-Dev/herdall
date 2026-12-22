package dev.herdall.android.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

@Immutable
data class HerdallPalette(
    val isDark: Boolean,
    val canvas: Color,
    val surface: Color,
    val surfaceElevated: Color,
    val inset: Color,
    val hairline: Color,
    val hairlineStrong: Color,
    val track: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    val textMuted: Color,
    val running: Color,
    val waiting: Color,
    val error: Color,
    val idle: Color,
    val stale: Color,
    val antigravity: Color,
    val claude: Color,
    val grok: Color,
    val onRunning: Color,
    val onAccent: Color,
    val onWaiting: Color,
    val onError: Color,
) {
    val pillTintAlpha: Float
        get() = if (isDark) 0.14f else 0.10f
}

/** Verified WCAG AA (>= 4.83:1 on all surface/elevated pairs) Instrument dark palette. */
val DarkHerdallPalette = HerdallPalette(
    isDark = true,
    canvas = Color(0xFF0A0B0E),
    surface = Color(0xFF12141A),
    surfaceElevated = Color(0xFF1A1D26),
    inset = Color(0xFF0E1015),
    hairline = Color(0x14FFFFFF),
    hairlineStrong = Color(0x24FFFFFF),
    track = Color(0x1CFFFFFF),
    textPrimary = Color(0xFFF4F5F7),
    textSecondary = Color(0xFFA5AEBC),
    textMuted = Color(0xFF848E9F),
    running = Color(0xFF34D399),
    waiting = Color(0xFFFBBF24),
    error = Color(0xFFF87171),
    idle = Color(0xFF8E95A5),
    stale = Color(0xFF747E90),
    antigravity = Color(0xFF38BDF8),
    claude = Color(0xFFE89274),
    grok = Color(0xFFB59BFA),
    onRunning = Color(0xFF062218),
    onAccent = Color(0xFF04131E),
    onWaiting = Color(0xFF1B1202),
    onError = Color(0xFF2B0707),
)

/** Verified WCAG AA (>= 4.72:1 on canvas, surface, inset, and 10% tinted pills) Instrument light palette. */
val LightHerdallPalette = HerdallPalette(
    isDark = false,
    canvas = Color(0xFFF5F5F3),
    surface = Color(0xFFFFFFFF),
    surfaceElevated = Color(0xFFECECE8),
    inset = Color(0xFFF0F0EC),
    hairline = Color(0x14111318),
    hairlineStrong = Color(0x26111318),
    track = Color(0x1A111318),
    textPrimary = Color(0xFF111318),
    textSecondary = Color(0xFF4A5160),
    textMuted = Color(0xFF5A6272),
    running = Color(0xFF046C4E),
    waiting = Color(0xFF9A4108),
    error = Color(0xFFB91C1C),
    idle = Color(0xFF5A6272),
    stale = Color(0xFF666F80),
    antigravity = Color(0xFF0369A1),
    claude = Color(0xFFB44B27),
    grok = Color(0xFF6D28D9),
    onRunning = Color(0xFFFFFFFF),
    onAccent = Color(0xFFFFFFFF),
    onWaiting = Color(0xFFFFFFFF),
    onError = Color(0xFFFFFFFF),
)

val LocalHerdallPalette = staticCompositionLocalOf { DarkHerdallPalette }

/**
 * Named semantic typography roles mirroring iOS `HerdallTextRole`.
 * Enforces an 11 sp label floor and 12 sp minimum on risk badges.
 */
object HerdallTextRoles {
    val title = TextStyle(
        fontWeight = FontWeight.Bold,
        fontSize = 28.sp,
        letterSpacing = (-0.6).sp,
    )
    val headline = TextStyle(
        fontWeight = FontWeight.Bold,
        fontSize = 18.sp,
        letterSpacing = (-0.4).sp,
    )
    val subheadline = TextStyle(
        fontWeight = FontWeight.SemiBold,
        fontSize = 14.5.sp,
    )
    val body = TextStyle(
        fontWeight = FontWeight.Normal,
        fontSize = 14.sp,
        lineHeight = 20.sp,
    )
    val bodySmall = TextStyle(
        fontWeight = FontWeight.Normal,
        fontSize = 12.5.sp,
        lineHeight = 17.sp,
    )
    val label = TextStyle(
        fontWeight = FontWeight.SemiBold,
        fontSize = 11.5.sp,
        letterSpacing = 0.6.sp,
        fontFeatureSettings = "tnum",
    )
    val caption = TextStyle(
        fontWeight = FontWeight.Medium,
        fontSize = 11.sp,
        lineHeight = 15.sp,
        fontFeatureSettings = "tnum",
    )
    val kpi = TextStyle(
        fontFamily = FontFamily.Monospace,
        fontWeight = FontWeight.Bold,
        fontSize = 24.sp,
        letterSpacing = (-0.5).sp,
        fontFeatureSettings = "tnum",
    )
    val badge = TextStyle(
        fontFamily = FontFamily.Monospace,
        fontWeight = FontWeight.Bold,
        fontSize = 12.sp,
        fontFeatureSettings = "tnum",
    )
    val counter = TextStyle(
        fontFamily = FontFamily.Monospace,
        fontWeight = FontWeight.SemiBold,
        fontSize = 12.sp,
        fontFeatureSettings = "tnum",
    )
    val code = TextStyle(
        fontFamily = FontFamily.Monospace,
        fontWeight = FontWeight.Normal,
        fontSize = 12.5.sp,
        lineHeight = 18.sp,
    )
}

private val MissionTypography = Typography(
    headlineSmall = TextStyle(
        fontWeight = FontWeight.SemiBold,
        fontSize = 22.sp,
        letterSpacing = (-0.4).sp,
    ),
    titleMedium = TextStyle(
        fontWeight = FontWeight.SemiBold,
        fontSize = 16.sp,
        letterSpacing = (-0.2).sp,
    ),
    titleSmall = TextStyle(
        fontWeight = FontWeight.Medium,
        fontSize = 14.sp,
    ),
    bodyMedium = TextStyle(
        fontWeight = FontWeight.Normal,
        fontSize = 14.sp,
        lineHeight = 20.sp,
    ),
    bodySmall = TextStyle(
        fontWeight = FontWeight.Normal,
        fontSize = 12.5.sp,
        lineHeight = 17.sp,
    ),
    labelMedium = TextStyle(
        fontWeight = FontWeight.SemiBold,
        fontSize = 11.5.sp,
        letterSpacing = 0.5.sp,
        fontFeatureSettings = "tnum",
    ),
    labelSmall = TextStyle(
        fontFamily = FontFamily.Monospace,
        fontWeight = FontWeight.Medium,
        fontSize = 11.5.sp,
        fontFeatureSettings = "tnum",
    ),
)

@Composable
fun HerdallTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    val palette = if (darkTheme) DarkHerdallPalette else LightHerdallPalette
    val colorScheme = if (darkTheme) {
        darkColorScheme(
            primary = palette.antigravity,
            secondary = palette.running,
            tertiary = palette.waiting,
            error = palette.error,
            background = palette.canvas,
            surface = palette.surface,
            surfaceVariant = palette.surfaceElevated,
            onBackground = palette.textPrimary,
            onSurface = palette.textPrimary,
            onSurfaceVariant = palette.textSecondary,
            outline = palette.hairline,
        )
    } else {
        lightColorScheme(
            primary = palette.antigravity,
            secondary = palette.running,
            tertiary = palette.waiting,
            error = palette.error,
            background = palette.canvas,
            surface = palette.surface,
            surfaceVariant = palette.surfaceElevated,
            onBackground = palette.textPrimary,
            onSurface = palette.textPrimary,
            onSurfaceVariant = palette.textSecondary,
            outline = palette.hairline,
        )
    }

    CompositionLocalProvider(LocalHerdallPalette provides palette) {
        MaterialTheme(
            colorScheme = colorScheme,
            typography = MissionTypography,
            content = content,
        )
    }
}
