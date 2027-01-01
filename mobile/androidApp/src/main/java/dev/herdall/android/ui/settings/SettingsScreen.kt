package dev.herdall.android.ui.settings

import android.app.NotificationManager
import android.content.Context
import android.os.Build
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.OpenInNew
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.core.app.NotificationManagerCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.R
import dev.herdall.android.ui.common.Group
import dev.herdall.android.ui.common.GroupFooter
import dev.herdall.android.ui.common.GroupSegment
import dev.herdall.android.ui.common.RowContent
import dev.herdall.android.ui.common.SectionHeader
import dev.herdall.android.ui.common.SubScreenList
import dev.herdall.android.ui.common.SwitchSegment
import dev.herdall.android.ui.common.canPause
import dev.herdall.android.ui.common.openExternalUrl
import dev.herdall.android.ui.common.openNotificationSettings
import dev.herdall.android.ui.common.transportLine
import dev.herdall.android.ui.theme.herdallColors
import dev.herdall.shared.model.ConnectionState
import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.PairedHostConfig

private const val WEBSITE = "https://herdall.dev"
private const val PRIVACY = "https://herdall.dev/privacy"

/** How [host] is reached right now. Only the active one has a live connection. */
@Composable
internal fun connectionLine(host: PairedHostConfig, isActive: Boolean, connection: ConnectionState): String {
    val context = LocalContext.current
    if (!isActive) return stringResource(if (host.isCloud) R.string.cloud_added else R.string.computer_paired)
    return when (connection) {
        is ConnectionState.Connected -> transportLine(context, connection.transport)
        is ConnectionState.HostOffline ->
            stringResource(if (host.isCloud) R.string.cloud_no_connection else R.string.computer_offline)
        is ConnectionState.Connecting, is ConnectionState.Reconnecting -> stringResource(R.string.computer_connecting)
        ConnectionState.Revoked -> stringResource(R.string.inbox_revoked_title)
        ConnectionState.Unpaired -> stringResource(R.string.computer_paired)
    }
}

