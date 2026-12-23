package dev.herdall.android.ui.preview

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material.icons.outlined.MoreVert
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.viewmodel.compose.viewModel
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.R
import dev.herdall.android.ui.common.DiffLine
import dev.herdall.android.ui.common.DiffLineKind
import dev.herdall.android.ui.common.MarkdownText
import dev.herdall.android.ui.common.SubScreen
import dev.herdall.android.ui.common.TonalButton
import dev.herdall.android.ui.common.copyToClipboard
import dev.herdall.android.ui.common.parseDiffLines
import dev.herdall.android.ui.theme.CodeTextStyle
import dev.herdall.android.ui.theme.herdallColors
import dev.herdall.android.ui.common.isLargeText
import dev.herdall.shared.model.FilePreviewResponse
import dev.herdall.shared.model.PreviewImageError
import dev.herdall.shared.model.classifyTouchedPath
import kotlinx.coroutines.launch

internal enum class PreviewTab { PAGE, DIFF, SOURCE }

private fun extensionOf(name: String): String = name.substringAfterLast('.', "").lowercase()

internal fun isMarkdownFile(name: String, language: String?): Boolean =
    extensionOf(name) in setOf("md", "markdown", "mdx") || language.equals("markdown", ignoreCase = true)

internal fun isHtmlFile(name: String, language: String?): Boolean =
    extensionOf(name) in setOf("html", "htm") || language.equals("html", ignoreCase = true)

private val FilePreviewResponse.isRich: Boolean
    get() = isMarkdownFile(displayName, language) || isHtmlFile(displayName, language)

/** The views the computer can serve for this file, in the order of their tabs. */
internal fun previewTabs(response: FilePreviewResponse?): List<PreviewTab> {
    if (response == null || !response.ok) return emptyList()
    val modes = response.availableModes.map { it.lowercase() } + response.activeMode.lowercase()
    return buildList {
        if (response.isRich && "content" in modes) add(PreviewTab.PAGE)
        if ("diff" in modes) add(PreviewTab.DIFF)
        if ("content" in modes) add(PreviewTab.SOURCE)
    }
}

