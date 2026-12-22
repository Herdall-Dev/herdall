package dev.herdall.android

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import dev.herdall.android.ui.components.AirDropScreenshotSheet
import dev.herdall.android.ui.components.FilePreviewScreen
import dev.herdall.android.ui.components.gate.SessionWorkspaceScreen
import dev.herdall.android.ui.components.steer.GuidedHandoffSheetContent
import dev.herdall.android.ui.screens.MissionControlScreen
import dev.herdall.android.ui.screens.PairHostScreen
import dev.herdall.android.ui.theme.HerdallTheme
import dev.herdall.android.ui.theme.LocalHerdallPalette
import dev.herdall.shared.model.hostDisplayName
import dev.herdall.shared.model.parseSessionDeepLink
import java.net.URLDecoder
import java.net.URLEncoder

class MainActivity : ComponentActivity() {
    private val vm: HerdallAndroidViewModel by viewModels()

    private val notificationPermLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (granted) {
            vm.onNotificationPermissionGranted()
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        if (savedInstanceState == null) {
            handleDeepLink(intent)
        }

        setContent {
            HerdallTheme {
                HerdallAppNav(
                    vm = vm,
                    onRequestNotificationsIfNeeded = ::requestNotificationPermissionIfNeeded,
                )
            }
        }
    }

    override fun onStart() {
        super.onStart()
        vm.onForeground()
    }

    override fun onStop() {
        vm.onBackground()
        super.onStop()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleDeepLink(intent)
    }

