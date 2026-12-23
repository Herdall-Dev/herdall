package dev.herdall.android.ui.theme

import android.app.Activity
import android.app.UiModeManager
import android.content.Context
import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat

/**
 * The colours Material 3 has no role for. State colours are fixed on purpose: dynamic colour could
 * turn "needs you" blue. Every state colour is used together with a shape and a word.
 */
@Immutable
data class HerdallColors(
    /** Rows and groups that sit on the background. */
    val card: Color,
    /** Fill of the "needs you" circle and of a low limit bar. */
    val ask: Color,
    /** The "!" on [ask]. */
    val onAsk: Color,
    /** Text about something that needs attention. */
    val askText: Color,
    /** Fill of the "failed" square and text about failures and risks. */
    val fail: Color,
    /** The "x" on [fail]. */
    val onFail: Color,
    /** Text buttons and links; readable on the background and on cards. */
    val link: Color,
    val added: Color,
    val addedBackground: Color,
    val removedBackground: Color,
)

private val LightColors = HerdallColors(
    card = Color(0xFFFFFFFF),
    ask = Color(0xFFF5A30A),
    onAsk = Color(0xFF1C1C1E),
    askText = Color(0xFF8F4A00),
    fail = Color(0xFFC4271B),
    onFail = Color(0xFFFFFFFF),
    link = Color(0xFF0A5BC4),
    added = Color(0xFF1A7F37),
    addedBackground = Color(0xFFE3F5E6),
    removedBackground = Color(0xFFFDEAEA),
)

private val DarkColors = HerdallColors(
    card = Color(0xFF1F2024),
    ask = Color(0xFFF7B32B),
    onAsk = Color(0xFF1C1C1E),
    askText = Color(0xFFFFBF52),
    fail = Color(0xFFFF7B70),
    onFail = Color(0xFF111215),
    link = Color(0xFF8FBFFF),
    added = Color(0xFF6FD587),
    addedBackground = Color(0xFF1D3524),
    removedBackground = Color(0xFF432526),
)

val LocalHerdallColors = staticCompositionLocalOf { LightColors }

/** Shorthand next to `MaterialTheme.colorScheme`. */
val herdallColors: HerdallColors
    @Composable get() = LocalHerdallColors.current

private fun lightScheme(highContrast: Boolean): ColorScheme {
    val text = Color(0xFF1C1C1E)
    val quiet = if (highContrast) Color(0xFF3A3A41) else Color(0xFF5F5F67)
    val high = Color(0xFFE2E3E9)
    return lightColorScheme(
        primary = Color(0xFF0A63D1),
        onPrimary = Color.White,
        primaryContainer = Color(0xFFD9E7FB),
        onPrimaryContainer = Color(0xFF06336C),
        secondary = quiet,
        onSecondary = Color.White,
        secondaryContainer = high,
        onSecondaryContainer = text,
        tertiary = Color(0xFF0A63D1),
        onTertiary = Color.White,
        background = Color(0xFFF0F0F4),
        onBackground = text,
        surface = Color(0xFFF0F0F4),
        onSurface = text,
        surfaceVariant = high,
        onSurfaceVariant = quiet,
        surfaceTint = Color(0xFFF0F0F4),
        surfaceContainerLowest = Color.White,
        surfaceContainerLow = Color(0xFFF0F0F4),
        surfaceContainer = Color.White,
        surfaceContainerHigh = Color.White,
        surfaceContainerHighest = high,
        inverseSurface = Color(0xFF2C2D32),
        inverseOnSurface = Color(0xFFF3F3F4),
        inversePrimary = Color(0xFF8FBFFF),
        error = Color(0xFFC4271B),
        onError = Color.White,
        errorContainer = Color(0xFFFDEAEA),
        onErrorContainer = Color(0xFF7A150D),
        outline = quiet,
        outlineVariant = if (highContrast) Color(0xFF8B8B94) else Color(0xFFD5D6DD),
    )
}

