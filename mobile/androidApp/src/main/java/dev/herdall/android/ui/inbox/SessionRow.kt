package dev.herdall.android.ui.inbox

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.outlined.Computer
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.DoneAll
import androidx.compose.material.icons.outlined.Notifications
import androidx.compose.material.icons.outlined.NotificationsActive
import androidx.compose.material.icons.outlined.NotificationsOff
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.R
import dev.herdall.android.ui.common.GroupGap
import dev.herdall.android.ui.common.ScreenMargin
import dev.herdall.android.ui.common.StateMark
import dev.herdall.android.ui.common.groupShape
import dev.herdall.android.ui.common.isLargeText
import dev.herdall.android.ui.common.markSize
import dev.herdall.android.ui.session.MenuEntry
import dev.herdall.android.ui.session.canBeWatched
import dev.herdall.android.ui.theme.herdallColors
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.InboxRow
import dev.herdall.shared.model.InboxSection
import kotlin.math.abs

private class RowAction(val label: String, val icon: ImageVector, val run: () -> Unit)

private class RowActions(val all: List<RowAction>, val swipeRight: RowAction, val swipeLeft: RowAction)

/**
 * What can be done without opening a session. Giving a request back to the computer is safe here;
 * allow and deny never are, so they are in neither the menu nor the swipes.
 */
@Composable
private fun rowActions(
    vm: HerdallAndroidViewModel,
    row: InboxRow,
    capabilities: HostCapabilities,
    hostName: String,
): RowActions {
    val key = row.sessionKey
    val session = row.session
    val pin = RowAction(
        stringResource(if (row.isPinned) R.string.menu_unpin else R.string.menu_pin),
        Icons.Outlined.PushPin,
    ) { vm.pinSession(key, !row.isPinned) }
    val mute = RowAction(
        stringResource(if (row.isMuted) R.string.menu_unmute else R.string.menu_mute),
        if (row.isMuted) Icons.Outlined.Notifications else Icons.Outlined.NotificationsOff,
    ) { vm.muteSession(key, !row.isMuted) }
    val seen = if (row.isUnread) {
        RowAction(stringResource(R.string.inbox_mark_seen), Icons.Outlined.DoneAll) { vm.markOutcomeSeen(session) }
    } else {
        null
    }
    val watch = if (session.canBeWatched) {
        RowAction(
            stringResource(if (session.watched) R.string.menu_watch_off else R.string.menu_watch_on),
            Icons.Outlined.NotificationsActive,
        ) { vm.watchTurn(key, !session.watched) }
    } else {
        null
    }
    val gate = session.waiting?.gate.takeIf {
        session.answerState(capabilities, hostName, System.currentTimeMillis())?.canAnswerHere == true
    }
    val defer = gate?.let {
        RowAction(stringResource(R.string.request_answer_on_computer), Icons.Outlined.Computer) {
            vm.decideGate(it.gateId, it.payloadDigest, GateDecision.DEFER_LOCAL)
        }
    }
    val remove = if (session.canDismiss) {
        RowAction(stringResource(R.string.menu_dismiss), Icons.Outlined.Delete) { vm.dismissEnded(key) }
    } else {
        null
    }
    return RowActions(
        all = listOfNotNull(seen, defer, watch, pin, mute, remove),
        swipeRight = pin,
        swipeLeft = seen ?: remove ?: mute,
    )
}

@OptIn(ExperimentalFoundationApi::class, ExperimentalMaterial3Api::class)
@Composable
internal fun SessionRow(
    vm: HerdallAndroidViewModel,
    row: InboxRow,
    index: Int,
    count: Int,
    isSelected: Boolean,
    isOnline: Boolean,
    capabilities: HostCapabilities,
    hostName: String,
    onOpen: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val haptics = LocalHapticFeedback.current
    var menu by remember { mutableStateOf(false) }
    val actions = rowActions(vm, row, capabilities, hostName)
    val latest by rememberUpdatedState(actions)
    var lastSwipe by remember { mutableLongStateOf(0L) }
    val swipe = rememberSwipeToDismissBoxState(
        confirmValueChange = { value ->
            val now = System.currentTimeMillis()
            if (value != SwipeToDismissBoxValue.Settled && now - lastSwipe > 600L) {
                lastSwipe = now
                haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
                if (value == SwipeToDismissBoxValue.StartToEnd) latest.swipeRight.run() else latest.swipeLeft.run()
            }
            // The row always comes back; if it leaves, it leaves because the data changed.
            value == SwipeToDismissBoxValue.Settled
        },
    )
    val shape = groupShape(index, count)
    val label = row.accessibilityLabel
    SwipeToDismissBox(
        state = swipe,
        enableDismissFromStartToEnd = isOnline,
        enableDismissFromEndToStart = isOnline,
        backgroundContent = {
            val revealed = { runCatching { abs(swipe.requireOffset()) }.getOrDefault(0f) }
            when (swipe.dismissDirection) {
                SwipeToDismissBoxValue.StartToEnd -> SwipeHint(actions.swipeRight, atStart = true, revealed)
                SwipeToDismissBoxValue.EndToStart -> SwipeHint(actions.swipeLeft, atStart = false, revealed)
                SwipeToDismissBoxValue.Settled -> Unit
            }
        },
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = ScreenMargin)
            .clip(shape),
    ) {
        Surface(
            shape = shape,
            color = if (isSelected) MaterialTheme.colorScheme.secondaryContainer else herdallColors.card,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Box(
                Modifier
                    .combinedClickable(
                        onLongClickLabel = stringResource(R.string.menu_more),
                        onLongClick = {
                            if (isOnline) {
                                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                menu = true
                            }
                        },
                        onClick = onOpen,
                    )
                    .semantics(mergeDescendants = true) {
                        contentDescription = label
                        selected = isSelected
                        if (isOnline) {
                            customActions = actions.all.map { action ->
                                CustomAccessibilityAction(action.label) {
                                    action.run()
                                    true
                                }
                            }
                        }
                    },
            ) {
                Box(Modifier.clearAndSetSemantics {}) { RowText(row, isOnline) }
                DropdownMenu(menu, onDismissRequest = { menu = false }) {
                    actions.all.forEach { action ->
                        MenuEntry(action.label, action.icon) {
                            menu = false
                            action.run()
                        }
                    }
                }
            }
        }
    }
}