    private fun requestNotificationPermissionIfNeeded() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            notificationPermLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    private fun handleDeepLink(intent: Intent?) {
        if ((applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0 &&
            intent?.getBooleanExtra("demo", false) == true
        ) {
            intent.removeExtra("demo")
            vm.enterDemoMode()
            val selectKey = intent.getStringExtra("select_session")?.trim()?.takeIf { it.isNotEmpty() }
            intent.removeExtra("select_session")
            if (selectKey != null) {
                vm.onSessionDeepLink(selectKey, null, null)
            }
            return
        }
        if (intent?.action == Intent.ACTION_SEND && intent.type?.startsWith("image/") == true) {
            val streamUri: Uri? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
            } else {
                @Suppress("DEPRECATION")
                intent.getParcelableExtra(Intent.EXTRA_STREAM)
            }
            val imageUri: Uri? = streamUri
                ?: intent.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.uri
            if (imageUri != null) {
                val caption = intent.getStringExtra(Intent.EXTRA_TEXT)?.trim()?.takeIf { it.isNotEmpty() }
                intent.action = null
                intent.removeExtra(Intent.EXTRA_STREAM)
                intent.clipData = null
                vm.handleSharedImage(imageUri, caption)
                return
            }
        }
        val uri = intent?.data?.toString() ?: return
        if (uri.startsWith("herdall://pair?")) {
            intent.data = null
            vm.onDeepLinkReceived(uri)
            return
        }
        val target = parseSessionDeepLink(uri)
        if (target != null && target.sessionKey.isNotBlank()) {
            intent.data = null
            vm.onSessionDeepLink(target.sessionKey, target.hostId, target.gateId)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun HerdallAppNav(
    vm: HerdallAndroidViewModel,
    onRequestNotificationsIfNeeded: () -> Unit,
) {
    val nav = rememberNavController()
    val mission by vm.missionState.collectAsStateWithLifecycle()
    val detail by vm.detailState.collectAsStateWithLifecycle()
    val connection by vm.connectionState.collectAsStateWithLifecycle()
    val pairedHost by vm.pairedHost.collectAsStateWithLifecycle()
    val pairedHosts by vm.pairedHosts.collectAsStateWithLifecycle()
    val activeHostId by vm.activeHostId.collectAsStateWithLifecycle()
    val actionError by vm.actionError.collectAsStateWithLifecycle()
    val canRetryActionError by vm.canRetryActionError.collectAsStateWithLifecycle()
    val gateBusyIds by vm.gateBusyIds.collectAsStateWithLifecycle()
    val gateExtendBusyIds by vm.gateExtendBusyIds.collectAsStateWithLifecycle()
    val hostCapabilities by vm.hostCapabilities.collectAsStateWithLifecycle()
    val steeringBusy by vm.steeringBusy.collectAsStateWithLifecycle()
    val catchUpDigest by vm.catchUpDigest.collectAsStateWithLifecycle()
    val inboxBusy by vm.inboxBusy.collectAsStateWithLifecycle()
    val ruleRevokeBusyKeys by vm.ruleRevokeBusyKeys.collectAsStateWithLifecycle()
    val inboxNotice by vm.inboxNotice.collectAsStateWithLifecycle()
    val handoffState by vm.handoffState.collectAsStateWithLifecycle()
    val handoffBusy by vm.handoffBusy.collectAsStateWithLifecycle()
    val handoffError by vm.handoffError.collectAsStateWithLifecycle()
    val showRunway by vm.showRunway.collectAsStateWithLifecycle()
    val showIdleFlightLog by vm.showIdleFlightLog.collectAsStateWithLifecycle()
    val showApprovalCards by vm.showApprovalCards.collectAsStateWithLifecycle()
    val showHandoffPrompts by vm.showHandoffPrompts.collectAsStateWithLifecycle()
    val seenOutcomes by vm.seenOutcomes.collectAsStateWithLifecycle()
    val showFlightLog by vm.showFlightLog.collectAsStateWithLifecycle()
    val showHandoffSheet by vm.showHandoffSheet.collectAsStateWithLifecycle()
    val pairingBusy by vm.pairingBusy.collectAsStateWithLifecycle()
    val pairingError by vm.pairingError.collectAsStateWithLifecycle()
    val pairUriInput by vm.pairUriInput.collectAsStateWithLifecycle()
    val navigateToPair by vm.navigateToPair.collectAsStateWithLifecycle()
    val discoveredLanHost by vm.discoveredLanHost.collectAsStateWithLifecycle()
    val isDemoMode by vm.isDemoMode.collectAsStateWithLifecycle()
    val liveMonitorEnabled by vm.liveMonitorEnabled.collectAsStateWithLifecycle()
    val fcmTokenSynced by vm.fcmTokenSynced.collectAsStateWithLifecycle()
    val pendingSessionDeepLinkKey by vm.pendingSessionDeepLinkKey.collectAsStateWithLifecycle()
    val pendingSessionDeepLinkGateId by vm.pendingSessionDeepLinkGateId.collectAsStateWithLifecycle()
    val pendingInboxDraft by vm.pendingInboxDraft.collectAsStateWithLifecycle()

    LaunchedEffect(pairedHost) {
        if (pairedHost != null) {
            onRequestNotificationsIfNeeded()
        }
    }

    LaunchedEffect(navigateToPair) {
        if (navigateToPair) {
            vm.consumeNavigateToPair()
            nav.navigate("pair") {
                launchSingleTop = true
            }
        }
    }

    LaunchedEffect(pendingSessionDeepLinkKey, pendingSessionDeepLinkGateId, mission.isInitialLoaded) {
        val targetKey = pendingSessionDeepLinkKey?.takeIf { it.isNotBlank() } ?: return@LaunchedEffect
        val targetGate = pendingSessionDeepLinkGateId?.takeIf { it.isNotBlank() }
        if (mission.isInitialLoaded || mission.sessions.containsKey(targetKey)) {
            vm.consumeSessionDeepLink()
            val encoded = URLEncoder.encode(targetKey, "UTF-8")
            val route = if (targetGate != null) {
                "detail/$encoded?gate=${URLEncoder.encode(targetGate, "UTF-8")}"
            } else {
                "detail/$encoded"
            }
            nav.navigate(route) {
                popUpTo("mission") { inclusive = false }
                launchSingleTop = true
            }
        }
    }

    LaunchedEffect(pendingInboxDraft?.id) {
        if (pendingInboxDraft != null) {
            nav.popBackStack("mission", inclusive = false)
        }
    }

    NavHost(navController = nav, startDestination = "mission") {
        composable("mission") {
            MissionControlScreen(
                mission = mission,
                seenOutcomes = seenOutcomes,
                connection = connection,
                pairedHostName = pairedHost?.hostName,
                pairedHosts = pairedHosts,
                activeHostId = activeHostId,
                onSwitchHost = vm::switchHost,
                onUnpairHost = vm::unpairHost,
                discoveredLanHost = discoveredLanHost,
                isDemoMode = isDemoMode,
                actionError = actionError,
                canRetryActionError = canRetryActionError,
                onRetryActionError = vm::retryActionError,
                gateBusyIds = gateBusyIds,
                showApprovalCardsPref = showApprovalCards,
                showHandoffPromptsPref = showHandoffPrompts,
                showFlightLog = showFlightLog,
                showHandoffSheet = showHandoffSheet,
                handoffState = handoffState,
                handoffBusy = handoffBusy,
                handoffError = handoffError,
                onConsumeShowFlightLog = { vm.setShowFlightLog(false) },
                onRequestHandoff = vm::openHandoff,
                onDismissHandoff = vm::clearHandoff,
                onClearError = vm::clearActionError,
                onOpenPair = { nav.navigate("pair") },
                onUnpair = vm::unpair,
                onRetry = vm::retryNow,
                onEnterDemo = vm::enterDemoMode,
                onExitDemo = vm::exitDemoMode,
                onNavigateToSession = { key ->
                    val encoded = URLEncoder.encode(key, "UTF-8")
                    nav.navigate("detail/$encoded")
                },
                onMarkOutcomeSeen = vm::markOutcomeSeen,
                onDismissAllErrors = vm::dismissAllErrors,
                onDecideGate = vm::decideGate,
                canApproveRemote = hostCapabilities.canApprove,
                catchUpDigest = catchUpDigest,
                inboxEnabled = hostCapabilities.inboxEnabled,
                remoteHandoffEnabled = hostCapabilities.remoteHandoffEnabled,
                inboxBusy = inboxBusy,
                inboxNotice = inboxNotice,
                onDismissCatchUpDigest = vm::dismissCatchUpDigest,
                onClearInboxNotice = vm::clearInboxNotice,
                pendingInboxDraft = pendingInboxDraft,
                onDismissInboxDraft = vm::dismissPendingInboxDraft,
                onSendAnnotatedInboxDraft = vm::sendAnnotatedInboxDraft,
                onLaunchPlanHandoff = vm::launchRemotePlanHandoff,
            )
        }
        composable(
            route = "detail/{sessionKey}?gate={gateId}",
            arguments = listOf(
                navArgument("sessionKey") { type = NavType.StringType },
                navArgument("gateId") {
                    type = NavType.StringType
                    nullable = true
                    defaultValue = null
                },
            ),
        ) { entry ->
            val rawKey = entry.arguments?.getString("sessionKey").orEmpty()
            val sessionKey = runCatching { URLDecoder.decode(rawKey, "UTF-8") }.getOrDefault(rawKey)
            val rawGate = entry.arguments?.getString("gateId")
            val focusGateId = rawGate?.let { runCatching { URLDecoder.decode(it, "UTF-8") }.getOrDefault(it) }
            val approvalHostName = hostDisplayName(pairedHost?.hostName, mission.host.name)
            SessionWorkspaceScreen(
                sessionKey = sessionKey,
                focusGateId = focusGateId,
                mission = mission,
                detail = detail,
                approvalHostName = approvalHostName,
                showRunwayPref = showRunway,
                showApprovalCardsPref = showApprovalCards,
                showHandoffPromptsPref = showHandoffPrompts,
                gateBusyIds = gateBusyIds,
                gateExtendBusyIds = gateExtendBusyIds,
                ruleRevokeBusyKeys = ruleRevokeBusyKeys,
                canSteer = hostCapabilities.steeringEnabled && hostCapabilities.canSteer,
                steeringBusy = steeringBusy,
                inboxEnabled = hostCapabilities.inboxEnabled,
                inboxBusy = inboxBusy,
                handoffState = handoffState,
                handoffBusy = handoffBusy,
                handoffError = handoffError,
                remoteHandoffEnabled = hostCapabilities.remoteHandoffEnabled,
                remoteIdleReplyEnabled = hostCapabilities.remoteIdleReplyEnabled,
                filePreviewMode = hostCapabilities.filePreviewMode,
                onBack = {
                    vm.closeSessionDetail()
                    nav.popBackStack()
                },
                onNavigateToSession = { nextKey ->
                    val encoded = URLEncoder.encode(nextKey, "UTF-8")
                    nav.navigate("detail/$encoded") {
                        popUpTo("mission") { inclusive = false }
                    }
                },
                onMarkOutcomeSeen = vm::markOutcomeSeen,
                onOpenSessionDetail = vm::openSessionDetail,
                onCloseSessionDetail = vm::closeSessionDetail,
                onPinToggle = vm::pinSession,
                onMuteToggle = vm::muteSession,
                onWatchToggle = vm::watchTurn,
                onDismiss = vm::dismissEnded,
                onDecideGate = vm::decideGate,
                onExtendGate = vm::extendGate,
                onRevokeSessionRule = vm::revokeSessionRule,
                onRequestHandoff = vm::openHandoff,
                onFetchHandoffInline = vm::fetchHandoffInline,
                onLaunchPlanHandoff = vm::launchRemotePlanHandoff,
                onEnqueueSteering = vm::enqueueSteering,
                onReplyIdleSession = vm::replyIdleSession,
                onCancelSteering = vm::cancelSteering,
                onRequestSafeBrake = vm::requestSafeBrake,
                onUploadInboxUri = { sk, uri, caption ->
                    vm.stageInboxImageUri(uri = uri, preferredSessionKey = sk, caption = caption)
                },
                onOpenFilePreview = { sk, rawPath ->
                    val encKey = URLEncoder.encode(sk, "UTF-8")
                    val encPath = URLEncoder.encode(rawPath, "UTF-8")
                    nav.navigate("file_preview/$encKey/$encPath")
                },
                onFetchFilePreview = { sk, p, m -> vm.fetchFilePreview(sk, p, m) },
            )
        }
        composable("file_preview/{sessionKey}/{encodedPath}") { entry ->
            val rawKey = entry.arguments?.getString("sessionKey").orEmpty()
            val rawEncPath = entry.arguments?.getString("encodedPath").orEmpty()
            val sk = runCatching { URLDecoder.decode(rawKey, "UTF-8") }.getOrDefault(rawKey)
            val path = runCatching { URLDecoder.decode(rawEncPath, "UTF-8") }.getOrDefault(rawEncPath)
            FilePreviewScreen(
                sessionKey = sk,
                rawPath = path,
                onFetch = { s, p, m -> vm.fetchFilePreview(s, p, m) },
                onBack = { nav.popBackStack() },
            )
        }
        composable("pair") {
            PairHostScreen(
                pairedHost = pairedHost,
                pairedHostCount = pairedHosts.size,
                pairingBusy = pairingBusy,
                pairingError = pairingError,
                manualUri = pairUriInput,
                liveMonitorEnabled = liveMonitorEnabled,
                fcmTokenSynced = fcmTokenSynced,
                isDemoMode = isDemoMode,
                hostCapabilities = hostCapabilities,
                showRunway = showRunway,
                showIdleFlightLog = showIdleFlightLog,
                showApprovalCards = showApprovalCards,
                showHandoffPrompts = showHandoffPrompts,
                onToggleLiveMonitor = vm::setLiveMonitorEnabled,
                onToggleRunway = vm::setShowRunway,
                onToggleIdleFlightLog = vm::setShowIdleFlightLog,
                onToggleApprovalCards = vm::setShowApprovalCards,
                onToggleHandoffPrompts = vm::setShowHandoffPrompts,
                onOpenFlightLog = {
                    vm.setShowFlightLog(true)
                    nav.popBackStack()
                },
                onManualUriChange = vm::updatePairUriInput,
                onPairUri = { uri ->
                    vm.pairWithUri(uri) {
                        nav.popBackStack()
                    }
                },
                onUnpair = vm::unpair,
                onBack = { nav.popBackStack() },
            )
        }
    }

    // Root-hosted overlays (accessible from BOTH Inbox and pushed SessionWorkspaceScreen)
    val palette = LocalHerdallPalette.current
    if (showHandoffSheet) {
        val handoffSheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        val handoffSessionKey = handoffState?.sessionKey ?: mission.orderedSessions.firstOrNull()?.sessionKey
        val liveHandoffSession = handoffSessionKey?.let { mission.sessions[it] }
        ModalBottomSheet(
            onDismissRequest = vm::clearHandoff,
            sheetState = handoffSheetState,
            shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp),
            containerColor = palette.canvas,
            contentColor = palette.textPrimary,
            dragHandle = { BottomSheetDefaults.DragHandle(color = palette.textMuted.copy(alpha = 0.45f)) },
        ) {
            GuidedHandoffSheetContent(
                response = handoffState,
                liveSession = liveHandoffSession,
                isBusy = handoffBusy,
                errorMessage = handoffError,
                canSteer = hostCapabilities.steeringEnabled && hostCapabilities.canSteer,
                steeringBusy = steeringBusy,
                remoteHandoffEnabled = hostCapabilities.remoteHandoffEnabled,
                onSelectTarget = { target ->
                    vm.openHandoff(handoffSessionKey, target)
                },
                onRequestBrake = handoffSessionKey?.let { sk ->
                    { vm.requestSafeBrake(sk, null) }
                },
                onLaunchPlanMode = { target ->
                    if (!handoffSessionKey.isNullOrBlank()) {
                        vm.launchRemotePlanHandoff(handoffSessionKey, target)
                    }
                },
                onRetry = {
                    vm.openHandoff(handoffSessionKey, handoffState?.recommendedTarget)
                },
                onClose = vm::clearHandoff,
            )
        }
    }

    val draft = pendingInboxDraft
    if (draft != null) {
        AirDropScreenshotSheet(
            draft = draft,
            mission = mission,
            connection = connection,
            isDemoMode = isDemoMode,
            inboxEnabled = hostCapabilities.inboxEnabled,
            inboxBusy = inboxBusy,
            onRetry = vm::retryNow,
            onDismiss = vm::dismissPendingInboxDraft,
            onSend = vm::sendAnnotatedInboxDraft,
        )
    }
}