private fun darkScheme(highContrast: Boolean): ColorScheme {
    val text = Color(0xFFF3F3F4)
    val quiet = if (highContrast) Color(0xFFD3D3DA) else Color(0xFFA9A9B1)
    val high = Color(0xFF303137)
    return darkColorScheme(
        primary = Color(0xFF1F6FD6),
        onPrimary = Color.White,
        primaryContainer = Color(0xFF17375F),
        onPrimaryContainer = Color(0xFFD9E7FB),
        secondary = quiet,
        onSecondary = Color(0xFF111215),
        secondaryContainer = high,
        onSecondaryContainer = text,
        tertiary = Color(0xFF8FBFFF),
        onTertiary = Color(0xFF111215),
        background = Color(0xFF111215),
        onBackground = text,
        surface = Color(0xFF111215),
        onSurface = text,
        surfaceVariant = high,
        onSurfaceVariant = quiet,
        surfaceTint = Color(0xFF111215),
        surfaceContainerLowest = Color(0xFF0B0C0E),
        surfaceContainerLow = Color(0xFF16171A),
        surfaceContainer = Color(0xFF26272C),
        surfaceContainerHigh = Color(0xFF26272C),
        surfaceContainerHighest = high,
        inverseSurface = Color(0xFFE6E6EA),
        inverseOnSurface = Color(0xFF1C1C1E),
        inversePrimary = Color(0xFF0A5BC4),
        error = Color(0xFFFF7B70),
        onError = Color(0xFF111215),
        errorContainer = Color(0xFF432526),
        onErrorContainer = Color(0xFFFFD9D5),
        outline = quiet,
        outlineVariant = if (highContrast) Color(0xFF7B7C85) else Color(0xFF3A3B42),
    )
}

/** Roboto at calm weights and without letter spacing. Every size is in `sp`. */
private val HerdallTypography = Typography().let { base ->
    fun TextStyle.set(size: Int, line: Int, weight: FontWeight = FontWeight.Normal) =
        copy(fontSize = size.sp, lineHeight = line.sp, fontWeight = weight, letterSpacing = 0.sp)
    Typography(
        displayLarge = base.displayLarge,
        displayMedium = base.displayMedium,
        displaySmall = base.displaySmall,
        headlineLarge = base.headlineLarge.set(32, 40),
        headlineMedium = base.headlineMedium.set(28, 36),
        headlineSmall = base.headlineSmall.set(22, 28),
        titleLarge = base.titleLarge.set(20, 26, FontWeight.Medium),
        titleMedium = base.titleMedium.set(16, 24, FontWeight.Medium),
        titleSmall = base.titleSmall.set(14, 20, FontWeight.Medium),
        bodyLarge = base.bodyLarge.set(16, 24),
        bodyMedium = base.bodyMedium.set(15, 21),
        bodySmall = base.bodySmall.set(13, 18),
        labelLarge = base.labelLarge.set(16, 22, FontWeight.Medium),
        labelMedium = base.labelMedium.set(14, 20, FontWeight.Medium),
        labelSmall = base.labelSmall.set(12, 16, FontWeight.Medium),
    )
}

/** Code, commands and paths. */
val CodeTextStyle = TextStyle(
    fontFamily = FontFamily.Monospace,
    fontSize = 14.sp,
    lineHeight = 22.sp,
    letterSpacing = 0.sp,
    // Every line is its own text; without this each one would be cut down to the height of its letters.
    lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
)

@Composable
private fun rememberHighContrast(): Boolean {
    val context = LocalContext.current
    return remember(context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) return@remember false
        val manager = context.getSystemService(Context.UI_MODE_SERVICE) as? UiModeManager
        (manager?.contrast ?: 0f) >= 0.5f
    }
}

@Composable
fun HerdallTheme(content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val highContrast = rememberHighContrast()
    val scheme = remember(dark, highContrast) { if (dark) darkScheme(highContrast) else lightScheme(highContrast) }
    val view = LocalView.current
    if (!view.isInEditMode) {
        SideEffect {
            val window = (view.context as? Activity)?.window ?: return@SideEffect
            WindowCompat.getInsetsController(window, view).apply {
                isAppearanceLightStatusBars = !dark
                isAppearanceLightNavigationBars = !dark
            }
        }
    }
    CompositionLocalProvider(LocalHerdallColors provides if (dark) DarkColors else LightColors) {
        MaterialTheme(colorScheme = scheme, typography = HerdallTypography, content = content)
    }
}
