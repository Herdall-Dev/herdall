package dev.herdall.android.ui.session

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToDown
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.R
import dev.herdall.android.ui.common.PrimaryButton
import dev.herdall.android.ui.common.forSession
import dev.herdall.android.ui.common.rememberNow
import dev.herdall.android.ui.inbox.Reach
import dev.herdall.android.ui.inbox.reachOf
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.InboxSection
import dev.herdall.shared.model.LimitAdviceKind
import dev.herdall.shared.model.PendingGateInfo
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

/** An answer on its way. [session] is what the user answered; it stays on screen until it is through. */
internal data class SentAnswer(
    val session: SessionSnapshot,
    val gateId: String,
    val decision: GateDecision,
    /** Set once the agent went on. */
    val notice: String? = null,
)

/** Everything that leads away from a session. */
internal class SessionLinks(
    val onBack: () -> Unit,
    /** After an answer: back to the list, or stay where the list is next to the session. */
    val onAnswered: () -> Unit,
    val onOpenSession: (String) -> Unit,
    val onOpenFile: (sessionKey: String, path: String) -> Unit,
    val onOpenLog: (String) -> Unit,
)

private const val SENDING_MIN_MS = 500L
private const val NOTICE_MS = 1_200L

/** How long the list of the computer may be behind its own reply to an answer. */
private const val CATCH_UP_MS = 2_000L

/** A tap that comes sooner after a change was meant for what was there before. */
private const val SETTLE_MS = 500L

/** After a reconnect the list can still be the old one, without the request a notification is about. */
private const val FRESH_MS = 1_500L

/** Whether exactly [gate] is what the session waits for. */
internal fun SessionSnapshot.isAsking(gate: PendingGateInfo): Boolean =
    waiting?.gate?.let { it.gateId == gate.gateId && it.payloadDigest == gate.payloadDigest } == true

/** Ignores new touches while [isActive]. Scrolling that is under way goes on. */
private fun Modifier.ignoreTouches(isActive: () -> Boolean): Modifier = pointerInput(Unit) {
    awaitPointerEventScope {
        while (true) {
            val event = awaitPointerEvent(PointerEventPass.Initial)
            if (isActive()) event.changes.forEach { if (it.changedToDown()) it.consume() }
        }
    }
}

