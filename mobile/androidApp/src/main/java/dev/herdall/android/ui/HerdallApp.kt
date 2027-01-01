package dev.herdall.android.ui

import android.net.Uri
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavBackStackEntry
import androidx.navigation.NavHostController
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.R
import dev.herdall.android.service.CrashReportAnswer
import dev.herdall.android.ui.activity.ActivityLogScreen
import dev.herdall.android.ui.common.QuietButton
import dev.herdall.android.ui.handoff.HandoffSheet
import dev.herdall.android.ui.inbox.InboxLinks
import dev.herdall.android.ui.inbox.InboxScreen
import dev.herdall.android.ui.history.HistoryScreen
import dev.herdall.android.ui.limits.LimitsScreen
import dev.herdall.android.ui.pairing.PairingScreen
import dev.herdall.android.ui.preview.FilePreviewScreen
import dev.herdall.android.ui.screenshot.ScreenshotScreen
import dev.herdall.android.ui.session.SessionLinks
import dev.herdall.android.ui.session.SessionScreen
import dev.herdall.android.ui.settings.ComputerScreen
import dev.herdall.android.ui.settings.SettingsScreen
import dev.herdall.shared.a2ui.MissionControlUiState
import dev.herdall.shared.model.SessionStatus

private object Route {
    const val INBOX = "inbox"
    const val LIMITS = "limits"
    const val HISTORY = "history"
    const val SETTINGS = "settings"
    const val PAIR = "pair"
    const val SESSION = "session/{key}?gate={gate}"
    const val LOG = "log/{key}"
    const val FILE = "file/{key}/{path}"
    const val COMPUTER = "computer/{id}"

    fun session(key: String, gate: String?): String =
        "session/${Uri.encode(key)}" + if (gate != null) "?gate=${Uri.encode(gate)}" else ""

    fun log(key: String): String = "log/${Uri.encode(key)}"
    fun file(key: String, path: String): String = "file/${Uri.encode(key)}/${Uri.encode(path)}"
    fun computer(id: String): String = "computer/${Uri.encode(id)}"
}

private fun NavBackStackEntry.text(name: String): String = arguments?.getString(name).orEmpty()

/** Back to the list, then [route]; a second tap or a notification never stacks two sessions. */
private fun NavHostController.openFromInbox(route: String) = navigate(route) { popUpTo(Route.INBOX) }

private const val LIST_PANE = 380
private const val TWO_PANE_FROM = 720

/**
 * The whole app: one list and what it leads to. On wide screens the session opens next to the list,
 * otherwise over it. This is also the only place that says which session the computer should stream.
 */
