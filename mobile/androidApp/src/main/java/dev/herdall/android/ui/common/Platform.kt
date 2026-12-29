package dev.herdall.android.ui.common

import android.app.Activity
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.PersistableBundle
import android.provider.Settings
import android.text.format.DateFormat
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.core.net.toUri
import dev.herdall.android.R
import dev.herdall.shared.model.LimitAdvice
import dev.herdall.shared.model.TransportKind
import kotlinx.coroutines.delay
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

/** True when the user switched animations off in the system settings. */
@Composable
fun rememberReducedMotion(): Boolean {
    val context = LocalContext.current
    return remember(context) {
        runCatching {
            Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
        }.getOrDefault(false)
    }
}

/** The current time, updated every [periodMs]. */
@Composable
fun rememberNow(periodMs: Long = 1_000L): Long {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(periodMs) {
        while (true) {
            now = System.currentTimeMillis()
            delay(periodMs)
        }
    }
    return now
}

/** From here on text is so large that side by side buttons and floating bars stop working. */
@Composable
fun isLargeText(): Boolean = LocalConfiguration.current.fontScale >= 1.5f

fun copyToClipboard(context: Context, label: String, text: String) {
    val manager = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return
    val clip = ClipData.newPlainText(label, text)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        // Work text does not belong in the clipboard preview over other apps.
        clip.description.extras = PersistableBundle().apply {
            putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true)
        }
    }
    manager.setPrimaryClip(clip)
}

fun readClipboard(context: Context): String? {
    val manager = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return null
    return manager.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString()?.trim()
}

/** Opens an already validated `https://` address in the app for it or the browser. False when there is neither. */
fun openExternalUrl(context: Context, url: String): Boolean {
    val intent = Intent(Intent.ACTION_VIEW, url.toUri()).apply {
        addCategory(Intent.CATEGORY_BROWSABLE)
        if (context !is Activity) addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    return runCatching { context.startActivity(intent) }.isSuccess
}

fun shareText(context: Context, title: String, text: String) {
    val send = Intent(Intent.ACTION_SEND).apply {
        type = "text/plain"
        putExtra(Intent.EXTRA_TEXT, text)
    }
    runCatching { context.startActivity(Intent.createChooser(send, title)) }
}

fun openAppSettings(context: Context) {
    val intent = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
    runCatching { context.startActivity(intent) }
}

fun openNotificationSettings(context: Context) {
    val intent = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
        .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
    runCatching { context.startActivity(intent) }
}

/** Times and days in the words of the device: its language and its 12 or 24 hour clock. */
object ClockText {
    private const val HALF_DAY_MS = 12L * 60L * 60L * 1000L
    private const val WEEK_MS = 6L * 24L * 60L * 60L * 1000L

    private fun locale(context: Context): Locale = context.resources.configuration.locales[0] ?: Locale.getDefault()

    fun time(context: Context, atMs: Long): String = DateFormat.getTimeFormat(context).format(Date(atMs))

    private fun pattern(context: Context, atMs: Long, skeleton: String): String {
        val locale = locale(context)
        return SimpleDateFormat(DateFormat.getBestDateTimePattern(locale, skeleton), locale).format(Date(atMs))
    }

    private fun dayDistance(atMs: Long, nowMs: Long): Int {
        fun dayStart(ms: Long) = Calendar.getInstance().apply {
            timeInMillis = ms
            set(Calendar.HOUR_OF_DAY, 12)
            set(Calendar.MINUTE, 0)
            set(Calendar.SECOND, 0)
            set(Calendar.MILLISECOND, 0)
        }.timeInMillis
        return Math.round((dayStart(atMs) - dayStart(nowMs)) / 86_400_000.0).toInt()
    }

    /** "Resets today at 16:40", "Resets Sunday at 09:00". */
    fun resetLine(context: Context, resetsAtMs: Long, nowMs: Long): String {
        val time = time(context, resetsAtMs)
        val day = resetDay(context, resetsAtMs, nowMs)
        return when {
            day == null -> context.getString(R.string.limits_resets_today, time)
            dayDistance(resetsAtMs, nowMs) == 1 -> context.getString(R.string.limits_resets_tomorrow, time)
            else -> context.getString(R.string.limits_resets_day, day, time)
        }
    }

    /** The day of a reset inside a sentence: null for today, "tomorrow", "Sunday" or "January 12". */
    fun resetDay(context: Context, resetsAtMs: Long, nowMs: Long): String? {
        val distance = dayDistance(resetsAtMs, nowMs)
        return when {
            distance <= 0 -> null
            distance == 1 -> context.getString(R.string.limits_tomorrow)
            else -> pattern(context, resetsAtMs, if (resetsAtMs - nowMs < WEEK_MS) "EEEE" else "MMMMd")
        }
    }

    /** "The limit resets at 16:40. ..." for the page of a stopped session. */
    fun limitSentence(context: Context, advice: LimitAdvice, nowMs: Long): String? {
        val resetsAt = advice.resetAtMs ?: return null
        return advice.sentence(resetDay(context, resetsAt, nowMs), time(context, resetsAt), nowMs)
    }

    /** What to do before a handoff, or null when the agent does not continue by itself. */
    fun limitHandoffWarning(context: Context, advice: LimitAdvice, nowMs: Long): String? {
        val resetsAt = advice.resetAtMs ?: return null
        return advice.handoffWarning(resetDay(context, resetsAt, nowMs), time(context, resetsAt))
    }

    /** "16:40", or "Fri 13:00" when that is more than twelve hours away. */
    fun shortReset(context: Context, resetsAtMs: Long, nowMs: Long): String {
        val time = time(context, resetsAtMs)
        return if (resetsAtMs - nowMs <= HALF_DAY_MS) time else "${pattern(context, resetsAtMs, "EEE")} $time"
    }

    /** "16:40:12" for the activity log, with the date when it was not today. */
    fun logTime(context: Context, atMs: Long, nowMs: Long): String {
        val skeleton = if (DateFormat.is24HourFormat(context)) "Hms" else "hms"
        val time = pattern(context, atMs, skeleton)
        return if (dayDistance(atMs, nowMs) == 0) time else "${pattern(context, atMs, "MMMd")}, $time"
    }
}

/** How the phone reaches the computer right now, as a sentence without a name in it. */
fun transportLine(context: Context, transport: TransportKind): String = context.getString(
    when (transport) {
        TransportKind.LAN, TransportKind.LOOPBACK -> R.string.connected_network
        TransportKind.TAILSCALE -> R.string.connected_tailscale
        TransportKind.RELAY -> R.string.connected_relay
    },
)