/**
 * One session: title, place, status, then exactly the content its state needs, then the actions.
 * [showBack] is false when the list is visible next to it.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SessionScreen(
    vm: HerdallAndroidViewModel,
    sessionKey: String,
    focusGateId: String?,
    showBack: Boolean,
    snackbar: SnackbarHostState,
    links: SessionLinks,
) {
    val mission by vm.missionState.collectAsStateWithLifecycle()
    val hostCapabilities by vm.hostCapabilities.collectAsStateWithLifecycle()
    val host by vm.pairedHost.collectAsStateWithLifecycle()
    val connection by vm.connectionState.collectAsStateWithLifecycle()
    val seenOutcomes by vm.seenOutcomes.collectAsStateWithLifecycle()
    val isDemo by vm.isDemoMode.collectAsStateWithLifecycle()
    val now = rememberNow()
    val haptics = LocalHapticFeedback.current

    val reach = reachOf(connection, host != null, isDemo)
    val latestReach by rememberUpdatedState(reach)
    val history by vm.historyState.collectAsStateWithLifecycle()
    val isListed = sessionKey in mission.sessions
    val live = mission.sessions[sessionKey] ?: history.session(sessionKey)
    val hostName = if (isDemo) mission.host.name else host?.hostName?.ifBlank { null } ?: mission.host.name
    var sent by remember(sessionKey) { mutableStateOf<SentAnswer?>(null) }
    val shown = sent?.session ?: live

    if (shown == null) {
        MissingSession(
            showBack = showBack,
            isLoaded = mission.isInitialLoaded || reach == Reach.UNPAIRED,
            isFromComputer = isDemo || host?.isCloud == false,
            onBack = links.onBack,
        )
        return
    }
    val capabilities = remember(hostCapabilities, shown) { hostCapabilities.forSession(shown) }

    LaunchedEffect(live?.lastEventAtMs, live?.status) {
        live?.let(vm::markOutcomeSeen)
    }

    val latestLinks by rememberUpdatedState(links)
    LaunchedEffect(sent?.gateId) {
        val answer = sent ?: return@LaunchedEffect
        fun openGateId() = vm.missionState.value.sessions[sessionKey]?.waiting?.gate?.gateId
        delay(SENDING_MIN_MS)
        vm.gateBusyIds.first { answer.gateId !in it }
        // Only the computer's reply says that the answer arrived. A request that went away can also
        // have expired or been answered there. Without the reply there is an error to read, and
        // buttons if the request is still open. Nothing is ever sent again on its own.
        if (answer.gateId !in vm.deliveredGateIds.value) {
            sent = null
            return@LaunchedEffect
        }
        if (answer.decision != GateDecision.DEFER_LOCAL) {
            sent = answer.copy(notice = answer.session.continuedNotice(denied = answer.decision == GateDecision.DENY))
            delay(NOTICE_MS)
            val next = openGateId()
            // The same agent may already ask the next thing; then this stays the place to be.
            if (next == null || next == answer.gateId) {
                latestLinks.onAnswered()
                delay(400L)
            }
        }
        withTimeoutOrNull(CATCH_UP_MS) { vm.missionState.first { openGateId() != answer.gateId } }
        sent = null
    }

    val gate = shown.waiting?.gate
    val limitAdvice = shown.limitAdvice(mission.quotas, now)?.let {
        // Nobody can leave a cloud session open so that it goes on by itself: its machine pauses.
        if (shown.cloud == null) it else it.copy(kind = LimitAdviceKind.HAND_OFF)
    }
    val box = shown.messageBox(capabilities, hostName, now, limitAdvice)
    val onScreen = gate?.gateId ?: box.kind.name
    var settledFor by remember(sessionKey) { mutableStateOf<String?>(null) }
    LaunchedEffect(onScreen) {
        delay(SETTLE_MS)
        settledFor = onScreen
    }
    val isSettling by rememberUpdatedState(settledFor != onScreen)

    fun decide(
        gate: PendingGateInfo,
        decision: GateDecision,
        reason: String? = null,
        answers: Map<String, String>? = null,
        remember: Boolean = false,
    ) {
        // SECURITY: only for the request that is open right now and was on screen long enough to be
        // the one the user meant, whatever the gesture or key press was that led here.
        val session = vm.missionState.value.sessions[sessionKey]?.takeIf { it.isAsking(gate) } ?: return
        if (sent != null || settledFor != gate.gateId || latestReach != Reach.ONLINE) return
        haptics.performHapticFeedback(
            when (decision) {
                GateDecision.ALLOW -> HapticFeedbackType.Confirm
                GateDecision.DENY -> HapticFeedbackType.Reject
                GateDecision.DEFER_LOCAL -> HapticFeedbackType.TextHandleMove
            },
        )
        vm.clearActionError()
        sent = SentAnswer(session, gate.gateId, decision)
        vm.decideGate(gate.gateId, gate.payloadDigest, decision, reason, answers, remember)
    }

    val pickImage = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) vm.stageInboxImageUri(uri, preferredSessionKey = sessionKey)
    }
    var showNote by rememberSaveable(sessionKey) { mutableStateOf(false) }
    var askPause by rememberSaveable(sessionKey) { mutableStateOf(false) }
    val suggestHandoff by vm.suggestHandoff.collectAsStateWithLifecycle()
    val otherRequests = remember(mission, seenOutcomes, sessionKey) {
        mission.inboxSections(seenOutcomes, System.currentTimeMillis())
            .firstOrNull { it.section == InboxSection.NEEDS_YOU }
            ?.rows.orEmpty().filter { !it.isMuted && it.sessionKey != sessionKey }
    }

    val nextRequest = otherRequests.firstOrNull()

    val scroll = rememberScrollState()
    val titleScrolledOff by remember { derivedStateOf { scroll.value > 160 } }
    val answer = remember(shown, capabilities, hostName, now) { shown.answerState(capabilities, hostName, now) }
    val focusIsGone = isFocusGone(sessionKey, focusGateId, live?.waiting?.gate?.gateId, reach)
    // SECURITY: keyed, because saved state would otherwise come back for whatever request is open then.
    val draft = key(gate?.gateId) { rememberSaveable(saver = RequestDraft.Saver) { RequestDraft() } }
    val actions = SessionActionsState(
        vm = vm,
        session = shown,
        gate = gate,
        answer = answer,
        box = box,
        sent = sent,
        capabilities = capabilities,
        reach = reach,
        hostName = hostName,
        now = now,
        decide = ::decide,
        handoffSignal = if (suggestHandoff) shown.proactiveHandoffSignal(mission.quotas, now) else null,
        limitAdvice = limitAdvice,
        draft = draft,
    )
    val pinActions = shouldPinActions()

    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = MaterialTheme.colorScheme.background,
                    scrolledContainerColor = MaterialTheme.colorScheme.background,
                ),
                navigationIcon = {
                    if (showBack) {
                        IconButton(onClick = links.onBack) {
                            Icon(Icons.AutoMirrored.Outlined.ArrowBack, stringResource(R.string.action_back))
                        }
                    }
                },
                title = {
                    AnimatedVisibility(titleScrolledOff, enter = fadeIn(), exit = fadeOut()) {
                        Text(
                            shown.inboxRow(seenOutcomes, now).title,
                            style = MaterialTheme.typography.titleMedium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                },
                actions = {
                    SessionMenu(
                        state = actions,
                        isListed = isListed,
                        nextRequest = nextRequest,
                        otherRequests = otherRequests.size,
                        onPause = { askPause = true },
                        onOpenNext = { nextRequest?.let { links.onOpenSession(it.sessionKey) } },
                        onWriteNote = { showNote = true },
                        onAttachScreenshot = {
                            pickImage.launch(
                                PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly),
                            )
                        },
                        onOpenLog = { links.onOpenLog(sessionKey) },
                        onDismissed = links.onBack,
                    )
                },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
        bottomBar = {
            if (pinActions) {
                SessionActions(
                    actions,
                    Modifier
                        .fillMaxWidth()
                        .ignoreTouches { isSettling }
                        .bottomBarInsets(),
                )
            }
        },
    ) { padding ->
        Box(
            Modifier
                .fillMaxSize()
                .padding(padding)
                .consumeWindowInsets(padding)
                .then(if (pinActions) Modifier else Modifier.imePadding()),
            contentAlignment = Alignment.TopCenter,
        ) {
            Column(
                Modifier
                    .fillMaxSize()
                    .verticalScroll(scroll),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Column(
                    Modifier
                        .widthIn(max = 720.dp)
                        .ignoreTouches { isSettling },
                ) {
                    SessionHeader(shown, hostName, now)
                    SessionBody(
                        state = actions,
                        focusIsGone = focusIsGone,
                        onOpenFile = { links.onOpenFile(sessionKey, it) },
                        onOpenSession = links.onOpenSession,
                    )
                    Spacer(Modifier.height(24.dp))
                    if (!pinActions) SessionActions(actions, Modifier.fillMaxWidth())
                    Spacer(Modifier.height(16.dp))
                }
            }
        }
    }

    val takesNote = actions.box.noteMode != null
    // The sheet must not come back by itself when the agent starts its next turn.
    LaunchedEffect(takesNote) { if (!takesNote) showNote = false }
    if (showNote && takesNote) {
        NoteSheet(actions, onDismiss = { showNote = false })
    }
    if (askPause && shown.status == SessionStatus.RUNNING && !shown.brakePending) {
        PauseDialog(
            sessionKey = sessionKey,
            onPause = { vm.requestSafeBrake(sessionKey, it) },
            onDismiss = { askPause = false },
        )
    }
}

/**
 * The link in a notification can be older than the answer somebody gave on the computer. But the list
 * can also be older than the link, so this waits until it had time to catch up.
 */