@Composable
internal fun HerdallApp(vm: HerdallAndroidViewModel, onAskForNotifications: () -> Unit) {
    val nav = rememberNavController()
    val snackbar = remember { SnackbarHostState() }
    val mission by vm.missionState.collectAsStateWithLifecycle()
    val history by vm.historyState.collectAsStateWithLifecycle()
    val pairedHost by vm.pairedHost.collectAsStateWithLifecycle()
    val configuration = LocalConfiguration.current
    val isWide = configuration.screenWidthDp >= TWO_PANE_FROM && configuration.screenHeightDp >= 480
    var selectedKey by rememberSaveable { mutableStateOf<String?>(null) }
    var selectedGate by rememberSaveable { mutableStateOf<String?>(null) }

    fun openSession(key: String, gate: String? = null) {
        if (isWide) {
            selectedKey = key
            selectedGate = gate
            nav.popBackStack(Route.INBOX, inclusive = false)
        } else {
            nav.openFromInbox(Route.session(key, gate))
        }
    }

    val entry by nav.currentBackStackEntryAsState()
    val route = entry?.destination?.route
    KeepSessionWhileFolding(nav, isWide, route, entry, selectedKey, selectedGate) { key, gate ->
        selectedKey = key
        selectedGate = gate
    }

    val streamedKey = when (route) {
        Route.SESSION, Route.LOG, Route.FILE -> entry?.text("key")
        else -> selectedKey.takeIf { isWide }
    }
    LaunchedEffect(streamedKey) {
        if (streamedKey.isNullOrEmpty()) vm.closeSessionDetail() else vm.openSessionDetail(streamedKey)
    }

    LaunchedEffect(pairedHost?.hostId) { if (pairedHost != null) onAskForNotifications() }
    HandleRequests(vm, nav, mission) { key, gate -> openSession(key, gate) }
    ShowMessages(vm, snackbar)
    TurnHaptics(mission)

    // Only the screen in front goes back. A second tap while it slides away would close the list too.
    val back: () -> Unit = {
        val isInFront = nav.currentBackStackEntry?.lifecycle?.currentState == Lifecycle.State.RESUMED
        if (isInFront && nav.previousBackStackEntry != null) nav.popBackStack()
    }

    val inboxLinks = InboxLinks(
        onOpenSession = { openSession(it) },
        onOpenLimits = { nav.openFromInbox(Route.LIMITS) },
        onOpenHistory = { nav.openFromInbox(Route.HISTORY) },
        onOpenSettings = { nav.openFromInbox(Route.SETTINGS) },
        onPair = { nav.openFromInbox(Route.PAIR) },
    )
    val toInbox: () -> Unit = {
        selectedKey = null
        nav.popBackStack(Route.INBOX, inclusive = false)
    }
    fun sessionLinks(onBack: () -> Unit = toInbox): SessionLinks = SessionLinks(
        onBack = onBack,
        onAnswered = { if (!isWide) toInbox() },
        onOpenSession = { openSession(it) },
        onOpenFile = { key, path -> nav.navigate(Route.file(key, path)) },
        onOpenLog = { nav.navigate(Route.log(it)) },
    )

    NavHost(
        navController = nav,
        startDestination = Route.INBOX,
        // A camera cutout at the side moves the whole screen, so every column keeps one edge.
        modifier = Modifier
            .background(MaterialTheme.colorScheme.background)
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)),
        enterTransition = { forwardIn },
        exitTransition = { forwardOut },
        popEnterTransition = { backIn },
        popExitTransition = { backOut },
    ) {
        composable(Route.INBOX) {
            if (!isWide) {
                InboxScreen(vm, selectedKey = null, snackbar = snackbar, links = inboxLinks)
                return@composable
            }
            val shown = selectedKey?.takeIf { it in mission.sessions || history.session(it) != null }
            // One message must not appear in both panes.
            val silent = remember { SnackbarHostState() }
            Row(Modifier.fillMaxSize()) {
                Box(Modifier.width(LIST_PANE.dp)) {
                    InboxScreen(vm, shown, if (shown == null) snackbar else silent, inboxLinks)
                }
                Box(Modifier.weight(1f)) {
                    if (shown == null) {
                        NothingSelected(hasSessions = mission.sessions.isNotEmpty())
                    } else {
                        // Every session starts at its top and with nothing left from the one before.
                        key(shown) {
                            SessionScreen(vm, shown, selectedGate, showBack = false, snackbar, sessionLinks())
                        }
                    }
                }
            }
        }
        composable(
            Route.SESSION,
            arguments = listOf(
                navArgument("key") { type = NavType.StringType },
                navArgument("gate") {
                    type = NavType.StringType
                    nullable = true
                    defaultValue = null
                },
            ),
        ) { item ->
            SessionScreen(
                vm = vm,
                sessionKey = item.text("key"),
                focusGateId = item.arguments?.getString("gate"),
                showBack = true,
                snackbar = snackbar,
                // Opened from the history it goes back there.
                links = sessionLinks(if (nav.previousBackStackEntry?.destination?.route == Route.HISTORY) back else toInbox),
            )
        }
        composable(Route.LIMITS) { LimitsScreen(vm, onBack = back) }
        composable(Route.HISTORY) {
            HistoryScreen(
                vm = vm,
                onBack = back,
                onOpen = { key -> if (isWide) openSession(key) else nav.navigate(Route.session(key, null)) },
            )
        }
        composable(Route.LOG) { ActivityLogScreen(vm, it.text("key"), onBack = back) }
        composable(Route.FILE) { FilePreviewScreen(vm, it.text("key"), it.text("path"), onBack = back) }
        composable(Route.COMPUTER) {
            ComputerScreen(vm, it.text("id"), onBack = back, onUse = toInbox)
        }
        composable(Route.PAIR) { PairingScreen(vm, onBack = back, onPaired = toInbox) }
        composable(Route.SETTINGS) {
            SettingsScreen(
                vm = vm,
                onBack = back,
                onOpenComputer = { id -> nav.navigate(Route.computer(id)) },
                onPair = {
                    vm.exitDemoMode()
                    nav.navigate(Route.PAIR)
                },
                onLeaveDemo = {
                    vm.exitDemoMode()
                    toInbox()
                },
                onEnterDemo = {
                    vm.enterDemoMode()
                    toInbox()
                },
            )
        }
    }

    val handoffKey by vm.handoffSheetSession.collectAsStateWithLifecycle()
    handoffKey?.let { key ->
        val session = mission.sessions[key] ?: history.session(key)
        if (session != null) HandoffSheet(vm, session) else LaunchedEffect(key) { vm.closeHandoff() }
    }
    val draft by vm.pendingInboxDraft.collectAsStateWithLifecycle()
    draft?.let { ScreenshotScreen(vm, it) }

    val asksAboutCrash by vm.crashReports.asks.collectAsStateWithLifecycle()
    if (asksAboutCrash) CrashReportDialog(vm.crashReports::answer)
}

