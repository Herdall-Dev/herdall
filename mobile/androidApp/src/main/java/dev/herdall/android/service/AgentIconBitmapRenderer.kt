package dev.herdall.android.service

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RadialGradient
import android.graphics.Shader
import androidx.annotation.DrawableRes
import androidx.core.content.ContextCompat
import androidx.core.graphics.drawable.DrawableCompat
import dev.herdall.android.ui.components.agentBrandIconRes
import dev.herdall.shared.model.AgentKind
import dev.herdall.shared.model.AgentSurface
import java.util.concurrent.ConcurrentHashMap

/**
 * Renders branded circular 128x128px notification large-icon bitmaps from the app's
 * existing vector drawables (`res/drawable/ic_agent_*.xml`) with a dark obsidian gradient
 * and a 1.5px accent rim for crisp contrast on both Light and Dark Android notification shades.
 */
object AgentIconBitmapRenderer {
    private const val BADGE_SIZE_PX = 128
    private const val GLYPH_SIZE_PX = 66
    private const val RIM_STROKE_PX = 1.5f

    private val cache = ConcurrentHashMap<String, Bitmap>()

    fun render(
        context: Context,
        agentRaw: String?,
        surfaceRaw: String? = null,
        harnessName: String? = null,
    ): Bitmap? {
        val raw = agentRaw?.trim()?.lowercase()?.takeIf { it.isNotEmpty() } ?: return null
        val (kind, defaultSurface) = when (raw) {
            "cursor" -> AgentKind.GROK to AgentSurface.IDE
            else -> {
                val matched = AgentKind.entries.firstOrNull { it.wireName == raw } ?: return null
                matched to null
            }
        }
        val surface = parseSurface(surfaceRaw) ?: defaultSurface
        val effectiveHarness = harnessName?.trim()?.takeIf { it.isNotEmpty() }
            ?: if (raw == "cursor") "Cursor" else null
        return render(context, kind, surface, effectiveHarness)
    }

    fun render(
        context: Context,
        agent: AgentKind,
        surface: AgentSurface? = null,
        harnessName: String? = null,
    ): Bitmap? {
        val iconRes = agentBrandIconRes(agent = agent, surface = surface, harnessName = harnessName)
            ?: return null
        val accent = darkBrandAccentColor(agent)
        val cacheKey = "$iconRes:$accent"
        val appContext = context.applicationContext
        return cache.compute(cacheKey) { _, existing ->
            existing?.takeIf { !it.isRecycled } ?: renderBitmap(appContext, iconRes, accent)
        }
    }

    private fun renderBitmap(
        appContext: Context,
        @DrawableRes iconRes: Int,
        accent: Int,
    ): Bitmap? {
        val drawable = ContextCompat.getDrawable(appContext, iconRes)?.mutate() ?: return null
        val bmp = Bitmap.createBitmap(BADGE_SIZE_PX, BADGE_SIZE_PX, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bmp)
        val cx = BADGE_SIZE_PX / 2f
        val cy = BADGE_SIZE_PX / 2f
        val radius = BADGE_SIZE_PX / 2f

        // 1. Dark circular obsidian gradient (#161C24 -> #0E1218)
        val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            shader = LinearGradient(
                BADGE_SIZE_PX * 0.25f,
                0f,
                BADGE_SIZE_PX * 0.75f,
                BADGE_SIZE_PX.toFloat(),
                0xFF161C24.toInt(),
                0xFF0E1218.toInt(),
                Shader.TileMode.CLAMP,
            )
        }
        canvas.drawCircle(cx, cy, radius, bgPaint)

        // 2. Subtle brand radial wash (18% alpha)
        val accentWash = Color.argb(
            46,
            Color.red(accent),
            Color.green(accent),
            Color.blue(accent),
        )
        val washPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            shader = RadialGradient(
                cx,
                cy,
                radius * 0.92f,
                accentWash,
                Color.TRANSPARENT,
                Shader.TileMode.CLAMP,
            )
        }
        canvas.drawCircle(cx, cy, radius, washPaint)

        // 3. Centered 66x66px brand glyph tinted with dark-palette brand accent
        val inset = (BADGE_SIZE_PX - GLYPH_SIZE_PX) / 2
        DrawableCompat.setTint(drawable, accent)
        drawable.setBounds(inset, inset, inset + GLYPH_SIZE_PX, inset + GLYPH_SIZE_PX)
        drawable.draw(canvas)

        // 4. Crisp 1.5px accent @ 0.35 rim for separation on both Light & Dark notification shades
        val rimColor = Color.argb(
            (255 * 0.35f).toInt(),
            Color.red(accent),
            Color.green(accent),
            Color.blue(accent),
        )
        val rimPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = RIM_STROKE_PX
            color = rimColor
        }
        canvas.drawCircle(cx, cy, radius - (RIM_STROKE_PX / 2f), rimPaint)

        return bmp
    }

    internal fun parseSurface(raw: String?): AgentSurface? = when (raw?.trim()?.lowercase()) {
        "cli" -> AgentSurface.CLI
        "desktop" -> AgentSurface.DESKTOP
        "ide" -> AgentSurface.IDE
        "unknown" -> AgentSurface.UNKNOWN
        else -> null
    }

    private fun darkBrandAccentColor(agent: AgentKind): Int = when (agent) {
        AgentKind.ANTIGRAVITY, AgentKind.GEMINI -> 0xFF38BDF8.toInt()
        AgentKind.CLAUDE -> 0xFFE89274.toInt()
        AgentKind.GROK, AgentKind.OPENCODE -> 0xFFB59BFA.toInt()
        AgentKind.CODEX, AgentKind.WINDSURF, AgentKind.CUSTOM -> 0xFF34D399.toInt()
        AgentKind.CLINE -> 0xFFFBBF24.toInt()
    }
}
