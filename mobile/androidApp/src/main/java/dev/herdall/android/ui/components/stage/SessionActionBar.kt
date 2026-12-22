package dev.herdall.android.ui.components.stage

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ChatBubbleOutline
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.EditNote
import androidx.compose.material.icons.outlined.Notifications
import androidx.compose.material.icons.outlined.NotificationsActive
import androidx.compose.material.icons.outlined.NotificationsOff
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material.icons.outlined.SwapHoriz
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.herdall.android.R
import dev.herdall.android.ui.theme.HerdallTextRoles
import dev.herdall.android.ui.theme.LocalHerdallPalette
import dev.herdall.shared.model.SessionSnapshot
import dev.herdall.shared.model.SessionStatus

/**
 * Phase 2 simplified action strip (F05): 1 primary contextual action (`Steer` / `Reply` / `Hand off`),
 * a `Log` shortcut, and a Material 3 `DropdownMenu` (`More actions`) for secondary controls.
 */
@Composable
fun SessionActionBar(
    session: SessionSnapshot,
    postItOpen: Boolean,
    showHandoff: Boolean,
    onPrimaryAction: () -> Unit,
    onOpenLog: () -> Unit,
    onPin: () -> Unit,
    onMute: () -> Unit,
    onWatchToggle: (() -> Unit)?,
    onRequestHandoff: (() -> Unit)?,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    var menuExpanded by remember { mutableStateOf(false) }

    val primaryTitle = when {
        session.status == SessionStatus.ERROR -> stringResource(R.string.action_handoff)
        session.isCompletedState || session.status == SessionStatus.IDLE -> stringResource(R.string.action_reply)
        else -> stringResource(R.string.action_steer)
    }
    val primaryIcon = when {
        session.status == SessionStatus.ERROR -> Icons.Outlined.SwapHoriz
        session.isCompletedState || session.status == SessionStatus.IDLE -> Icons.Outlined.ChatBubbleOutline
        else -> Icons.Outlined.EditNote
    }
    val primaryActive = session.status != SessionStatus.ERROR &&
        (postItOpen || session.pendingSteeringCount > 0 || session.brakePending)

    Column(
        modifier = modifier
            .fillMaxWidth()
            .background(palette.canvas),
    ) {
        HorizontalDivider(thickness = 1.dp, color = palette.hairline)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Button(
                onClick = {
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    onPrimaryAction()
                },
                shape = RoundedCornerShape(11.dp),
                colors = ButtonDefaults.buttonColors(
                    containerColor = if (primaryActive) palette.antigravity.copy(alpha = 0.16f) else palette.antigravity,
                    contentColor = if (primaryActive) palette.antigravity else palette.onAccent,
                ),
                border = if (primaryActive) BorderStroke(1.dp, palette.antigravity.copy(alpha = 0.45f)) else null,
                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                modifier = Modifier
                    .weight(1f)
                    .heightIn(min = 48.dp),
            ) {
                Icon(
                    imageVector = primaryIcon,
                    contentDescription = null,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(Modifier.width(6.dp))
                Text(
                    text = primaryTitle,
                    style = HerdallTextRoles.body.copy(fontWeight = FontWeight.SemiBold),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }

            OutlinedButton(
                onClick = {
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    onOpenLog()
                },
                shape = RoundedCornerShape(11.dp),
                border = BorderStroke(1.dp, palette.hairlineStrong),
                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                modifier = Modifier.heightIn(min = 48.dp),
            ) {
                Text(
                    text = stringResource(R.string.action_log),
                    style = HerdallTextRoles.body.copy(fontWeight = FontWeight.SemiBold),
                    color = palette.textPrimary,
                    maxLines = 1,
                )
            }

            Box {
                IconButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        menuExpanded = true
                    },
                    modifier = Modifier
                        .size(48.dp)
                        .clip(RoundedCornerShape(11.dp))
                        .background(palette.surface)
                        .border(1.dp, palette.hairlineStrong, RoundedCornerShape(11.dp)),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.MoreHoriz,
                        contentDescription = stringResource(R.string.action_more),
                        tint = palette.textPrimary,
                    )
                }

                DropdownMenu(
                    expanded = menuExpanded,
                    onDismissRequest = { menuExpanded = false },
                    containerColor = palette.surfaceElevated,
                ) {
                    DropdownMenuItem(
                        text = {
                            Text(
                                text = stringResource(if (session.pinned) R.string.action_unpin else R.string.action_pin),
                                color = palette.textPrimary,
                            )
                        },
                        leadingIcon = {
                            Icon(Icons.Outlined.PushPin, contentDescription = null, tint = palette.textSecondary)
                        },
                        onClick = {
                            menuExpanded = false
                            onPin()
                        },
                    )
                    DropdownMenuItem(
                        text = {
                            Text(
                                text = stringResource(if (session.muted) R.string.action_unmute else R.string.action_mute),
                                color = palette.textPrimary,
                            )
                        },
                        leadingIcon = {
                            Icon(
                                imageVector = if (session.muted) Icons.Outlined.Notifications else Icons.Outlined.NotificationsOff,
                                contentDescription = null,
                                tint = palette.textSecondary,
                            )
                        },
                        onClick = {
                            menuExpanded = false
                            onMute()
                        },
                    )
                    if (session.status.isActive && onWatchToggle != null) {
                        DropdownMenuItem(
                            text = {
                                Text(
                                    text = stringResource(if (session.watched) R.string.action_unwatch else R.string.action_watch),
                                    color = palette.textPrimary,
                                )
                            },
                            leadingIcon = {
                                Icon(Icons.Outlined.NotificationsActive, contentDescription = null, tint = palette.textSecondary)
                            },
                            onClick = {
                                menuExpanded = false
                                onWatchToggle()
                            },
                        )
                    }
                    if (showHandoff && onRequestHandoff != null && session.status != SessionStatus.ERROR) {
                        DropdownMenuItem(
                            text = {
                                Text(
                                    text = stringResource(R.string.action_handoff),
                                    color = palette.textPrimary,
                                )
                            },
                            leadingIcon = {
                                Icon(Icons.Outlined.SwapHoriz, contentDescription = null, tint = palette.textSecondary)
                            },
                            onClick = {
                                menuExpanded = false
                                onRequestHandoff()
                            },
                        )
                    }
                    if (session.canDismiss) {
                        HorizontalDivider(color = palette.hairline)
                        DropdownMenuItem(
                            text = {
                                Text(
                                    text = stringResource(R.string.action_clear),
                                    color = palette.error,
                                )
                            },
                            leadingIcon = {
                                Icon(Icons.Outlined.Close, contentDescription = null, tint = palette.error)
                            },
                            onClick = {
                                menuExpanded = false
                                onDismiss()
                            },
                        )
                    }
                }
            }
        }
    }
}
