package dev.herdall.android.ui.components

import android.app.Activity
import android.content.Context
import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.AltRoute
import androidx.compose.material.icons.automirrored.rounded.CallMerge
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.text
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.net.toUri
import dev.herdall.android.ui.theme.HerdallTextRoles
import dev.herdall.android.ui.theme.LocalHerdallPalette
import dev.herdall.shared.model.ProjectSessionGroup
import dev.herdall.shared.model.PullRequestInfo
import dev.herdall.shared.model.PullRequestReviewState
import dev.herdall.shared.model.SessionSnapshot

/**
 * Pull/merge request chip: "PR #1234 · Approved" (or "MR !1234"). When the shared model returns an
 * `https://` [PullRequestInfo.openableUrl] (LAN only), the chip is a 48dp link (a URL span for
 * TalkBack, no button role) that opens the url in the browser; otherwise it is static text with no
 * click and no link or button semantics. The review state is always spelled out, so its tint is
 * never the only signal, and the text wraps at large font scales.
 */
@Composable
fun PullRequestChip(
    pullRequest: PullRequestInfo,
    modifier: Modifier = Modifier,
) {
    val chipText = pullRequest.chipText ?: return
    val palette = LocalHerdallPalette.current
    val haptics = LocalHapticFeedback.current
    val context = LocalContext.current
    val url = pullRequest.openableUrl
    val a11yLabel = pullRequest.accessibilityLabel ?: chipText
    val stateLabel = pullRequest.reviewStateLabel
    val stateTint = when (pullRequest.reviewStateKind) {
        PullRequestReviewState.APPROVED -> palette.running
        PullRequestReviewState.CHANGES_REQUESTED -> palette.waiting
        else -> palette.textSecondary
    }
    val styledChipText = remember(chipText, stateLabel, stateTint, palette) {
        buildAnnotatedString {
            withStyle(SpanStyle(fontFamily = FontFamily.Monospace, fontWeight = FontWeight.SemiBold, color = palette.textPrimary)) {
                append(chipText)
            }
            if (stateLabel != null) {
                withStyle(SpanStyle(color = palette.textMuted, fontWeight = FontWeight.Medium)) { append(" · ") }
                withStyle(SpanStyle(color = stateTint, fontWeight = FontWeight.SemiBold)) { append(stateLabel) }
            }
        }
    }
    val shape = RoundedCornerShape(8.dp)

    Box(
        modifier = modifier
            .then(
                if (url != null) {
                    Modifier
                        .heightIn(min = 48.dp)
                        // No Role.Button: the chip is a link, not a button (iOS Link, macOS .isLink).
                        .clickable(onClickLabel = "Open in browser") {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            openExternalUrl(context, url)
                        }
                        .clearAndSetSemantics {
                            // Exposed to TalkBack as a URLSpan, so it announces "Link" and is
                            // listed under the links navigation; the label is the accessible name.
                            text = buildAnnotatedString {
                                withLink(LinkAnnotation.Url(url)) { append(a11yLabel) }
                            }
                        }
                } else {
                    Modifier.clearAndSetSemantics { contentDescription = a11yLabel }
                },
            ),
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(
            modifier = Modifier
                .clip(shape)
                .background(palette.surface)
                .border(width = 1.dp, color = palette.hairlineStrong, shape = shape)
                .padding(horizontal = 9.dp, vertical = 5.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Icon(
                imageVector = Icons.AutoMirrored.Rounded.CallMerge,
                contentDescription = null,
                tint = palette.textSecondary,
                modifier = Modifier.size(13.dp),
            )
            Text(
                text = styledChipText,
                fontSize = 12.sp,
                lineHeight = 16.sp,
                style = MaterialTheme.typography.labelMedium.copy(fontFeatureSettings = "tnum"),
                modifier = Modifier.weight(1f, fill = false),
            )
            if (url != null) {
                Icon(
                    imageVector = Icons.AutoMirrored.Rounded.OpenInNew,
                    contentDescription = null,
                    tint = palette.textMuted,
                    modifier = Modifier.size(12.dp),
                )
            }
        }
    }
}

/** Opens an already validated `https://` url in the system browser; a missing browser is ignored. */
private fun openExternalUrl(context: Context, url: String) {
    val intent = Intent(Intent.ACTION_VIEW, url.toUri()).apply {
        addCategory(Intent.CATEGORY_BROWSABLE)
        if (context !is Activity) addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    runCatching { context.startActivity(intent) }
}

/** Repository section header in the Sessions tab, matching Inbox's lightweight section headers. */
@Composable
fun RepositorySectionHeader(
    group: ProjectSessionGroup,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    val count = group.sessions.size
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clearAndSetSemantics {
                heading()
                contentDescription = "${group.projectName}, $count"
            }
            .padding(horizontal = 4.dp)
            .padding(top = 4.dp, bottom = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Icon(
            imageVector = Icons.Rounded.Folder,
            contentDescription = null,
            tint = palette.textMuted,
            modifier = Modifier.size(13.dp),
        )
        Text(
            text = group.projectName,
            style = HerdallTextRoles.label,
            fontWeight = FontWeight.Bold,
            color = palette.textSecondary,
            maxLines = 1,
            overflow = TextOverflow.MiddleEllipsis,
        )
        Text(
            text = count.toString(),
            style = HerdallTextRoles.counter.copy(fontWeight = FontWeight.Bold, fontFeatureSettings = "tnum"),
            color = palette.textPrimary,
            modifier = Modifier
                .clip(RoundedCornerShape(50))
                .background(palette.surfaceElevated)
                .padding(horizontal = 7.dp, vertical = 2.dp),
        )
        Spacer(Modifier.weight(1f))
    }
}

/**
 * Flight board meta line: the row's branch and its PR as static text ("feat/login · PR #1234 ·
 * Approved"), read as "Branch feat/login, pull request 1234, approved". The row itself is the tap
 * target, so the PR here is never a link. Renders nothing when there is neither a branch nor a PR.
 */
@Composable
fun FlightBoardMetaLine(
    session: SessionSnapshot,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    val branch = session.branchLabel
    val pr = session.visiblePullRequest
    val prText = pr?.fullText
    if (branch == null && prText == null) return
    val visible = listOfNotNull(branch, prText).joinToString(" · ")
    val spoken = remember(branch, pr) {
        // The static (url-less) label: "Pull request 1234, approved".
        val prSpoken = pr?.copy(url = null)?.accessibilityLabel
        buildList {
            if (branch != null) add("Branch $branch")
            if (prSpoken != null) add(if (isEmpty()) prSpoken else prSpoken.replaceFirstChar { it.lowercase() })
        }.joinToString(", ")
    }
    Row(
        modifier = modifier.clearAndSetSemantics { contentDescription = spoken },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        Icon(
            imageVector = Icons.AutoMirrored.Rounded.AltRoute,
            contentDescription = null,
            tint = palette.textMuted,
            modifier = Modifier.size(12.dp),
        )
        Text(
            text = visible,
            fontSize = 12.5.sp,
            fontWeight = FontWeight.Medium,
            fontFamily = FontFamily.Monospace,
            color = palette.textSecondary,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
        )
    }
}
