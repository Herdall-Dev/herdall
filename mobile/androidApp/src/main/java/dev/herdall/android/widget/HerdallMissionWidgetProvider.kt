package dev.herdall.android.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.util.SizeF
import android.view.View
import android.widget.RemoteViews
import dev.herdall.android.MainActivity
import dev.herdall.android.R
import dev.herdall.android.service.AgentsGlance
import dev.herdall.android.ui.common.ClockText
import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.model.InboxSection
import dev.herdall.shared.model.LiveSurfaceProjector
import org.json.JSONArray
import org.json.JSONObject

internal data class WidgetRow(
    val section: InboxSection,
    /** The state as a word, for TalkBack. */
    val state: String,
    val line: String,
    val place: String,
    val link: String,
)

internal data class WidgetSnapshot(
    val hostName: String,
    val needsYou: Int,
    val failed: Int,
    val working: Int,
    val rows: List<WidgetRow>,
    /** The app only listens while it is open, so the widget says how old it is. */
    val savedAtMs: Long,
) {
    fun toJson(): String = JSONObject().apply {
        put("host", hostName)
        put("needs_you", needsYou)
        put("failed", failed)
        put("working", working)
        put("saved_at", savedAtMs)
        put(
            "rows",
            JSONArray().apply {
                rows.forEach {
                    put(
                        JSONObject()
                            .put("section", it.section.name)
                            .put("state", it.state)
                            .put("line", it.line)
                            .put("place", it.place)
                            .put("link", it.link),
                    )
                }
            },
        )
    }.toString()

    companion object {
        fun fromJson(raw: String): WidgetSnapshot? = runCatching {
            val root = JSONObject(raw)
            val rows = root.getJSONArray("rows")
            WidgetSnapshot(
                hostName = root.getString("host"),
                needsYou = root.getInt("needs_you"),
                failed = root.getInt("failed"),
                working = root.getInt("working"),
                savedAtMs = root.getLong("saved_at"),
                rows = List(rows.length()) { index ->
                    val row = rows.getJSONObject(index)
                    WidgetRow(
                        section = InboxSection.valueOf(row.getString("section")),
                        state = row.getString("state"),
                        line = row.getString("line"),
                        place = row.getString("place"),
                        link = row.getString("link"),
                    )
                },
            )
        }.getOrNull()
    }
}

/** The last state the widget was given. Kept so it can be drawn again without a connection. */
object HerdallWidgetStore {
    private const val PREFS = "herdall_widget_v2"
    private const val OLD_PREFS = "herdall_widget_v1"
    private const val KEY = "snapshot"
    private const val REFRESH_MS = 60_000L
    private var last: WidgetSnapshot? = null

    @Synchronized
    fun saveFromMission(context: Context, mission: MissionControlUiState, hostName: String, hostId: String?) {
        val now = System.currentTimeMillis()
        val glance = AgentsGlance.of(mission, now)
        val snapshot = WidgetSnapshot(
            hostName = hostName,
            needsYou = glance.needsYou,
            failed = glance.failed,
            working = glance.working,
            rows = glance.rows.take(HerdallMissionWidgetProvider.MAX_ROWS).map {
                WidgetRow(
                    section = it.section,
                    state = it.section.title,
                    line = if (it.section == InboxSection.WORKING) it.title else it.line,
                    place = it.place,
                    link = LiveSurfaceProjector.sessionDeepLinkUri(
                        it.sessionKey, hostId, it.session.waiting?.gate?.gateId,
                    ),
                )
            },
            savedAtMs = now,
        )
        val previous = last
        if (previous != null && previous == snapshot.copy(savedAtMs = previous.savedAtMs) &&
            now - previous.savedAtMs < REFRESH_MS
        ) {
            return
        }
        last = snapshot
        prefs(context).edit().putString(KEY, snapshot.toJson()).apply()
        HerdallMissionWidgetProvider.refreshAll(context)
    }

    @Synchronized
    fun clear(context: Context) {
        val prefs = prefs(context)
        if (last == null && !prefs.contains(KEY)) return
        last = null
        prefs.edit().remove(KEY).apply()
        context.deleteSharedPreferences(OLD_PREFS)
        HerdallMissionWidgetProvider.refreshAll(context)
    }

    internal fun load(context: Context): WidgetSnapshot? =
        prefs(context).getString(KEY, null)?.let(WidgetSnapshot::fromJson)

    private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
}

/**
 * Home screen widget: who needs somebody, and what works. Every tap opens the app; the widget itself
 * never allows, denies or adds time.
 */
