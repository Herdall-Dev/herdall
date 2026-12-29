package dev.herdall.android.ui.session

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.AddPhotoAlternate
import androidx.compose.material.icons.outlined.Computer
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.EditNote
import androidx.compose.material.icons.outlined.History
import androidx.compose.material.icons.outlined.MoreVert
import androidx.compose.material.icons.outlined.Notifications
import androidx.compose.material.icons.outlined.NotificationsActive
import androidx.compose.material.icons.outlined.NotificationsOff
import androidx.compose.material.icons.outlined.PauseCircle
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material.icons.outlined.SkipNext
import androidx.compose.material.icons.outlined.SwapHoriz
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import dev.herdall.android.R
import dev.herdall.android.ui.common.canPause
import dev.herdall.shared.model.GateDecision
import dev.herdall.shared.model.GatePromptKind
import dev.herdall.shared.model.InboxRow
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus

/**
 * Turns still open can be watched: one alert when this turn ends, however short it was. A cloud
 * machine takes no such wish.
 */
internal val SessionSnapshot.canBeWatched: Boolean
    get() = cloud == null && (status == SessionStatus.RUNNING || status == SessionStatus.WAITING_INPUT)

@Composable
internal fun MenuEntry(text: String, icon: ImageVector, detail: String? = null, onClick: () -> Unit) {
    DropdownMenuItem(
        text = {
            if (detail == null) {
                Text(text, style = MaterialTheme.typography.bodyLarge)
            } else {
                Column {
                    Text(text, style = MaterialTheme.typography.bodyLarge)
                    Text(
                        detail,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        },
        leadingIcon = { Icon(icon, contentDescription = null) },
        onClick = onClick,
    )
}

/** Everything that is not needed all the time. */
@Composable
internal fun SessionMenu(
    state: SessionActionsState,
    /** A session from the history has no place in the list to pin, mute or remove. */
    isListed: Boolean,
    nextRequest: InboxRow?,
    otherRequests: Int,
    onOpenNext: () -> Unit,
    onPause: () -> Unit,
    onWriteNote: () -> Unit,
    onAttachScreenshot: () -> Unit,
    onOpenLog: () -> Unit,
    onDismissed: () -> Unit,
) {
    val session = state.session
    val vm = state.vm
    val key = session.sessionKey
    val isCloud = session.cloud != null
    if (isCloud && !isListed && nextRequest == null) return
    var open by remember { mutableStateOf(false) }
    fun run(action: () -> Unit): () -> Unit = {
        open = false
        action()
    }
    Box {
        IconButton(onClick = { open = true }) {
            Icon(Icons.Outlined.MoreVert, stringResource(R.string.menu_more))
        }
        DropdownMenu(open, onDismissRequest = { open = false }) {
            if (nextRequest != null) {
                MenuEntry(
                    stringResource(R.string.menu_next_request, otherRequests),
                    Icons.Outlined.SkipNext,
                    detail = nextRequest.title,
                    onClick = run(onOpenNext),
                )
                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            }
            val gate = state.gate
            if (gate?.kind == GatePromptKind.QUESTION && state.canAnswer && state.isOnline) {
                MenuEntry(
                    stringResource(state.onComputerLabel),
                    Icons.Outlined.Computer,
                    onClick = run { state.decide(gate, GateDecision.DEFER_LOCAL, null, null, false) },
                )
            }
            if (state.capabilities.canPause && session.status == SessionStatus.RUNNING && !session.brakePending) {
                MenuEntry(
                    stringResource(R.string.menu_pause),
                    Icons.Outlined.PauseCircle,
                    onClick = run(onPause),
                )
            }
            if (state.box.noteMode != null && (!state.box.isAvailable || state.session.canChooseNoteTime)) {
                MenuEntry(stringResource(R.string.menu_write_note), Icons.Outlined.EditNote, onClick = run(onWriteNote))
            }
            if (!state.showsHandoffInline && !isCloud) {
                MenuEntry(
                    stringResource(R.string.menu_handoff),
                    Icons.Outlined.SwapHoriz,
                    onClick = run { vm.openHandoff(key) },
                )
            }
            if (state.capabilities.inboxEnabled && isListed) {
                MenuEntry(
                    stringResource(R.string.menu_attach_screenshot),
                    Icons.Outlined.AddPhotoAlternate,
                    onClick = run(onAttachScreenshot),
                )
            }
            if (session.canBeWatched) {
                MenuEntry(
                    stringResource(if (session.watched) R.string.menu_watch_off else R.string.menu_watch_on),
                    Icons.Outlined.NotificationsActive,
                    onClick = run { vm.watchTurn(key, !session.watched) },
                )
            }
            if (isListed) {
                MenuEntry(
                    stringResource(if (session.pinned) R.string.menu_unpin else R.string.menu_pin),
                    Icons.Outlined.PushPin,
                    onClick = run { vm.pinSession(key, !session.pinned) },
                )
                MenuEntry(
                    stringResource(if (session.muted) R.string.menu_unmute else R.string.menu_mute),
                    if (session.muted) Icons.Outlined.Notifications else Icons.Outlined.NotificationsOff,
                    onClick = run { vm.muteSession(key, !session.muted) },
                )
            }
            // The cloud keeps only the last state of a session, no events.
            if (!isCloud) {
                MenuEntry(stringResource(R.string.menu_activity_log), Icons.Outlined.History, onClick = run(onOpenLog))
            }
            if (isListed && session.canDismiss) {
                MenuEntry(
                    stringResource(R.string.menu_dismiss),
                    Icons.Outlined.Delete,
                    onClick = run {
                        vm.dismissEnded(key)
                        onDismissed()
                    },
                )
            }
        }
    }
}
