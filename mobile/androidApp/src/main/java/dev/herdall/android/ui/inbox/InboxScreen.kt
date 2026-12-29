package dev.herdall.android.ui.inbox

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ArrowDropDown
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.History
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LargeTopAppBar
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.rememberTopAppBarState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.R
import dev.herdall.android.ui.common.GroupGap
import dev.herdall.android.ui.common.PillField
import dev.herdall.android.ui.common.PrimaryButton
import dev.herdall.android.ui.common.QuietButton
import dev.herdall.android.ui.common.ScreenMargin
import dev.herdall.android.ui.common.SectionHeader
import dev.herdall.android.ui.common.TonalButton
import dev.herdall.android.ui.common.isLargeText
import dev.herdall.android.ui.common.rememberNow
import dev.herdall.android.ui.theme.herdallColors
import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.model.CatchUpDigest
import dev.herdall.shared.model.ConnectionState
import dev.herdall.shared.model.InboxGroup
import dev.herdall.shared.model.InboxRow
import dev.herdall.shared.model.InboxSection
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.SessionStatus
import kotlinx.coroutines.delay

/** Below this many sessions a search field only takes room. */
private const val SEARCH_FROM = 13

internal class InboxLinks(
    val onOpenSession: (String) -> Unit,
    val onOpenLimits: () -> Unit,
    val onOpenHistory: () -> Unit,
    val onOpenSettings: () -> Unit,
    val onPair: () -> Unit,
)

/** What the list has to say about the connection to the computer. */
internal enum class Reach { UNPAIRED, REVOKED, CONNECTING, ONLINE, OFFLINE }

internal fun reachOf(connection: ConnectionState, isPaired: Boolean, isDemo: Boolean): Reach = when {
    isDemo -> Reach.ONLINE
    connection is ConnectionState.Revoked -> Reach.REVOKED
    !isPaired || connection is ConnectionState.Unpaired -> Reach.UNPAIRED
    connection is ConnectionState.Connected -> Reach.ONLINE
    connection is ConnectionState.HostOffline -> Reach.OFFLINE
    // The first attempts are normal after the phone wakes up.
    connection is ConnectionState.Reconnecting && connection.attempt > 2 -> Reach.OFFLINE
    else -> Reach.CONNECTING
}

/** The cloud entry is no computer that could be off or asleep. */
@Composable
internal fun offlineLine(hostName: String, isCloud: Boolean): String =
    if (isCloud) stringResource(R.string.inbox_cloud_offline) else stringResource(R.string.inbox_offline, hostName)