class HerdallMissionWidgetProvider : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val snapshot = HerdallWidgetStore.load(context)
        ids.forEach { manager.updateAppWidget(it, viewsFor(context, manager, it, snapshot)) }
    }

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) {
        manager.updateAppWidget(id, viewsFor(context, manager, id, HerdallWidgetStore.load(context)))
    }

    companion object {
        internal const val MAX_ROWS = 3
        private const val WIDTH = 180f

        /** Height that fits the header and this many rows. */
        private val HEIGHTS = listOf(0 to 40f, 1 to 116f, 2 to 164f, 3 to 212f)

        fun refreshAll(context: Context) {
            val manager = AppWidgetManager.getInstance(context)
            val ids = manager.getAppWidgetIds(ComponentName(context, HerdallMissionWidgetProvider::class.java))
            if (ids.isEmpty()) return
            val snapshot = HerdallWidgetStore.load(context)
            ids.forEach { manager.updateAppWidget(it, viewsFor(context, manager, it, snapshot)) }
        }

        private fun viewsFor(
            context: Context,
            manager: AppWidgetManager,
            id: Int,
            snapshot: WidgetSnapshot?,
        ): RemoteViews {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                return RemoteViews(
                    HEIGHTS.associate { (rows, height) -> SizeF(WIDTH, height) to build(context, snapshot, rows) },
                )
            }
            val height = manager.getAppWidgetOptions(id).getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 0)
            // Font scale is not part of the reported height.
            val usable = height / context.resources.configuration.fontScale.coerceAtLeast(1f)
            return build(context, snapshot, HEIGHTS.lastOrNull { it.second <= usable }?.first ?: 1)
        }

        private fun build(context: Context, snapshot: WidgetSnapshot?, maxRows: Int): RemoteViews {
            val views = RemoteViews(context.packageName, R.layout.widget_agents)
            views.setTextViewText(R.id.widget_title, title(context, snapshot))
            val subtitle = subtitle(context, snapshot)
            views.setTextViewText(R.id.widget_subtitle, subtitle)
            views.setOnClickPendingIntent(R.id.widget_root, openIntent(context, null, 7100))
            ROWS.forEachIndexed { index, ids ->
                val row = snapshot?.rows?.getOrNull(index)?.takeIf { index < maxRows }
                views.setViewVisibility(ids.row, if (row == null) View.GONE else View.VISIBLE)
                if (row == null) return@forEachIndexed
                views.setImageViewResource(
                    ids.mark,
                    when (row.section) {
                        InboxSection.NEEDS_YOU -> R.drawable.ic_state_ask
                        InboxSection.FAILED -> R.drawable.ic_state_failed
                        else -> R.drawable.ic_state_working
                    },
                )
                views.setContentDescription(ids.mark, row.state)
                views.setTextViewText(ids.line, row.line)
                views.setTextViewText(ids.place, row.place)
                views.setOnClickPendingIntent(ids.row, openIntent(context, row.link, 7101 + index))
            }
            return views
        }

        private fun title(context: Context, snapshot: WidgetSnapshot?): String {
            val resources = context.resources
            return when {
                snapshot == null -> context.getString(R.string.widget_open)
                snapshot.needsYou > 0 ->
                    resources.getQuantityString(R.plurals.glance_need_you, snapshot.needsYou, snapshot.needsYou)
                snapshot.failed > 0 ->
                    resources.getQuantityString(R.plurals.glance_failed, snapshot.failed, snapshot.failed)
                else -> context.getString(R.string.inbox_nothing_needs_you)
            }
        }

        /** "2 working · studio-mac · 16:40" */
        private fun subtitle(context: Context, snapshot: WidgetSnapshot?): String {
            if (snapshot == null) return context.getString(R.string.widget_open_text)
            return listOfNotNull(
                snapshot.working.takeIf { it > 0 }?.let { context.getString(R.string.live_working, it) },
                snapshot.hostName.takeIf { it.isNotBlank() },
                ClockText.time(context, snapshot.savedAtMs),
            ).joinToString(" \u00b7 ")
        }

        private fun openIntent(context: Context, link: String?, requestCode: Int): PendingIntent {
            val intent = if (link != null) {
                Intent(Intent.ACTION_VIEW, Uri.parse(link), context, MainActivity::class.java)
            } else {
                Intent(context, MainActivity::class.java)
            }
            intent.flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or
                Intent.FLAG_ACTIVITY_SINGLE_TOP
            return PendingIntent.getActivity(
                context,
                requestCode,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
        }

        private class RowIds(val row: Int, val mark: Int, val line: Int, val place: Int)

        private val ROWS = listOf(
            RowIds(R.id.widget_row_0, R.id.widget_mark_0, R.id.widget_line_0, R.id.widget_place_0),
            RowIds(R.id.widget_row_1, R.id.widget_mark_1, R.id.widget_line_1, R.id.widget_place_1),
            RowIds(R.id.widget_row_2, R.id.widget_mark_2, R.id.widget_line_2, R.id.widget_place_2),
        )
    }
}
