package dev.herdall.android.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.view.View
import android.widget.RemoteViews
import dev.herdall.android.MainActivity
import dev.herdall.android.R
import dev.herdall.shared.a2ui.MissionControlUiState
import org.json.JSONArray
import org.json.JSONObject

data class WidgetQueueRow(
    val badgeKind: String,
    val badgeLabel: String,
    val agentName: String,
    val summary: String,
    val deepLinkUri: String,
)

data class AndroidWidgetSnapshot(
    val hostName: String,
    val waitingCount: Int,
    val runningCount: Int,
    val errorCount: Int,
    val primaryDeepLinkUri: String,
    val rows: List<WidgetQueueRow>,
)

object HerdallWidgetStore {
    private const val PREFS = "herdall_widget_v1"
    private const val KEY_JSON = "snapshot_json"
    private var lastSignature: String? = null

    fun saveFromMission(
        context: Context,
        mission: MissionControlUiState,
        hostName: String,
        hostId: String?,
    ) {
        val projected = mission.projectLiveSurface(
            hostName = hostName,
            lastActiveSessionKey = null,
            hostId = hostId,
        )
        val snapshot = if (projected != null) {
            AndroidWidgetSnapshot(
                hostName = hostName,
                waitingCount = projected.waitingCount,
                runningCount = projected.runningCount,
                errorCount = projected.errorCount,
                primaryDeepLinkUri = projected.deepLinkUri,
                rows = projected.queueItems.take(3).map { item ->
                    WidgetQueueRow(
                        badgeKind = item.badgeKind,
                        badgeLabel = item.badgeLabel,
                        agentName = item.agentName,
                        summary = item.summary,
                        deepLinkUri = item.deepLinkUri,
                    )
                },
            )
        } else {
            AndroidWidgetSnapshot(
                hostName = hostName,
                waitingCount = 0,
                runningCount = 0,
                errorCount = 0,
                primaryDeepLinkUri = "herdall://",
                rows = emptyList(),
            )
        }
        save(context, snapshot)
    }

    fun save(context: Context, snapshot: AndroidWidgetSnapshot) {
        val root = JSONObject().apply {
            put("host_name", snapshot.hostName)
            put("waiting", snapshot.waitingCount)
            put("running", snapshot.runningCount)
            put("error", snapshot.errorCount)
            put("primary_uri", snapshot.primaryDeepLinkUri)
            val arr = JSONArray()
            snapshot.rows.take(3).forEach { r ->
                arr.put(
                    JSONObject().apply {
                        put("badge_kind", r.badgeKind)
                        put("badge_label", r.badgeLabel)
                        put("agent_name", r.agentName)
                        put("summary", r.summary)
                        put("deep_link_uri", r.deepLinkUri)
                    }
                )
            }
            put("rows", arr)
        }
        val encoded = root.toString()
        if (encoded == lastSignature) return
        lastSignature = encoded
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_JSON, encoded)
            .apply()
        HerdallMissionWidgetProvider.refreshAll(context)
    }

    fun clear(context: Context) {
        lastSignature = null
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .edit()
            .remove(KEY_JSON)
            .apply()
        HerdallMissionWidgetProvider.refreshAll(context)
    }

    fun load(context: Context): AndroidWidgetSnapshot? {
        val raw = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .getString(KEY_JSON, null) ?: return null
        return runCatching {
            val obj = JSONObject(raw)
            val arr = obj.optJSONArray("rows") ?: JSONArray()
            val rows = buildList {
                for (i in 0 until minOf(arr.length(), 3)) {
                    val item = arr.optJSONObject(i) ?: continue
                    add(
                        WidgetQueueRow(
                            badgeKind = item.optString("badge_kind", "running"),
                            badgeLabel = item.optString("badge_label", "Running"),
                            agentName = item.optString("agent_name", "Agent"),
                            summary = item.optString("summary", ""),
                            deepLinkUri = item.optString("deep_link_uri", "herdall://"),
                        )
                    )
                }
            }
            AndroidWidgetSnapshot(
                hostName = obj.optString("host_name", "Herdall"),
                waitingCount = obj.optInt("waiting", 0),
                runningCount = obj.optInt("running", 0),
                errorCount = obj.optInt("error", 0),
                primaryDeepLinkUri = obj.optString("primary_uri", "herdall://"),
                rows = rows,
            )
        }.getOrNull()
    }
}

/**
 * Phase 4 Home Screen Widget (Ambient Backbone).
 * Strictly preserves the Lock-Screen / outside-app Red Line: zero 1-tap Allow buttons; tapping
 * opens Herdall directly at the selected decision or session.
 */