/** The home screen: every session once, in the order of whose move it is. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun InboxScreen(
    vm: HerdallAndroidViewModel,
    selectedKey: String?,
    snackbar: SnackbarHostState,
    links: InboxLinks,
) {
    val mission by vm.missionState.collectAsStateWithLifecycle()
    val connection by vm.connectionState.collectAsStateWithLifecycle()
    val host by vm.pairedHost.collectAsStateWithLifecycle()
    val hosts by vm.pairedHosts.collectAsStateWithLifecycle()
    val isDemo by vm.isDemoMode.collectAsStateWithLifecycle()
    val seenOutcomes by vm.seenOutcomes.collectAsStateWithLifecycle()
    val now = rememberNow(20_000L)
    val reach = reachOf(connection, host != null, isDemo)
    val hostName = (if (isDemo) mission.host.name else host?.hostName?.ifBlank { null } ?: mission.host.name)
        .ifBlank { stringResource(R.string.your_computer) }
    val isCloud = !isDemo && host?.isCloud == true
    val hasList = mission.sessions.isNotEmpty() && reach != Reach.UNPAIRED && reach != Reach.REVOKED

    val limits = if (reach == Reach.UNPAIRED || reach == Reach.REVOKED) {
        emptyList()
    } else {
        remember(mission.quotas, now) { mission.limitSummaries(now) }
    }
    val limitsAsRow = isLargeText()
    val barState = rememberTopAppBarState()
    val scrollBehavior = TopAppBarDefaults.exitUntilCollapsedScrollBehavior(barState)

    Scaffold(
        modifier = Modifier.nestedScroll(scrollBehavior.nestedScrollConnection),
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            LargeTopAppBar(
                expandedHeight = 132.dp,
                title = { InboxTitle() },
                navigationIcon = {
                    if (hosts.size > 1 && !isDemo) {
                        ComputerSwitch(hosts, host?.hostId, hostName, vm::switchHost, links.onOpenSettings)
                    }
                },
                actions = {
                    // The cloud keeps no history.
                    if (reach != Reach.UNPAIRED && reach != Reach.REVOKED && !isCloud) {
                        IconButton(onClick = links.onOpenHistory) {
                            Icon(Icons.Outlined.History, stringResource(R.string.history_title))
                        }
                    }
                    IconButton(onClick = links.onOpenSettings) {
                        Icon(Icons.Outlined.Tune, stringResource(R.string.settings_title))
                    }
                },
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = MaterialTheme.colorScheme.background,
                    scrolledContainerColor = MaterialTheme.colorScheme.background,
                ),
                scrollBehavior = scrollBehavior,
            )
        },
        snackbarHost = {
            SnackbarHost(
                snackbar,
                Modifier.padding(bottom = if (limits.isNotEmpty() && !limitsAsRow) 72.dp else 0.dp),
            )
        },
    ) { padding ->
        Box(
            Modifier
                .fillMaxSize()
                .padding(top = padding.calculateTopPadding()),
            contentAlignment = Alignment.TopCenter,
        ) {
            when {
                hasList -> SessionList(
                    vm = vm,
                    groups = remember(mission, seenOutcomes, now) { mission.inboxSections(seenOutcomes, now) },
                    mission = mission,
                    reach = reach,
                    hostName = hostName,
                    isDemo = isDemo,
                    isCloud = isCloud,
                    selectedKey = selectedKey,
                    links = links,
                    bottomSpace = if (limits.isEmpty() || limitsAsRow) 24.dp else 96.dp,
                    footer = if (limitsAsRow && limits.isNotEmpty()) {
                        { LimitsRow(limits, links.onOpenLimits) }
                    } else {
                        null
                    },
                )
                else -> EmptyInbox(vm, reach, mission.isInitialLoaded, hostName, isDemo, isCloud, links)
            }
            if (limits.isNotEmpty() && !limitsAsRow) {
                Box(
                    Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .background(
                            Brush.verticalGradient(
                                0f to Color.Transparent,
                                0.55f to MaterialTheme.colorScheme.background.copy(alpha = 0.92f),
                                1f to MaterialTheme.colorScheme.background,
                            ),
                        )
                        .navigationBarsPadding()
                        .padding(start = 16.dp, end = 16.dp, top = 28.dp, bottom = 12.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    LimitsPill(limits, now, links.onOpenLimits)
                }
            }
        }
    }
}

/** The bar shows its title twice, large and small; only the large one is indented to the rows. */
@Composable
private fun InboxTitle() {
    val isLarge = LocalTextStyle.current.fontSize.value > 24f
    Text(
        stringResource(R.string.inbox_title),
        style = if (isLarge) MaterialTheme.typography.headlineLarge else LocalTextStyle.current,
        maxLines = 1,
        modifier = Modifier
            .padding(start = if (isLarge) 16.dp else 0.dp)
            .semantics { heading() },
    )
}

@Composable
private fun ComputerSwitch(
    hosts: List<PairedHostConfig>,
    activeId: String?,
    hostName: String,
    onSwitch: (String) -> Unit,
    onManage: () -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box(Modifier.padding(start = 12.dp)) {
        QuietButton(
            hostName,
            onClick = { open = true },
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.widthIn(max = 240.dp),
            trailing = {
                Icon(Icons.Outlined.ArrowDropDown, stringResource(R.string.inbox_switch_computer))
            },
        )
        DropdownMenu(open, onDismissRequest = { open = false }) {
            hosts.forEach { item ->
                DropdownMenuItem(
                    text = { Text(item.hostName, style = MaterialTheme.typography.bodyLarge) },
                    trailingIcon = if (item.hostId == activeId) {
                        { Icon(Icons.Outlined.Check, stringResource(R.string.computer_in_use)) }
                    } else {
                        null
                    },
                    onClick = {
                        open = false
                        if (item.hostId != activeId) onSwitch(item.hostId)
                    },
                )
            }
            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            DropdownMenuItem(
                text = { Text(stringResource(R.string.inbox_manage_computers), style = MaterialTheme.typography.bodyLarge) },
                onClick = {
                    open = false
                    onManage()
                },
            )
        }
    }
}

