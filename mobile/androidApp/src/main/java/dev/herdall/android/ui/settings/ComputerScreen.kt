package dev.herdall.android.ui.settings

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.R
import dev.herdall.android.ui.common.canPause
import dev.herdall.android.ui.common.Group
import dev.herdall.android.ui.common.GroupFooter
import dev.herdall.android.ui.common.GroupSegment
import dev.herdall.android.ui.common.QuietButton
import dev.herdall.android.ui.common.RowContent
import dev.herdall.android.ui.common.SectionHeader
import dev.herdall.android.ui.common.SubScreenList
import dev.herdall.android.ui.common.canPreview
import dev.herdall.android.ui.theme.herdallColors
import dev.herdall.shared.model.ConnectionState
import dev.herdall.shared.model.HostPowerState

/**
 * One paired computer: how it is reached, what this phone may do there, and unpairing. For the cloud
 * entry only its status and removing it: there is no computer behind it.
 */
@Composable
internal fun ComputerScreen(
    vm: HerdallAndroidViewModel,
    hostId: String,
    onBack: () -> Unit,
    onUse: () -> Unit,
) {
    val hosts by vm.pairedHosts.collectAsStateWithLifecycle()
    val activeId by vm.activeHostId.collectAsStateWithLifecycle()
    val connection by vm.connectionState.collectAsStateWithLifecycle()
    val capabilities by vm.hostCapabilities.collectAsStateWithLifecycle()
    val mission by vm.missionState.collectAsStateWithLifecycle()
    var confirming by rememberSaveable { mutableStateOf(false) }
    val host = hosts.firstOrNull { it.hostId == hostId }
    // Unpaired here, or the cloud link was turned off on another device.
    LaunchedEffect(host == null) { if (host == null) onBack() }
    if (host == null) return
    val isActive = hostId == activeId
    val isLive = isActive && connection is ConnectionState.Connected

    SubScreenList(host.hostName, onBack) {
        if (!isActive) {
            item {
                Spacer(Modifier.height(16.dp))
                Group {
                    GroupSegment(0, 1, onClick = {
                        vm.switchHost(hostId)
                        onUse()
                    }) {
                        RowContent(
                            stringResource(if (host.isCloud) R.string.cloud_show else R.string.computer_use),
                            titleColor = herdallColors.link,
                        )
                    }
                }
            }
        }
        item {
            val facts = buildList {
                add(stringResource(R.string.computer_status) to connectionLine(host, isActive, connection))
                if (host.isCloud) return@buildList
                add(
                    stringResource(R.string.computer_address) to
                        if (host.isRelayOnly) stringResource(R.string.computer_relay_only) else host.endpointDisplay,
                )
                val power = mission.host.power
                if (isLive && power != null) add(stringResource(R.string.computer_power) to powerText(power))
                if (isLive && mission.host.version.isNotBlank()) {
                    add(stringResource(R.string.computer_version) to mission.host.version)
                }
                add(stringResource(R.string.computer_fingerprint) to host.shortFingerprint)
            }
            SectionHeader(stringResource(R.string.computer_connection))
            Group {
                facts.forEachIndexed { index, (name, value) ->
                    GroupSegment(index, facts.size) {
                        RowContent(name, detail = value, modifier = Modifier.semantics(mergeDescendants = true) {})
                    }
                }
            }
        }
        if (isLive && !host.isCloud) {
            item {
                val rights = listOf(
                    R.string.computer_can_answer to capabilities.canApprove,
                    R.string.computer_can_notes to capabilities.canPause,
                    R.string.computer_can_reply_open to capabilities.remoteOpenReplyEnabled,
                    R.string.computer_can_reply to capabilities.remoteIdleReplyEnabled,
                    R.string.computer_can_plan to capabilities.remoteHandoffEnabled,
                    R.string.computer_can_screenshot to capabilities.inboxEnabled,
                    R.string.computer_can_preview to capabilities.canPreview,
                )
                SectionHeader(stringResource(R.string.computer_rights))
                Group {
                    rights.forEachIndexed { index, (name, isOn) ->
                        GroupSegment(index, rights.size) {
                            RowContent(
                                stringResource(name),
                                modifier = Modifier.semantics(mergeDescendants = true) {},
                                trailing = { QuietValue(stringResource(if (isOn) R.string.setting_on else R.string.setting_off)) },
                            )
                        }
                    }
                }
                GroupFooter(stringResource(R.string.computer_rights_footer))
            }
        }
        item {
            Spacer(Modifier.height(16.dp))
            Group {
                GroupSegment(0, 1, onClick = { confirming = true }) {
                    RowContent(
                        stringResource(if (host.isCloud) R.string.cloud_remove else R.string.computer_unpair),
                        titleColor = herdallColors.fail,
                    )
                }
            }
        }
    }

    if (confirming) {
        AlertDialog(
            onDismissRequest = { confirming = false },
            title = {
                Text(
                    if (host.isCloud) {
                        stringResource(R.string.cloud_remove_title)
                    } else {
                        stringResource(R.string.computer_unpair_title, host.hostName)
                    },
                )
            },
            text = { Text(stringResource(if (host.isCloud) R.string.cloud_remove_text else R.string.computer_unpair_text)) },
            confirmButton = {
                QuietButton(
                    stringResource(if (host.isCloud) R.string.cloud_remove_confirm else R.string.computer_unpair_confirm),
                    onClick = {
                        confirming = false
                        vm.unpairHost(hostId)
                    },
                    color = herdallColors.fail,
                )
            },
            dismissButton = { QuietButton(stringResource(R.string.action_cancel), onClick = { confirming = false }) },
        )
    }
}

@Composable
private fun powerText(power: HostPowerState): String {
    val percent = power.batteryPct
    val source = when {
        power.onAc -> stringResource(R.string.computer_power_plugged)
        percent != null -> stringResource(R.string.computer_power_battery_percent, percent)
        else -> stringResource(R.string.computer_power_battery)
    }
    return if (power.awakeGuardActive) "$source\n${stringResource(R.string.computer_kept_awake)}" else source
}