@Composable
private fun isFocusGone(sessionKey: String, focusGateId: String?, openGateId: String?, reach: Reach): Boolean {
    var wasOpen by rememberSaveable(sessionKey, focusGateId) { mutableStateOf(false) }
    var isMissing by remember(sessionKey, focusGateId) { mutableStateOf(false) }
    LaunchedEffect(sessionKey, focusGateId, openGateId, reach) {
        if (focusGateId == null || reach != Reach.ONLINE) return@LaunchedEffect
        if (openGateId == focusGateId) {
            wasOpen = true
        } else if (!wasOpen && !isMissing) {
            delay(FRESH_MS)
            isMissing = true
        }
    }
    return isMissing && !wasOpen && openGateId != focusGateId
}

@Composable
private fun SessionHeader(session: SessionSnapshot, hostName: String?, now: Long) {
    val quiet = MaterialTheme.colorScheme.onSurfaceVariant
    Column(Modifier.padding(start = 20.dp, end = 20.dp, top = 4.dp)) {
        Text(
            session.inboxRow(emptyMap(), now).title,
            style = MaterialTheme.typography.headlineMedium,
            modifier = Modifier.semantics { heading() },
        )
        Spacer(Modifier.height(4.dp))
        if (session.repoBranchLine.isNotBlank()) {
            Text(session.repoBranchLine, style = MaterialTheme.typography.bodyMedium, color = quiet)
        }
        Text(session.detailStatusLine(hostName, now), style = MaterialTheme.typography.bodyMedium, color = quiet)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun MissingSession(showBack: Boolean, isLoaded: Boolean, isFromComputer: Boolean, onBack: () -> Unit) {
    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                title = {},
                colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
                navigationIcon = {
                    if (showBack) {
                        IconButton(onClick = onBack) {
                            Icon(Icons.AutoMirrored.Outlined.ArrowBack, stringResource(R.string.action_back))
                        }
                    }
                },
            )
        },
    ) { padding ->
        Column(
            Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                stringResource(if (isLoaded) R.string.session_gone_title else R.string.session_loading),
                style = MaterialTheme.typography.headlineSmall,
                modifier = Modifier.semantics { heading() },
            )
            if (isLoaded) {
                Text(
                    stringResource(if (isFromComputer) R.string.session_gone_body else R.string.session_gone_body_cloud),
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                if (showBack) {
                    Row(Modifier.padding(top = 16.dp)) {
                        PrimaryButton(stringResource(R.string.session_gone_back), onBack)
                    }
                }
            }
        }
    }
}