class HerdallMissionWidgetProvider : AppWidgetProvider() {
    override fun onUpdate(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetIds: IntArray,
    ) {
        val snapshot = HerdallWidgetStore.load(context)
        for (appWidgetId in appWidgetIds) {
            appWidgetManager.updateAppWidget(appWidgetId, buildRemoteViews(context, snapshot))
        }
    }

    companion object {
        fun refreshAll(context: Context) {
            val mgr = AppWidgetManager.getInstance(context)
            val ids = mgr.getAppWidgetIds(ComponentName(context, HerdallMissionWidgetProvider::class.java))
            if (ids.isEmpty()) return
            val snapshot = HerdallWidgetStore.load(context)
            for (id in ids) {
                mgr.updateAppWidget(id, buildRemoteViews(context, snapshot))
            }
        }

        private fun badgeTint(kind: String): Int = when (kind) {
            "high", "error" -> Color.parseColor("#F87171")
            "med", "question" -> Color.parseColor("#FBBF24")
            "low" -> Color.parseColor("#38BDF8")
            else -> Color.parseColor("#34D399")
        }

        private fun deepLinkPendingIntent(context: Context, uriString: String, requestCode: Int): PendingIntent {
            val intent = if (uriString.startsWith("herdall://")) {
                Intent(Intent.ACTION_VIEW, Uri.parse(uriString), context, MainActivity::class.java)
            } else {
                Intent(context, MainActivity::class.java)
            }.apply {
                flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP
            }
            return PendingIntent.getActivity(
                context,
                requestCode,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
        }

        private fun buildRemoteViews(context: Context, snapshot: AndroidWidgetSnapshot?): RemoteViews {
            val views = RemoteViews(context.packageName, R.layout.widget_herdall_mission)
            val hostTitle = snapshot?.hostName?.takeIf { it.isNotBlank() }
                ?: context.getString(R.string.widget_home_title)
            views.setTextViewText(R.id.widget_host_name, hostTitle)

            val primaryUri = snapshot?.primaryDeepLinkUri?.takeIf { it.isNotBlank() } ?: "herdall://"
            views.setOnClickPendingIntent(R.id.widget_root, deepLinkPendingIntent(context, primaryUri, 7100))

            if (snapshot == null || snapshot.rows.isEmpty()) {
                views.setViewVisibility(R.id.widget_summary_pill, View.GONE)
                views.setViewVisibility(R.id.widget_empty_container, View.VISIBLE)
                views.setViewVisibility(R.id.widget_rows_container, View.GONE)
                return views
            }

            val summaryText = when {
                snapshot.waitingCount > 0 -> context.getString(R.string.widget_home_summary_waiting, snapshot.waitingCount)
                snapshot.errorCount > 0 -> context.getString(R.string.widget_home_summary_error, snapshot.errorCount)
                snapshot.runningCount > 0 -> context.getString(R.string.widget_home_summary_running, snapshot.runningCount)
                else -> null
            }
            if (summaryText != null) {
                views.setTextViewText(R.id.widget_summary_pill, summaryText)
                views.setViewVisibility(R.id.widget_summary_pill, View.VISIBLE)
            } else {
                views.setViewVisibility(R.id.widget_summary_pill, View.GONE)
            }

            views.setViewVisibility(R.id.widget_empty_container, View.GONE)
            views.setViewVisibility(R.id.widget_rows_container, View.VISIBLE)

            val rowSpecs = listOf(
                Triple(R.id.widget_row_0, R.id.widget_row_0_badge, R.id.widget_row_0_text),
                Triple(R.id.widget_row_1, R.id.widget_row_1_badge, R.id.widget_row_1_text),
                Triple(R.id.widget_row_2, R.id.widget_row_2_badge, R.id.widget_row_2_text),
            )
            rowSpecs.forEachIndexed { idx, (rowId, badgeId, textId) ->
                val item = snapshot.rows.getOrNull(idx)
                if (item != null) {
                    views.setViewVisibility(rowId, View.VISIBLE)
                    views.setTextViewText(badgeId, item.badgeLabel)
                    views.setTextColor(badgeId, badgeTint(item.badgeKind))
                    val line = if (item.summary.isNotBlank()) "${item.agentName} · ${item.summary}" else item.agentName
                    views.setTextViewText(textId, line)
                    views.setOnClickPendingIntent(rowId, deepLinkPendingIntent(context, item.deepLinkUri, 7101 + idx))
                } else {
                    views.setViewVisibility(rowId, View.GONE)
                }
            }
            return views
        }
    }
}
