package dev.herdall.android.ui.components.gate

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.VerifiedUser
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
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
import dev.herdall.shared.model.ActiveAllowRuleInfo

/**
 * Phase 4 (D3) Active RAM-only low-risk session allow rules audit & 1-tap revoke card.
 * Rendered inside `SessionWorkspaceScreen` whenever the session has non-expired rules.
 */
@Composable
fun SessionAllowRulesCard(
    sessionKey: String,
    rules: List<ActiveAllowRuleInfo>,
    nowMs: Long,
    busyKeys: Set<String>,
    onRevokeRule: (String) -> Unit,
    onRevokeAll: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current

    Column(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(palette.surface)
            .border(1.dp, palette.hairline, RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Icon(
                    imageVector = Icons.Outlined.VerifiedUser,
                    contentDescription = null,
                    tint = palette.running,
                    modifier = Modifier.size(16.dp),
                )
                Text(
                    text = stringResource(R.string.rules_section_title),
                    style = HerdallTextRoles.label.copy(fontWeight = FontWeight.Bold),
                    color = palette.textPrimary,
                )
            }
            if (rules.size >= 2) {
                val allBusy = "$sessionKey:*" in busyKeys
                TextButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        onRevokeAll()
                    },
                    enabled = !allBusy,
                    modifier = Modifier.heightIn(min = 48.dp),
                ) {
                    Text(
                        text = stringResource(R.string.rules_revoke_all),
                        style = HerdallTextRoles.label.copy(fontWeight = FontWeight.SemiBold),
                        color = palette.error,
                    )
                }
            }
        }

        Text(
            text = stringResource(R.string.rules_section_subtitle),
            style = HerdallTextRoles.caption,
            color = palette.textMuted,
        )

        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            rules.forEach { rule ->
                val ruleBusy = "$sessionKey:${rule.pattern}" in busyKeys || "$sessionKey:*" in busyKeys
                val remMin = rule.remainingMinutes(nowMs)
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(palette.inset)
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Column(
                        modifier = Modifier.weight(1f),
                        verticalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        Text(
                            text = rule.pattern,
                            style = HerdallTextRoles.code.copy(fontWeight = FontWeight.SemiBold),
                            color = palette.textPrimary,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = stringResource(R.string.rules_expires_min, remMin),
                            style = HerdallTextRoles.caption,
                            color = palette.textMuted,
                        )
                    }

                    OutlinedButton(
                        onClick = {
                            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                            onRevokeRule(rule.pattern)
                        },
                        enabled = !ruleBusy,
                        shape = RoundedCornerShape(8.dp),
                        border = BorderStroke(1.dp, palette.error.copy(alpha = 0.38f)),
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                        modifier = Modifier.heightIn(min = 48.dp),
                    ) {
                        if (ruleBusy) {
                            CircularProgressIndicator(
                                color = palette.error,
                                strokeWidth = 2.dp,
                                modifier = Modifier.size(16.dp),
                            )
                        } else {
                            Text(
                                text = stringResource(R.string.rules_revoke),
                                style = HerdallTextRoles.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                                color = palette.error,
                            )
                        }
                    }
                }
            }
        }
    }
}