private fun InboxRow.matches(words: List<String>): Boolean {
    val text = listOfNotNull(title, line, repoName, agentName, session.gitBranch).joinToString(" ")
    return words.all { text.contains(it, ignoreCase = true) }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SessionList(
    vm: HerdallAndroidViewModel,
    groups: List<InboxGroup>,
    mission: MissionControlUiState,
    reach: Reach,
    hostName: String,
    isDemo: Boolean,
    isCloud: Boolean,
    selectedKey: String?,
    links: InboxLinks,
    bottomSpace: Dp,
    footer: (@Composable () -> Unit)?,
) {
    val digest by vm.catchUpDigest.collectAsStateWithLifecycle()
    val capabilities by vm.hostCapabilities.collectAsStateWithLifecycle()
    var query by rememberSaveable { mutableStateOf("") }
    val canSearch = mission.sessions.size >= SEARCH_FROM
    val words = if (canSearch) query.trim().split(' ').filter { it.isNotEmpty() } else emptyList()
    val shown = remember(groups, words) {
        if (words.isEmpty()) groups else groups.mapNotNull { group ->
            group.rows.filter { it.matches(words) }.takeIf { it.isNotEmpty() }?.let { group.copy(rows = it) }
        }
    }
    val navigationBar = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    var askToClear by rememberSaveable { mutableStateOf(false) }
    if (askToClear) {
        AlertDialog(
            onDismissRequest = { askToClear = false },
            title = { Text(stringResource(R.string.inbox_clear_failed_title)) },
            text = {
                Text(stringResource(if (isCloud) R.string.inbox_clear_failed_text_cloud else R.string.inbox_clear_failed_text))
            },
            confirmButton = {
                QuietButton(
                    stringResource(R.string.inbox_clear_failed),
                    onClick = {
                        askToClear = false
                        vm.dismissAllErrors()
                    },
                    color = herdallColors.fail,
                )
            },
            dismissButton = { QuietButton(stringResource(R.string.action_cancel), onClick = { askToClear = false }) },
        )
    }
    var refreshing by remember { mutableStateOf(false) }
    LaunchedEffect(refreshing) {
        if (refreshing) {
            // The connection reports back on its own; keep the spinner long enough to be seen.
            delay(900L)
            refreshing = false
        }
    }
    val content: @Composable () -> Unit = {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = navigationBar + bottomSpace),
            verticalArrangement = Arrangement.spacedBy(GroupGap),
        ) {
            item(key = "status") {
                StatusLines(vm, mission, reach, hostName, isDemo, isCloud, digest, links)
            }
            if (canSearch) item(key = "search") { SearchField(query) { query = it } }
            shown.forEach { group ->
                item(key = "header-${group.section}") {
                    SectionHeader(group.title) {
                        val canClear = group.section == InboxSection.FAILED &&
                            reach == Reach.ONLINE && mission.dismissibleErrorSessions.size > 1
                        if (canClear) {
                            QuietButton(stringResource(R.string.inbox_clear_failed), onClick = { askToClear = true })
                        }
                    }
                }
                itemsIndexed(group.rows, key = { _, row -> row.sessionKey }) { index, row ->
                    SessionRow(
                        vm = vm,
                        row = row,
                        index = index,
                        count = group.rows.size,
                        isSelected = row.sessionKey == selectedKey,
                        isOnline = reach == Reach.ONLINE,
                        capabilities = capabilities,
                        hostName = hostName,
                        onOpen = { links.onOpenSession(row.sessionKey) },
                        modifier = Modifier.animateItem(),
                    )
                }
            }
            if (shown.isEmpty() && words.isNotEmpty()) {
                item(key = "nothing") {
                    Text(
                        stringResource(R.string.inbox_search_nothing, query.trim()),
                        style = MaterialTheme.typography.bodyLarge,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier
                            .padding(ScreenMargin * 2)
                            .semantics { liveRegion = LiveRegionMode.Polite },
                    )
                }
            }
            if (footer != null) item(key = "limits") { footer() }
        }
    }
    if (isDemo) {
        content()
    } else {
        PullToRefreshBox(
            isRefreshing = refreshing,
            onRefresh = {
                refreshing = true
                vm.retryNow()
            },
        ) { content() }
    }
}