/** One file of a session: the page, the change, the source or the image. Read only, and only while it is open. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun FilePreviewScreen(
    vm: HerdallAndroidViewModel,
    sessionKey: String,
    path: String,
    onBack: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val snackbar = remember { SnackbarHostState() }
    val file = viewModel<FilePreviewModel>()
    var tab by rememberSaveable { mutableStateOf<PreviewTab?>(null) }
    var attempt by remember { mutableIntStateOf(0) }
    var wrap by rememberSaveable { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    // A page starts without scripts every time; switching them on lasts as long as the page is open.
    var allowsScripts by remember { mutableStateOf(false) }
    var viewport by rememberSaveable { mutableStateOf(HtmlViewportMode.MOBILE) }
    var reload by remember { mutableIntStateOf(0) }
    val mode = when (tab) {
        null -> "auto"
        PreviewTab.DIFF -> "diff"
        PreviewTab.PAGE, PreviewTab.SOURCE -> "content"
    }
    LaunchedEffect(mode, attempt) {
        file.show(
            mode,
            fetch = { vm.fetchFilePreview(sessionKey, path, it) },
            decode = { decodePreviewImage(context.applicationContext, it) },
        )
    }

    val shown = file.response
    val isLoading = file.isLoading
    LaunchedEffect(shown) {
        if (tab == null && shown != null && shown.ok) {
            tab = when {
                shown.activeMode.equals("diff", ignoreCase = true) -> PreviewTab.DIFF
                shown.isRich -> PreviewTab.PAGE
                else -> PreviewTab.SOURCE
            }
        }
    }

    val name = shown?.displayName?.ifBlank { null } ?: classifyTouchedPath(path).fileName
    val text = shown?.takeIf { it.ok && !isLoading }?.content
    val picture = file.picture
    val tabs = previewTabs(shown)
    val isPage = tab == PreviewTab.PAGE
    val isHtml = shown != null && isHtmlFile(name, shown.language)
    val copied = stringResource(R.string.copied)

    SubScreen(
        title = name,
        onBack = onBack,
        snackbar = snackbar,
        actions = {
            if (!text.isNullOrEmpty()) {
                IconButton(onClick = {
                    copyToClipboard(context, name, text)
                    scope.launch { snackbar.showSnackbar(copied) }
                }) { Icon(Icons.Outlined.ContentCopy, stringResource(R.string.action_copy)) }
            }
            if (isPage && isHtml) {
                IconButton(onClick = { reload++ }) {
                    Icon(Icons.Outlined.Refresh, stringResource(R.string.preview_reload))
                }
            }
            if (!text.isNullOrEmpty() && (!isPage || isHtml)) {
                Box {
                    IconButton(onClick = { menu = true }) {
                        Icon(Icons.Outlined.MoreVert, stringResource(R.string.menu_more))
                    }
                    DropdownMenu(menu, onDismissRequest = { menu = false }) {
                        if (isPage) {
                            val isWide = viewport == HtmlViewportMode.DESKTOP
                            MenuItem(if (isWide) R.string.preview_phone_width else R.string.preview_wide) {
                                viewport = if (isWide) HtmlViewportMode.MOBILE else HtmlViewportMode.DESKTOP
                                menu = false
                            }
                            MenuItem(if (allowsScripts) R.string.preview_scripts_off else R.string.preview_scripts_on) {
                                allowsScripts = !allowsScripts
                                menu = false
                            }
                        } else {
                            MenuItem(if (wrap) R.string.preview_wrap_off else R.string.preview_wrap_on) {
                                wrap = !wrap
                                menu = false
                            }
                        }
                    }
                }
            }
        },
    ) { padding ->
        Column(
            Modifier
                .fillMaxSize()
                .padding(top = padding.calculateTopPadding()),
        ) {
            classifyTouchedPath(path).directory?.takeIf { it.isNotBlank() }?.let {
                Text(
                    it,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = 20.dp, end = 20.dp, bottom = 8.dp),
                )
            }
            if (tabs.size > 1) {
                SingleChoiceSegmentedButtonRow(
                    Modifier
                        .fillMaxWidth()
                        .padding(start = 16.dp, end = 16.dp, bottom = 12.dp),
                ) {
                    tabs.forEachIndexed { index, item ->
                        SegmentedButton(
                            selected = item == tab,
                            onClick = { tab = item },
                            shape = SegmentedButtonDefaults.itemShape(index, tabs.size),
                            // The words need the room at large text; the fill still marks the choice.
                            icon = { if (!isLargeText()) SegmentedButtonDefaults.Icon(item == tab) },
                        ) {
                            Text(
                                stringResource(
                                    when (item) {
                                        PreviewTab.PAGE -> R.string.preview_tab_page
                                        PreviewTab.DIFF -> R.string.preview_tab_changes
                                        PreviewTab.SOURCE -> R.string.preview_tab_source
                                    },
                                ),
                                style = MaterialTheme.typography.labelMedium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
            }
            if (shown != null && shown.ok && shown.truncated && !isLoading) {
                Text(
                    stringResource(R.string.preview_truncated),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = 20.dp, end = 20.dp, bottom = 8.dp),
                )
            }
            Box(
                Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                when {
                    isLoading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator()
                    }
                    shown == null || !shown.ok -> PreviewProblem(shown, onRetry = {
                        file.forget()
                        attempt++
                    })
                    picture != null -> ImagePreview(picture, name)
                    shown.content.isNullOrEmpty() -> ProblemText(
                        stringResource(R.string.preview_empty),
                        null,
                    )
                    isPage && isHtml -> {
                        val blocked = stringResource(R.string.preview_link_blocked)
                        SandboxedHtmlWebView(
                            rawHtml = shown.content.orEmpty(),
                            jsEnabled = allowsScripts,
                            viewportMode = viewport,
                            reloadNonce = reload,
                            onBlockedNavigation = {
                                if (snackbar.currentSnackbarData == null) {
                                    scope.launch { snackbar.showSnackbar(blocked) }
                                }
                            },
                            modifier = Modifier.fillMaxSize(),
                        )
                    }
                    isPage -> Column(
                        Modifier
                            .fillMaxSize()
                            .verticalScroll(rememberScrollState())
                            .navigationBarsPadding()
                            .padding(start = 20.dp, end = 20.dp, bottom = 24.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) { MarkdownText(shown.content.orEmpty(), Modifier.widthIn(max = 720.dp)) }
                    tab == PreviewTab.DIFF -> CodeLines(
                        remember(shown.content) { parseDiffLines(shown.content.orEmpty()) },
                        wrap,
                    )
                    else -> CodeLines(
                        remember(shown.content) {
                            shown.content.orEmpty().replace("\r\n", "\n").trimEnd('\n').split('\n')
                                .map { DiffLine(DiffLineKind.CONTEXT, it) }
                        },
                        wrap,
                    )
                }
            }
        }
    }
}

@Composable
private fun MenuItem(text: Int, onClick: () -> Unit) {
    DropdownMenuItem(text = { Text(stringResource(text), style = MaterialTheme.typography.bodyLarge) }, onClick = onClick)
}

/** Long files stay fast because only the visible lines exist. All lines share one sideways scroll. */
@Composable
private fun CodeLines(lines: List<DiffLine>, wrap: Boolean) {
    val colors = herdallColors
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    BoxWithConstraints(
        Modifier
            .fillMaxSize()
            .background(colors.card),
    ) {
        val full = maxWidth
        val width = remember(lines, wrap, full, density) {
            if (wrap) {
                full
            } else {
                val longest = lines.maxOfOrNull { it.text.length + 7 * it.text.count { ch -> ch == '\t' } } ?: 0
                val char = measurer.measure("0".repeat(20), CodeTextStyle).size.width / 20f
                with(density) { (char * longest.coerceAtMost(4_000)).toDp() + 40.dp }.coerceAtLeast(full)
            }
        }
        SelectionContainer(if (wrap) Modifier else Modifier.horizontalScroll(rememberScrollState())) {
            LazyColumn(
                Modifier
                    .width(width)
                    .fillMaxSize(),
                contentPadding = PaddingValues(top = 8.dp, bottom = 48.dp),
            ) {
                items(lines) { line ->
                    Text(
                        line.text,
                        style = CodeTextStyle,
                        softWrap = wrap,
                        color = if (line.kind == DiffLineKind.PLACE) {
                            MaterialTheme.colorScheme.onSurfaceVariant
                        } else {
                            MaterialTheme.colorScheme.onSurface
                        },
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(
                                when (line.kind) {
                                    DiffLineKind.ADDED -> colors.addedBackground
                                    DiffLineKind.REMOVED -> colors.removedBackground
                                    else -> Color.Transparent
                                },
                            )
                            .padding(horizontal = 16.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun PreviewProblem(response: FilePreviewResponse?, onRetry: () -> Unit) {
    val code = response?.errorCode?.lowercase()
    val (title, detail) = when (code) {
        "disabled" -> R.string.preview_off_title to R.string.session_preview_off
        "tcc_blocked" -> R.string.preview_folder_title to R.string.preview_folder_text
        "blocked_sensitive" -> R.string.preview_secret_title to R.string.preview_secret_text
        "binary_file" -> R.string.preview_binary_title to R.string.preview_binary_text
        "not_allowlisted" -> R.string.preview_scope_title to R.string.preview_scope_text
        "not_found" -> R.string.preview_missing_title to R.string.preview_missing_text
        "timeout" -> R.string.preview_timeout_title to R.string.preview_timeout_text
        "unsupported_daemon" -> R.string.preview_update_title to R.string.preview_update_text
        "image_too_large" -> R.string.preview_image_large_title to R.string.preview_image_large_text
        PreviewImageError.TOO_MANY_PIXELS -> R.string.preview_image_large_title to R.string.preview_image_pixels_text
        PreviewImageError.DAMAGED -> R.string.preview_image_damaged_title to R.string.preview_image_damaged_text
        "file_changed" -> R.string.preview_changed_title to R.string.preview_changed_text
        "permission_denied", "io_error" -> R.string.preview_unreadable_title to R.string.preview_binary_text
        "too_many_requests" -> R.string.preview_busy_title to R.string.preview_busy_text
        "session_not_found" -> R.string.session_gone_title to R.string.session_gone_body
        "device_revoked" -> R.string.inbox_revoked_title to R.string.inbox_revoked_text
        else -> R.string.preview_offline_title to R.string.preview_offline_text
    }
    val canRetry = code !in KNOWN_FINAL
    ProblemText(stringResource(title), stringResource(detail), if (canRetry) onRetry else null)
}

/** Asking again would give the same answer. */
private val KNOWN_FINAL = setOf(
    "disabled", "tcc_blocked", "blocked_sensitive", "binary_file", "not_allowlisted", "not_found", "unsupported_daemon",
    "image_too_large", PreviewImageError.TOO_MANY_PIXELS, PreviewImageError.DAMAGED, "permission_denied",
    "session_not_found", "device_revoked",
)

@Composable
private fun ProblemText(title: String, detail: String?, onRetry: (() -> Unit)? = null) {
    Column(
        Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            title,
            style = MaterialTheme.typography.headlineSmall,
            modifier = Modifier.semantics {
                heading()
                liveRegion = LiveRegionMode.Polite
            },
        )
        if (detail != null) {
            Text(detail, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        if (onRetry != null) {
            Spacer(Modifier.height(8.dp))
            Row { TonalButton(stringResource(R.string.action_retry), onRetry) }
        }
    }
}