@Composable
internal fun SettingsScreen(
    vm: HerdallAndroidViewModel,
    onBack: () -> Unit,
    onOpenComputer: (String) -> Unit,
    onPair: () -> Unit,
    onLeaveDemo: () -> Unit,
    onEnterDemo: () -> Unit,
) {
    val context = LocalContext.current
    val alerts by vm.alertSettings.collectAsStateWithLifecycle()
    val hosts by vm.pairedHosts.collectAsStateWithLifecycle()
    val activeId by vm.activeHostId.collectAsStateWithLifecycle()
    val connection by vm.connectionState.collectAsStateWithLifecycle()
    val capabilities by vm.hostCapabilities.collectAsStateWithLifecycle()
    val isDemo by vm.isDemoMode.collectAsStateWithLifecycle()
    val mission by vm.missionState.collectAsStateWithLifecycle()
    val liveUpdates by vm.liveMonitorEnabled.collectAsStateWithLifecycle()
    val suggestHandoff by vm.suggestHandoff.collectAsStateWithLifecycle()
    val sendsCrashReports by vm.crashReports.enabled.collectAsStateWithLifecycle()

    // Both are changed outside the app, so look again whenever it comes back.
    var alertsAllowed by remember { mutableStateOf(NotificationManagerCompat.from(context).areNotificationsEnabled()) }
    var promotionAllowed by remember { mutableStateOf(canPromote(context)) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
        alertsAllowed = NotificationManagerCompat.from(context).areNotificationsEnabled()
        promotionAllowed = canPromote(context)
    }

    SubScreenList(stringResource(R.string.settings_title), onBack) {
        item {
            SectionHeader(stringResource(R.string.settings_notify_title))
            Group {
                val extra = if (alertsAllowed) 0 else 1
                if (!alertsAllowed) {
                    GroupSegment(0, 5, onClick = { openNotificationSettings(context) }) {
                        RowContent(
                            stringResource(R.string.settings_notify_blocked),
                            detail = stringResource(R.string.settings_notify_blocked_detail),
                            titleColor = herdallColors.fail,
                            trailing = { ExternalMark() },
                        )
                    }
                }
                val count = 4 + extra
                SwitchSegment(extra, count, stringResource(R.string.settings_notify_needs_me), alerts.needsYou, { on ->
                    vm.updateAlertSettings { it.copy(needsYou = on) }
                })
                SwitchSegment(extra + 1, count, stringResource(R.string.settings_notify_fails), alerts.failed, { on ->
                    vm.updateAlertSettings { it.copy(failed = on) }
                })
                SwitchSegment(extra + 2, count, stringResource(R.string.settings_notify_done), alerts.done, { on ->
                    vm.updateAlertSettings { it.copy(done = on) }
                })
                SwitchSegment(extra + 3, count, stringResource(R.string.settings_notify_limits), alerts.limits, { on ->
                    vm.updateAlertSettings { it.copy(limits = on) }
                })
            }
        }
        item {
            val hasCloud = !isDemo && hosts.any { it.isCloud }
            SectionHeader(stringResource(if (hasCloud) R.string.settings_computers_cloud else R.string.settings_computers))
            Group {
                val count = (if (isDemo) 1 else hosts.size) + 1
                if (isDemo) {
                    GroupSegment(0, count) {
                        RowContent(mission.host.name, detail = stringResource(R.string.demo_line))
                    }
                } else {
                    hosts.forEachIndexed { index, host ->
                        GroupSegment(index, count, onClick = { onOpenComputer(host.hostId) }) {
                            RowContent(host.hostName, detail = connectionLine(host, host.hostId == activeId, connection))
                        }
                    }
                }
                GroupSegment(count - 1, count, onClick = onPair) {
                    RowContent(
                        stringResource(if (hosts.all { it.isCloud }) R.string.settings_pair else R.string.settings_pair_another),
                        titleColor = herdallColors.link,
                    )
                }
            }
            val isComputerActive = hosts.any { it.hostId == activeId && !it.isCloud }
            if (isDemo || (isComputerActive && connection is ConnectionState.Connected)) {
                GroupFooter(stringResource(whatThisPhoneMayDo(capabilities)))
            }
        }
        item {
            SectionHeader(stringResource(R.string.settings_lock_screen))
            Group {
                val showsPromotion = liveUpdates && !promotionAllowed
                val count = if (showsPromotion) 3 else 2
                SwitchSegment(0, count, stringResource(R.string.settings_hide_details), alerts.hideDetails, { on ->
                    vm.updateAlertSettings { it.copy(hideDetails = on) }
                })
                SwitchSegment(
                    index = 1,
                    count = count,
                    title = stringResource(R.string.settings_live_update),
                    checked = liveUpdates,
                    onCheckedChange = vm::setLiveMonitorEnabled,
                )
                if (showsPromotion) {
                    GroupSegment(2, count, onClick = { openNotificationSettings(context) }) {
                        RowContent(
                            stringResource(R.string.settings_live_update_allow),
                            detail = stringResource(R.string.settings_live_update_allow_detail),
                            trailing = { ExternalMark() },
                        )
                    }
                }
            }
            GroupFooter(stringResource(R.string.settings_encrypted))
        }
        item {
            SectionHeader(stringResource(R.string.settings_when_stuck))
            Group {
                SwitchSegment(
                    0,
                    1,
                    stringResource(R.string.settings_suggest_agent),
                    suggestHandoff,
                    vm::setSuggestHandoff,
                )
            }
            GroupFooter(stringResource(R.string.settings_suggest_agent_footer))
        }
        if (vm.crashReports.isAvailable) {
            item {
                SectionHeader(stringResource(R.string.settings_crash_title))
                Group {
                    SwitchSegment(
                        0,
                        1,
                        stringResource(R.string.settings_crash_send),
                        sendsCrashReports,
                        vm.crashReports::setEnabled,
                    )
                }
                GroupFooter(stringResource(R.string.settings_crash_footer))
            }
        }
        item {
            SectionHeader(stringResource(R.string.settings_about))
            Group {
                GroupSegment(0, 4, onClick = if (isDemo) onLeaveDemo else onEnterDemo) {
                    RowContent(stringResource(if (isDemo) R.string.demo_leave else R.string.demo_try))
                }
                GroupSegment(1, 4, onClick = { openExternalUrl(context, WEBSITE) }) {
                    RowContent(stringResource(R.string.settings_website), trailing = { ExternalMark() })
                }
                GroupSegment(2, 4, onClick = { openExternalUrl(context, PRIVACY) }) {
                    RowContent(stringResource(R.string.settings_privacy), trailing = { ExternalMark() })
                }
                GroupSegment(3, 4) {
                    RowContent(stringResource(R.string.settings_version), trailing = { QuietValue(appVersion(context)) })
                }
            }
        }
    }
}

private fun whatThisPhoneMayDo(capabilities: HostCapabilities): Int {
    val sends = capabilities.canPause || capabilities.remoteOpenReplyEnabled || capabilities.remoteIdleReplyEnabled
    return when {
        capabilities.canApprove && sends -> R.string.settings_can_both
        capabilities.canApprove -> R.string.settings_can_answer
        sends -> R.string.settings_can_message
        else -> R.string.settings_can_watch
    }
}

@Composable
internal fun QuietValue(text: String) {
    Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

@Composable
private fun ExternalMark() {
    Icon(
        Icons.AutoMirrored.Outlined.OpenInNew,
        contentDescription = null,
        tint = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

/** Android 16 asks separately whether an app may show Live Updates. */
private fun canPromote(context: Context): Boolean {
    if (Build.VERSION.SDK_INT < 36) return true
    val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return true
    return manager.canPostPromotedNotifications()
}

private fun appVersion(context: Context): String =
    runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull().orEmpty()