@Composable
private fun SearchField(query: String, onChange: (String) -> Unit) {
    val focus = LocalFocusManager.current
    PillField(
        value = query,
        onValueChange = onChange,
        placeholder = stringResource(R.string.inbox_search),
        singleLine = true,
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { focus.clearFocus() }),
        leading = {
            Icon(
                Icons.Outlined.Search,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        },
        trailing = {
            if (query.isNotEmpty()) {
                IconButton(onClick = { onChange("") }) {
                    Icon(Icons.Outlined.Close, stringResource(R.string.inbox_search_clear))
                }
            }
        },
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = ScreenMargin, vertical = 4.dp),
    )
}

/** Quiet lines above the sections: sample data, connection, what happened while away. */
@Composable
private fun StatusLines(
    vm: HerdallAndroidViewModel,
    mission: MissionControlUiState,
    reach: Reach,
    hostName: String,
    isDemo: Boolean,
    isCloud: Boolean,
    digest: CatchUpDigest?,
    links: InboxLinks,
) {
    Column(Modifier.padding(horizontal = ScreenMargin * 2)) {
        if (isDemo) {
            StatusLine(stringResource(R.string.demo_line), stringResource(R.string.inbox_unpaired_title)) {
                vm.exitDemoMode()
                links.onPair()
            }
        }
        when (reach) {
            Reach.OFFLINE -> StatusLine(
                offlineLine(hostName, isCloud),
                stringResource(R.string.action_retry),
                vm::retryNow,
            )
            Reach.CONNECTING -> StatusLine(stringResource(R.string.inbox_connecting, hostName))
            else -> Unit
        }
        val away = digest?.let { awayLine(it) }
        if (away != null) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    away,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.weight(1f),
                )
                IconButton(onClick = vm::dismissCatchUpDigest) {
                    Icon(
                        Icons.Outlined.Close,
                        stringResource(R.string.action_close),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        } else if (reach == Reach.ONLINE && !isDemo && mission.needsYouCount == 0) {
            StatusLine(stringResource(R.string.inbox_nothing_needs_you))
        }
        val power = mission.host.power
        val isWorking = mission.sessions.values.any { it.status == SessionStatus.RUNNING }
        if (reach == Reach.ONLINE && isWorking && power != null && !power.onAc && !power.awakeGuardActive) {
            StatusLine(stringResource(R.string.inbox_on_battery, hostName))
        }
    }
}

@Composable
private fun StatusLine(text: String, action: String? = null, onAction: () -> Unit = {}) {
    val line: @Composable (Modifier) -> Unit = { modifier ->
        Text(
            text,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = modifier.semantics { liveRegion = LiveRegionMode.Polite },
        )
    }
    if (isLargeText()) {
        Column {
            line(Modifier)
            if (action != null) QuietButton(action, onAction, Modifier.offset(x = (-12).dp))
        }
        return
    }
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = if (action == null) 28.dp else 48.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        line(Modifier.weight(1f))
        if (action != null) QuietButton(action, onAction)
    }
}

