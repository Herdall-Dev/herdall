package dev.herdall.android.ui.history

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.R
import dev.herdall.android.ui.common.GroupFooter
import dev.herdall.android.ui.common.SubScreenList
import dev.herdall.android.ui.common.TonalButton
import dev.herdall.android.ui.common.rememberNow
import dev.herdall.android.ui.inbox.HistoryRow
import dev.herdall.android.ui.inbox.Reach
import dev.herdall.android.ui.inbox.reachOf

/** The sessions of the last 30 days that left the list, newest first. */
@Composable
internal fun HistoryScreen(vm: HerdallAndroidViewModel, onBack: () -> Unit, onOpen: (String) -> Unit) {
    val history by vm.historyState.collectAsStateWithLifecycle()
    val mission by vm.missionState.collectAsStateWithLifecycle()
    val capabilities by vm.hostCapabilities.collectAsStateWithLifecycle()
    val connection by vm.connectionState.collectAsStateWithLifecycle()
    val host by vm.pairedHost.collectAsStateWithLifecycle()
    val isDemo by vm.isDemoMode.collectAsStateWithLifecycle()
    val now = rememberNow(20_000L)
    val isOnline = reachOf(connection, host != null, isDemo) == Reach.ONLINE
    val canAsk = isDemo || (isOnline && capabilities.historyEnabled)
    val hostName = (if (isDemo) mission.host.name else host?.hostName?.ifBlank { null } ?: mission.host.name)
        .ifBlank { stringResource(R.string.your_computer) }

    // Coming back from a session keeps the pages that were loaded.
    var hasAsked by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(canAsk, host?.hostId) {
        if (canAsk && (!hasAsked || !history.isLoaded)) {
            hasAsked = true
            vm.loadHistory()
        }
    }
    val rows = remember(history, mission.sessions, now) { history.rows(mission.sessions.keys, now) }

    SubScreenList(stringResource(R.string.history_title), onBack) {
        itemsIndexed(rows, key = { _, row -> row.sessionKey }) { index, row ->
            HistoryRow(row, index, rows.size, isOnline) { onOpen(row.sessionKey) }
        }
        item(key = "state") {
            val error = history.error
            when {
                !isOnline -> Line(stringResource(R.string.inbox_offline, hostName)) {
                    TonalButton(stringResource(R.string.action_retry), vm::retryNow)
                }
                history.isBusy -> Loading()
                error != null -> Line(error) {
                    TonalButton(
                        stringResource(R.string.action_retry),
                        if (history.hasMore) vm::loadOlderHistory else vm::loadHistory,
                    )
                }
                history.hasMore -> Line(null) {
                    TonalButton(stringResource(R.string.history_older), vm::loadOlderHistory)
                }
                !canAsk && mission.isInitialLoaded -> Line(stringResource(R.string.history_update, hostName))
                history.isLoaded && rows.isEmpty() -> Line(stringResource(R.string.history_empty))
            }
        }
        item(key = "footer") { GroupFooter(stringResource(R.string.history_footer)) }
    }
}

@Composable
private fun Line(text: String?, action: (@Composable () -> Unit)? = null) {
    Column(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 32.dp, vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (text != null) {
            Text(
                text,
                style = MaterialTheme.typography.bodyLarge,
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
        action?.invoke()
    }
}

@Composable
private fun Loading() {
    val label = stringResource(R.string.history_loading)
    Column(
        Modifier
            .fillMaxWidth()
            .padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        CircularProgressIndicator(Modifier.semantics { contentDescription = label })
    }
}