/** A session that left the list: it opens, and that is all. */
@Composable
internal fun HistoryRow(row: InboxRow, index: Int, count: Int, isOnline: Boolean, onOpen: () -> Unit) {
    val label = row.accessibilityLabel
    Surface(
        onClick = onOpen,
        shape = groupShape(index, count),
        color = herdallColors.card,
        modifier = Modifier
            .fillMaxWidth()
            .padding(start = ScreenMargin, end = ScreenMargin, bottom = if (index < count - 1) GroupGap else 0.dp)
            .semantics(mergeDescendants = true) { contentDescription = label },
    ) {
        Box(Modifier.clearAndSetSemantics {}) { RowText(row, isOnline) }
    }
}

/** The icon sits at the edge; the words join it as soon as there is room for all of them. */
@Composable
private fun SwipeHint(action: RowAction, atStart: Boolean, revealed: () -> Float) {
    var needed by remember { mutableIntStateOf(Int.MAX_VALUE) }
    val content = MaterialTheme.colorScheme.onSecondaryContainer
    Box(
        Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.secondaryContainer),
        contentAlignment = if (atStart) Alignment.CenterStart else Alignment.CenterEnd,
    ) {
        Row(
            Modifier
                .onSizeChanged { needed = it.width }
                .padding(horizontal = 20.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val words: @Composable () -> Unit = {
                Text(
                    action.label,
                    style = MaterialTheme.typography.labelLarge,
                    color = content,
                    modifier = Modifier.graphicsLayer { alpha = if (revealed() >= needed) 1f else 0f },
                )
            }
            if (!atStart) words()
            Icon(action.icon, contentDescription = null, tint = content)
            if (atStart) words()
        }
    }
}

/** What is known from before the connection was lost is quiet, but never too pale to read. */
@Composable
private fun RowText(row: InboxRow, isOnline: Boolean) {
    val large = isLargeText()
    val quiet = MaterialTheme.colorScheme.onSurfaceVariant
    val body = MaterialTheme.typography.bodyMedium
    val strong = if (isOnline) MaterialTheme.colorScheme.onSurface else quiet
    val mark = Modifier.alpha(if (isOnline) 1f else 0.6f)
    val needsYou = row.section == InboxSection.NEEDS_YOU
    val lines: @Composable () -> Unit = {
        val maxLines = if (large) Int.MAX_VALUE else if (needsYou) 2 else 1
        if (needsYou) {
            Text(row.line, style = body, color = strong, maxLines = maxLines, overflow = TextOverflow.Ellipsis)
            Text(row.place, style = body, color = quiet, maxLines = maxLines, overflow = TextOverflow.Ellipsis)
        } else {
            // The place stays visible when the sentence is long.
            if (large) {
                Text("${row.line} · ${row.repoName}", style = body, color = quiet)
            } else {
                Row {
                    Text(
                        row.line,
                        style = body,
                        color = quiet,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    Text(" · ${row.repoName}", style = body, color = quiet, maxLines = 1)
                }
            }
        }
    }
    if (large) {
        Column(Modifier.padding(16.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                StateMark(row.section, mark)
                Spacer(Modifier.weight(1f))
                RowTrailing(row)
            }
            Spacer(Modifier.height(8.dp))
            Text(row.title, style = MaterialTheme.typography.titleMedium, color = strong)
            lines()
        }
        return
    }
    Row(Modifier.padding(start = 16.dp, end = 16.dp, top = 11.dp, bottom = 13.dp)) {
        StateMark(row.section, mark.padding(top = 2.dp))
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    row.title,
                    style = MaterialTheme.typography.titleMedium,
                    color = strong,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Spacer(Modifier.width(12.dp))
                RowTrailing(row)
            }
            lines()
        }
    }
}

@Composable
private fun RowTrailing(row: InboxRow) {
    val quiet = MaterialTheme.colorScheme.onSurfaceVariant
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        val size = markSize() * 0.75f
        if (row.isPinned) Icon(Icons.Filled.PushPin, contentDescription = null, tint = quiet, modifier = Modifier.size(size))
        if (row.isMuted) {
            Icon(Icons.Outlined.NotificationsOff, contentDescription = null, tint = quiet, modifier = Modifier.size(size))
        }
        Text(row.timeLabel, style = MaterialTheme.typography.bodyMedium.copy(fontFeatureSettings = "tnum"), color = quiet)
    }
}