@Composable
private fun awayLine(digest: CatchUpDigest): String? {
    if (!digest.hasNoteworthyActivity) return null
    val parts = buildList {
        if (digest.completedTurns > 0) {
            add(pluralStringResource(R.plurals.inbox_away_done, digest.completedTurns, digest.completedTurns))
        }
        if (digest.errorCount > 0) {
            add(pluralStringResource(R.plurals.inbox_away_failed, digest.errorCount, digest.errorCount))
        }
        if (digest.waitingCount > 0) {
            add(pluralStringResource(R.plurals.inbox_away_waiting, digest.waitingCount, digest.waitingCount))
        }
        if (isEmpty() && digest.filesTouchedCount > 0) {
            add(pluralStringResource(R.plurals.inbox_away_files, digest.filesTouchedCount, digest.filesTouchedCount))
        }
    }
    if (parts.isEmpty()) return null
    return stringResource(R.string.inbox_away, parts.joinToString(", "))
}

// region Without sessions

@Composable
private fun EmptyInbox(
    vm: HerdallAndroidViewModel,
    reach: Reach,
    isLoaded: Boolean,
    hostName: String,
    isDemo: Boolean,
    isCloud: Boolean,
    links: InboxLinks,
) {
    val found by vm.discoveredLanHost.collectAsStateWithLifecycle()
    val hostId by vm.activeHostId.collectAsStateWithLifecycle()
    when (reach) {
        Reach.UNPAIRED -> EmptyState(
            title = stringResource(R.string.inbox_unpaired_title),
            text = listOfNotNull(
                stringResource(R.string.inbox_unpaired_text),
                found?.let { stringResource(R.string.inbox_unpaired_found, it) },
            ).joinToString("\n\n"),
        ) {
            PrimaryButton(stringResource(R.string.pairing_scan), links.onPair, Modifier.fillMaxWidth())
            TonalButton(stringResource(R.string.demo_try), vm::enterDemoMode, Modifier.fillMaxWidth())
        }
        Reach.REVOKED -> EmptyState(
            title = stringResource(R.string.inbox_revoked_title),
            text = stringResource(R.string.inbox_revoked_text),
        ) {
            PrimaryButton(stringResource(R.string.inbox_revoked_pair), links.onPair, Modifier.fillMaxWidth())
            hostId?.let { id ->
                TonalButton(stringResource(R.string.computer_forget), { vm.unpairHost(id) }, Modifier.fillMaxWidth())
            }
        }
        Reach.OFFLINE -> EmptyState(
            title = offlineLine(hostName, isCloud),
            text = stringResource(if (isCloud) R.string.inbox_cloud_offline_text else R.string.inbox_offline_text),
        ) {
            PrimaryButton(stringResource(R.string.action_retry), vm::retryNow, Modifier.fillMaxWidth())
        }
        else -> if (reach == Reach.CONNECTING || (!isLoaded && !isDemo)) {
            EmptyState(title = stringResource(R.string.inbox_connecting, hostName), text = null, isBusy = true)
        } else {
            EmptyState(
                title = stringResource(R.string.inbox_empty_title),
                text = if (isCloud) {
                    stringResource(R.string.inbox_cloud_empty_text)
                } else {
                    stringResource(R.string.inbox_empty_text, hostName)
                },
            )
        }
    }
}

/** One sentence, one explanation and at most two buttons, on the left like everything else. */
@Composable
internal fun EmptyState(
    title: String,
    text: String?,
    isBusy: Boolean = false,
    actions: (@Composable () -> Unit)? = null,
) {
    Column(
        Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .widthIn(max = 480.dp)
            .padding(horizontal = 32.dp, vertical = 24.dp)
            .navigationBarsPadding(),
    ) {
        if (isBusy) {
            CircularProgressIndicator(Modifier.padding(bottom = 20.dp))
        }
        Text(
            title,
            style = MaterialTheme.typography.headlineSmall,
            modifier = Modifier.semantics {
                heading()
                liveRegion = LiveRegionMode.Polite
            },
        )
        if (text != null) {
            Spacer(Modifier.height(8.dp))
            Text(
                text,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        if (actions != null) {
            Spacer(Modifier.height(24.dp))
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { actions() }
        }
    }
}

// endregion