/** After a crash. Leaving it without an answer keeps the report on the phone, and the next start asks again. */
@Composable
private fun CrashReportDialog(onAnswer: (CrashReportAnswer) -> Unit) {
    var isOpen by rememberSaveable { mutableStateOf(true) }
    if (!isOpen) return
    AlertDialog(
        onDismissRequest = { isOpen = false },
        title = { Text(stringResource(R.string.crash_title)) },
        text = { Text(stringResource(R.string.crash_text)) },
        // Three answers do not fit side by side on a phone, so they are stacked, in the iPhone's order.
        confirmButton = {
            Column(horizontalAlignment = Alignment.End) {
                QuietButton(stringResource(R.string.crash_send), onClick = { onAnswer(CrashReportAnswer.SEND) })
                QuietButton(stringResource(R.string.crash_always), onClick = { onAnswer(CrashReportAnswer.ALWAYS_SEND) })
                QuietButton(stringResource(R.string.crash_delete), onClick = { onAnswer(CrashReportAnswer.DELETE) })
            }
        },
    )
}

@Composable
private fun NothingSelected(hasSessions: Boolean) {
    Box(
        Modifier
            .fillMaxSize()
            .padding(32.dp),
        contentAlignment = Alignment.Center,
    ) {
        if (hasSessions) {
            Text(
                stringResource(R.string.inbox_choose),
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

/** Unfolding or rotating moves the open session into the second pane, folding brings it back on top. */
@Composable
private fun KeepSessionWhileFolding(
    nav: NavHostController,
    isWide: Boolean,
    route: String?,
    entry: NavBackStackEntry?,
    selectedKey: String?,
    selectedGate: String?,
    onSelect: (String?, String?) -> Unit,
) {
    LaunchedEffect(isWide, route) {
        if (route == null) return@LaunchedEffect
        if (isWide && route == Route.SESSION) {
            onSelect(entry?.text("key"), entry?.arguments?.getString("gate"))
            nav.popBackStack(Route.INBOX, inclusive = false)
        } else if (!isWide && route == Route.INBOX && selectedKey != null) {
            onSelect(null, null)
            nav.openFromInbox(Route.session(selectedKey, selectedGate))
        }
    }
}

/** Deep links, notifications and shared links that ask for a screen. */
@Composable
private fun HandleRequests(
    vm: HerdallAndroidViewModel,
    nav: NavHostController,
    mission: MissionControlUiState,
    onOpenSession: (String, String?) -> Unit,
) {
    val toPair by vm.navigateToPair.collectAsStateWithLifecycle()
    LaunchedEffect(toPair) {
        if (toPair) {
            vm.consumeNavigateToPair()
            nav.openFromInbox(Route.PAIR)
        }
    }
    val toLimits by vm.pendingOpenLimits.collectAsStateWithLifecycle()
    LaunchedEffect(toLimits) {
        if (toLimits) {
            vm.consumeOpenLimits()
            nav.openFromInbox(Route.LIMITS)
        }
    }
    val key by vm.pendingSessionDeepLinkKey.collectAsStateWithLifecycle()
    val gate by vm.pendingSessionDeepLinkGateId.collectAsStateWithLifecycle()
    LaunchedEffect(key, gate, mission.isInitialLoaded) {
        val target = key?.takeIf { it.isNotBlank() } ?: return@LaunchedEffect
        // Before the first snapshot nobody knows whether the session still exists.
        if (!mission.isInitialLoaded && target !in mission.sessions) return@LaunchedEffect
        val targetGate = gate?.takeIf { it.isNotBlank() }
        vm.consumeSessionDeepLink()
        onOpenSession(target, targetGate)
    }
}

/** What went wrong stays until it is read; what went well goes away on its own. */
@Composable
private fun ShowMessages(vm: HerdallAndroidViewModel, snackbar: SnackbarHostState) {
    val error by vm.actionError.collectAsStateWithLifecycle()
    val canRetry by vm.canRetryActionError.collectAsStateWithLifecycle()
    val notice by vm.inboxNotice.collectAsStateWithLifecycle()
    val retry = stringResource(R.string.action_retry)
    LaunchedEffect(error, canRetry) {
        val message = error?.takeIf { it.isNotBlank() } ?: return@LaunchedEffect
        val result = snackbar.showSnackbar(
            message = message,
            actionLabel = if (canRetry) retry else null,
            withDismissAction = true,
            duration = SnackbarDuration.Indefinite,
        )
        if (result == SnackbarResult.ActionPerformed) vm.retryActionError() else vm.clearActionError()
    }
    LaunchedEffect(notice) {
        val message = notice?.takeIf { it.isNotBlank() } ?: return@LaunchedEffect
        snackbar.showSnackbar(message, duration = SnackbarDuration.Short)
        vm.clearInboxNotice()
    }
}

/** One strong tick when a working agent needs somebody, a light one when it is done. */
@Composable
private fun TurnHaptics(mission: MissionControlUiState) {
    val haptics = LocalHapticFeedback.current
    var before by remember { mutableStateOf<Map<String, SessionStatus>?>(null) }
    LaunchedEffect(mission) {
        if (!mission.isInitialLoaded) return@LaunchedEffect
        val last = before
        before = mission.sessions.mapValues { it.value.status }
        if (last == null) return@LaunchedEffect
        val changed = mission.sessions.values.filter {
            !it.muted && last[it.sessionKey] == SessionStatus.RUNNING && it.status != SessionStatus.RUNNING
        }
        val needsSomebody = changed.any { it.status == SessionStatus.WAITING_INPUT || it.status == SessionStatus.ERROR }
        when {
            needsSomebody -> haptics.performHapticFeedback(HapticFeedbackType.LongPress)
            changed.any { it.isCompletedState } -> haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
        }
    }
}

private const val MOVE_MS = 280

private val forwardIn: EnterTransition = slideInHorizontally(tween(MOVE_MS)) { it / 5 } + fadeIn(tween(MOVE_MS))
private val forwardOut: ExitTransition = slideOutHorizontally(tween(MOVE_MS)) { -it / 8 } + fadeOut(tween(MOVE_MS / 2))
private val backIn: EnterTransition = slideInHorizontally(tween(MOVE_MS)) { -it / 8 } + fadeIn(tween(MOVE_MS))
private val backOut: ExitTransition = slideOutHorizontally(tween(MOVE_MS)) { it / 5 } + fadeOut(tween(MOVE_MS / 2))
