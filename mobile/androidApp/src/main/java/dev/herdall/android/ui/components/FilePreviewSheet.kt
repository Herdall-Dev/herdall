package dev.herdall.android.ui.components

import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Color as AndroidColor
import android.os.Message
import android.view.ViewGroup
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.HelpOutline
import androidx.compose.material.icons.automirrored.rounded.InsertDriveFile
import androidx.compose.material.icons.automirrored.rounded.WrapText
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.rounded.Block
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.DataObject
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.DesktopWindows
import androidx.compose.material.icons.rounded.FolderOff
import androidx.compose.material.icons.rounded.FolderZip
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.PhoneAndroid
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.SystemUpdate
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material.icons.rounded.WifiOff
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import dev.herdall.android.ui.theme.HerdallPalette
import dev.herdall.android.ui.theme.HerdallTextRoles
import dev.herdall.android.ui.theme.LocalHerdallPalette
import dev.herdall.shared.model.FilePreviewResponse
import dev.herdall.shared.model.TouchedFileClass
import dev.herdall.shared.model.classifyTouchedPath
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import java.io.ByteArrayInputStream

private enum class PreviewDisplayTab(val label: String) {
    PREVIEW("Preview"),
    DIFF("Diff"),
    SOURCE("Source"),
}

internal enum class HtmlViewportMode(
    val label: String,
    val metaContent: String,
) {
    MOBILE("Mobile 1:1", "width=device-width, initial-scale=1.0"),
    DESKTOP("Fit Desktop", "width=1024, initial-scale=0.38"),
}

private data class PreviewFileVisual(
    val icon: ImageVector,
    val tint: Color,
    val isNeutral: Boolean,
)

private data class PreviewErrorInfo(
    val icon: ImageVector,
    val tint: Color,
    val title: String,
    val message: String,
    val allowRetry: Boolean,
)

/**
 * Full-screen NavHost destination for FilePreview (pushed onto the backstack from SessionWorkspace).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun FilePreviewScreen(
    sessionKey: String,
    rawPath: String,
    onFetch: suspend (sessionKey: String, path: String, mode: String) -> FilePreviewResponse,
    onBack: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val classified = remember(rawPath) { classifyTouchedPath(rawPath) }
    Scaffold(
        containerColor = palette.canvas,
        topBar = {
            TopAppBar(
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = palette.canvas,
                    titleContentColor = palette.textPrimary,
                ),
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(
                            imageVector = Icons.AutoMirrored.Outlined.ArrowBack,
                            contentDescription = "Back",
                            tint = palette.textPrimary,
                        )
                    }
                },
                title = {
                    Text(
                        text = classified.fileName,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                },
            )
        },
    ) { innerPadding ->
        FilePreviewSheetContent(
            sessionKey = sessionKey,
            rawPath = rawPath,
            onFetch = onFetch,
            onDismiss = onBack,
            embeddedInScreen = true,
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .consumeWindowInsets(innerPadding),
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun FilePreviewSheet(
    sessionKey: String,
    rawPath: String,
    onFetch: suspend (sessionKey: String, path: String, mode: String) -> FilePreviewResponse,
    onDismiss: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp),
        containerColor = palette.canvas,
        contentColor = palette.textPrimary,
        dragHandle = {
            BottomSheetDefaults.DragHandle(color = palette.textMuted.copy(alpha = 0.45f))
        },
    ) {
        FilePreviewSheetContent(
            sessionKey = sessionKey,
            rawPath = rawPath,
            onFetch = onFetch,
            onDismiss = onDismiss,
            embeddedInScreen = false,
            modifier = Modifier
                .fillMaxWidth()
                .fillMaxHeight(0.92f)
                .navigationBarsPadding(),
        )
    }
}

@Composable
private fun FilePreviewSheetContent(
    sessionKey: String,
    rawPath: String,
    onFetch: suspend (sessionKey: String, path: String, mode: String) -> FilePreviewResponse,
    onDismiss: () -> Unit,
    embeddedInScreen: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val palette = LocalHerdallPalette.current
    val context = LocalContext.current
    val haptics = LocalHapticFeedback.current
    val scope = rememberCoroutineScope()

    val classified = remember(rawPath) { classifyTouchedPath(rawPath) }

    var response by remember(sessionKey, rawPath) { mutableStateOf<FilePreviewResponse?>(null) }
    var isLoading by remember(sessionKey, rawPath) { mutableStateOf(true) }
    var activeTab by remember(sessionKey, rawPath) { mutableStateOf(PreviewDisplayTab.SOURCE) }
    var preferSourceForRichFile by remember(sessionKey, rawPath) { mutableStateOf(false) }
    var lastRequestedMode by remember(sessionKey, rawPath) { mutableStateOf("auto") }
    var wrapLines by remember(sessionKey, rawPath) { mutableStateOf(false) }

    var copiedHeader by remember(sessionKey, rawPath) { mutableStateOf(false) }
    var jsEnabled by remember(sessionKey, rawPath) { mutableStateOf(false) }
    var htmlViewport by remember(sessionKey, rawPath) { mutableStateOf(HtmlViewportMode.MOBILE) }
    var htmlReloadNonce by remember(sessionKey, rawPath) { mutableIntStateOf(0) }
    var blockedToast by remember(sessionKey, rawPath) { mutableStateOf<String?>(null) }

    var fetchJob by remember(sessionKey, rawPath) { mutableStateOf<Job?>(null) }
    var copyFeedbackJob by remember(sessionKey, rawPath) { mutableStateOf<Job?>(null) }
    var blockedToastJob by remember(sessionKey, rawPath) { mutableStateOf<Job?>(null) }

    val resolvedDisplayName = remember(response, classified) {
        response?.displayName?.takeIf { it.isNotBlank() } ?: classified.fileName
    }
    val isMarkdown = remember(resolvedDisplayName, response?.language) {
        isMarkdownFile(resolvedDisplayName, response?.language)
    }
    val isHtml = remember(resolvedDisplayName, response?.language) {
        isHtmlFile(resolvedDisplayName, response?.language)
    }
    val isRichFile = isMarkdown || isHtml

    val availableTabs = remember(response, isRichFile) {
        val current = response
        if (current == null || !current.ok) {
            emptyList()
        } else {
            val modes = current.availableModes.map { it.lowercase() }.toSet()
            val hasContent = modes.contains("content") || current.activeMode.equals("content", ignoreCase = true)
            val hasDiff = modes.contains("diff") || current.activeMode.equals("diff", ignoreCase = true)
            buildList {
                if (isRichFile) {
                    if (hasContent) add(PreviewDisplayTab.PREVIEW)
                    if (hasDiff) add(PreviewDisplayTab.DIFF)
                    if (hasContent) add(PreviewDisplayTab.SOURCE)
                } else {
                    if (hasDiff) add(PreviewDisplayTab.DIFF)
                    if (hasContent) add(PreviewDisplayTab.SOURCE)
                }
            }
        }
    }

    fun startFetch(mode: String) {
        fetchJob?.cancel()
        lastRequestedMode = mode
        isLoading = true
        copiedHeader = false
        fetchJob = scope.launch {
            val result = try {
                onFetch(sessionKey, rawPath, mode)
            } catch (ce: CancellationException) {
                throw ce
            } catch (err: Exception) {
                FilePreviewResponse(
                    ok = false,
                    path = rawPath,
                    errorCode = "offline",
                    errorMessage = err.message?.takeIf { it.isNotBlank() }
                        ?: "Mac host is offline. Reconnect to preview files.",
                )
            }
            ensureActive()
            response = result
            isLoading = false
            if (result.ok) {
                val serverMode = result.activeMode.lowercase()
                val nextName = result.displayName.ifBlank { classified.fileName }
                val nextRich = isMarkdownFile(nextName, result.language) || isHtmlFile(nextName, result.language)
                activeTab = when {
                    serverMode == "diff" -> PreviewDisplayTab.DIFF
                    nextRich -> if (preferSourceForRichFile) PreviewDisplayTab.SOURCE else PreviewDisplayTab.PREVIEW
                    else -> PreviewDisplayTab.SOURCE
                }
            }
        }
    }

    fun selectTab(tab: PreviewDisplayTab) {
        val current = response
        val currentOk = current?.ok == true
        val currentIsContent = current?.activeMode?.equals("content", ignoreCase = true) == true
        val currentIsDiff = current?.activeMode?.equals("diff", ignoreCase = true) == true

        when (tab) {
            PreviewDisplayTab.PREVIEW -> {
                preferSourceForRichFile = false
                activeTab = PreviewDisplayTab.PREVIEW
                if (currentOk && currentIsContent) {
                    fetchJob?.cancel()
                    fetchJob = null
                    isLoading = false
                } else {
                    startFetch("content")
                }
            }
            PreviewDisplayTab.SOURCE -> {
                preferSourceForRichFile = true
                activeTab = PreviewDisplayTab.SOURCE
                if (currentOk && currentIsContent) {
                    fetchJob?.cancel()
                    fetchJob = null
                    isLoading = false
                } else {
                    startFetch("content")
                }
            }
            PreviewDisplayTab.DIFF -> {
                activeTab = PreviewDisplayTab.DIFF
                if (currentOk && currentIsDiff) {
                    fetchJob?.cancel()
                    fetchJob = null
                    isLoading = false
                } else {
                    startFetch("diff")
                }
            }
        }
    }

    fun showBlockedToast() {
        blockedToastJob?.cancel()
        blockedToast = "External links are blocked in offline preview"
        blockedToastJob = scope.launch {
            delay(2_500L)
            blockedToast = null
        }
    }

    LaunchedEffect(sessionKey, rawPath) {
        startFetch("auto")
    }

    DisposableEffect(sessionKey, rawPath) {
        onDispose {
            fetchJob?.cancel()
            copyFeedbackJob?.cancel()
            blockedToastJob?.cancel()
        }
    }

    Column(
        modifier = modifier.background(palette.canvas),
    ) {
        // Pinned Header
        val visual = remember(resolvedDisplayName, palette) {
            previewFileVisual(resolvedDisplayName, palette)
        }
        val copyableText = response?.takeIf { it.ok }?.content?.takeIf { it.isNotEmpty() }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(palette.inset)
                .padding(horizontal = 16.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(32.dp)
                    .clip(RoundedCornerShape(8.dp))
                    .background(
                        if (visual.isNeutral) palette.surfaceElevated else visual.tint.copy(alpha = palette.pillTintAlpha),
                    )
                    .border(
                        1.dp,
                        if (visual.isNeutral) palette.hairlineStrong else visual.tint.copy(alpha = 0.28f),
                        RoundedCornerShape(8.dp),
                    ),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = visual.icon,
                    contentDescription = null,
                    tint = visual.tint,
                    modifier = Modifier.size(16.dp),
                )
            }

            Column(
                modifier = Modifier.weight(1f),
                verticalArrangement = Arrangement.spacedBy(3.dp),
            ) {
                Text(
                    text = resolvedDisplayName,
                    style = HerdallTextRoles.subheadline,
                    fontWeight = FontWeight.SemiBold,
                    fontFamily = FontFamily.Monospace,
                    color = palette.textPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.MiddleEllipsis,
                )
                PreviewHeaderSubtitle(
                    wireClass = response?.fileClass?.lowercase() ?: classified.fileClass.wireName,
                    directory = classified.directory,
                    palette = palette,
                )
            }

            // Copy Button (48.dp min touch target)
            Box(
                modifier = Modifier
                    .defaultMinSize(minWidth = 48.dp, minHeight = 48.dp)
                    .clip(RoundedCornerShape(8.dp))
                    .clickable(
                        enabled = copyableText != null,
                        role = Role.Button,
                    ) {
                        val text = copyableText ?: return@clickable
                        val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                        cm?.setPrimaryClip(ClipData.newPlainText(resolvedDisplayName, text))
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        copiedHeader = true
                        copyFeedbackJob?.cancel()
                        copyFeedbackJob = scope.launch {
                            delay(1_500L)
                            copiedHeader = false
                        }
                    }
                    .clearAndSetSemantics {
                        contentDescription = if (copiedHeader) "Copied file content" else "Copy file content"
                    },
                contentAlignment = Alignment.Center,
            ) {
                Row(
                    modifier = Modifier
                        .height(34.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .background(
                            if (copiedHeader) palette.running.copy(alpha = palette.pillTintAlpha) else palette.surface,
                        )
                        .border(
                            1.dp,
                            if (copiedHeader) palette.running.copy(alpha = 0.38f) else palette.hairlineStrong,
                            RoundedCornerShape(8.dp),
                        )
                        .padding(horizontal = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    val fg = when {
                        copiedHeader -> palette.running
                        copyableText != null -> palette.textPrimary
                        else -> palette.textMuted
                    }
                    Icon(
                        imageVector = if (copiedHeader) Icons.Rounded.Check else Icons.Rounded.ContentCopy,
                        contentDescription = null,
                        tint = fg,
                        modifier = Modifier.size(14.dp),
                    )
                    Text(
                        text = if (copiedHeader) "Copied" else "Copy",
                        style = HerdallTextRoles.bodySmall,
                        fontWeight = FontWeight.SemiBold,
                        color = fg,
                    )
                }
            }

            // Close Button (48.dp min touch target — hidden when pushed as full screen with TopAppBar back)
            if (!embeddedInScreen) {
                Box(
                    modifier = Modifier
                        .defaultMinSize(minWidth = 48.dp, minHeight = 48.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .clickable(
                            role = Role.Button,
                        ) {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            onDismiss()
                        }
                        .clearAndSetSemantics {
                            contentDescription = "Close preview"
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        modifier = Modifier
                            .size(34.dp)
                            .clip(RoundedCornerShape(8.dp))
                            .background(palette.surface)
                            .border(1.dp, palette.hairlineStrong, RoundedCornerShape(8.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Outlined.Close,
                            contentDescription = null,
                            tint = palette.textSecondary,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }
        }

        // Mode Switcher Bar
        if (availableTabs.size > 1) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(palette.inset)
                    .padding(horizontal = 16.dp, vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                availableTabs.forEach { tab ->
                    val isSelected = activeTab == tab
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .heightIn(min = 48.dp)
                            .clip(RoundedCornerShape(8.dp))
                            .clickable(role = Role.Tab) {
                                if (activeTab != tab) {
                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    selectTab(tab)
                                }
                            }
                            .semantics { selected = isSelected },
                        contentAlignment = Alignment.Center,
                    ) {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(34.dp)
                                .clip(RoundedCornerShape(8.dp))
                                .background(
                                    if (isSelected) palette.antigravity.copy(alpha = palette.pillTintAlpha) else palette.surface,
                                )
                                .border(
                                    1.dp,
                                    if (isSelected) palette.antigravity.copy(alpha = 0.38f) else palette.hairline,
                                    RoundedCornerShape(8.dp),
                                ),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = tab.label,
                                style = HerdallTextRoles.bodySmall,
                                fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                                color = if (isSelected) palette.antigravity else palette.textSecondary,
                            )
                        }
                    }
                }
            }
        }

        HorizontalDivider(thickness = 1.dp, color = palette.hairline)

        // 96 KB Truncation Banner
        if (response?.ok == true && response?.truncated == true) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(palette.waiting.copy(alpha = palette.pillTintAlpha))
                    .padding(horizontal = 16.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Info,
                    contentDescription = null,
                    tint = palette.waiting,
                    modifier = Modifier.size(16.dp),
                )
                Text(
                    text = "Showing first 96 KB — open on Mac for the complete file.",
                    style = HerdallTextRoles.counter,
                    fontWeight = FontWeight.Medium,
                    color = palette.textPrimary,
                    modifier = Modifier.weight(1f),
                )
            }
            HorizontalDivider(thickness = 1.dp, color = palette.hairline)
        }

        // Main Content Body
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
        ) {
            val current = response
            when {
                isLoading -> {
                    Column(
                        modifier = Modifier.fillMaxSize(),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        CircularProgressIndicator(
                            color = palette.antigravity,
                            strokeWidth = 2.5.dp,
                            modifier = Modifier.size(28.dp),
                        )
                        Spacer(Modifier.height(12.dp))
                        Text(
                            text = "Loading preview…",
                            style = HerdallTextRoles.bodySmall,
                            fontWeight = FontWeight.Medium,
                            color = palette.textSecondary,
                        )
                    }
                }
                current != null && current.ok -> {
                    val text = current.content.orEmpty()
                    when (activeTab) {
                        PreviewDisplayTab.DIFF -> {
                            DiffPreviewBody(
                                diffText = text,
                                wrapLines = wrapLines,
                                onToggleWrap = {
                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    wrapLines = !wrapLines
                                },
                                palette = palette,
                            )
                        }
                        PreviewDisplayTab.SOURCE -> {
                            SourcePreviewBody(
                                sourceText = text,
                                language = current.language,
                                wrapLines = wrapLines,
                                onToggleWrap = {
                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    wrapLines = !wrapLines
                                },
                                palette = palette,
                            )
                        }
                        PreviewDisplayTab.PREVIEW -> {
                            when {
                                isHtml -> {
                                    HtmlPreviewBody(
                                        rawHtml = text,
                                        jsEnabled = jsEnabled,
                                        viewportMode = htmlViewport,
                                        reloadNonce = htmlReloadNonce,
                                        blockedToast = blockedToast,
                                        onToggleJs = {
                                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                            jsEnabled = !jsEnabled
                                        },
                                        onToggleViewport = {
                                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                            htmlViewport = if (htmlViewport == HtmlViewportMode.MOBILE) {
                                                HtmlViewportMode.DESKTOP
                                            } else {
                                                HtmlViewportMode.MOBILE
                                            }
                                        },
                                        onReload = {
                                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                            htmlReloadNonce += 1
                                        },
                                        onBlockedNavigation = { showBlockedToast() },
                                        palette = palette,
                                    )
                                }
                                isMarkdown -> {
                                    MarkdownPreviewBody(
                                        markdown = text,
                                        palette = palette,
                                    )
                                }
                                else -> {
                                    SourcePreviewBody(
                                        sourceText = text,
                                        language = current.language,
                                        wrapLines = wrapLines,
                                        onToggleWrap = {
                                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                            wrapLines = !wrapLines
                                        },
                                        palette = palette,
                                    )
                                }
                            }
                        }
                    }
                }
                else -> {
                    PreviewErrorStateView(
                        response = current,
                        onRetry = {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            startFetch(lastRequestedMode)
                        },
                        palette = palette,
                    )
                }
            }
        }
    }
}

@Composable
private fun PreviewHeaderSubtitle(
    wireClass: String,
    directory: String?,
    palette: HerdallPalette,
) {
    when (wireClass) {
        "artifact" -> {
            Text(
                text = "ARTIFACT",
                style = HerdallTextRoles.caption,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
                letterSpacing = 0.4.sp,
                color = palette.antigravity,
                modifier = Modifier
                    .clip(RoundedCornerShape(4.dp))
                    .background(palette.antigravity.copy(alpha = palette.pillTintAlpha))
                    .padding(horizontal = 6.dp, vertical = 2.dp),
            )
        }
        "plan" -> {
            Text(
                text = "PLAN",
                style = HerdallTextRoles.caption,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
                letterSpacing = 0.4.sp,
                color = palette.grok,
                modifier = Modifier
                    .clip(RoundedCornerShape(4.dp))
                    .background(palette.grok.copy(alpha = palette.pillTintAlpha))
                    .padding(horizontal = 6.dp, vertical = 2.dp),
            )
        }
        "memory" -> {
            Text(
                text = "MEMORY",
                style = HerdallTextRoles.caption,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
                letterSpacing = 0.4.sp,
                color = palette.textSecondary,
                modifier = Modifier
                    .clip(RoundedCornerShape(4.dp))
                    .background(palette.surfaceElevated)
                    .border(1.dp, palette.hairlineStrong, RoundedCornerShape(4.dp))
                    .padding(horizontal = 6.dp, vertical = 2.dp),
            )
        }
        else -> {
            if (!directory.isNullOrBlank()) {
                Text(
                    text = directory,
                    style = HerdallTextRoles.label,
                    fontFamily = FontFamily.Monospace,
                    color = palette.textMuted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

// MARK: - Diff & Source Bodies

@Composable
private fun DiffPreviewBody(
    diffText: String,
    wrapLines: Boolean,
    onToggleWrap: () -> Unit,
    palette: HerdallPalette,
) {
    Column(modifier = Modifier.fillMaxSize()) {
        CodeSubToolbar(
            label = "UNIFIED DIFF",
            wrapLines = wrapLines,
            onToggleWrap = onToggleWrap,
            palette = palette,
        )
        HorizontalDivider(thickness = 1.dp, color = palette.hairline)
        if (diffText.isBlank()) {
            EmptyPreviewMessage(
                title = "No diff available",
                subtitle = "This file has no uncommitted diff lines to display.",
                palette = palette,
            )
        } else {
            SelectionContainer(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .padding(12.dp),
            ) {
                CompactDiffBox(
                    diffText = diffText,
                    modifier = Modifier.fillMaxSize(),
                    wrapLines = wrapLines,
                    maxHeight = Dp.Unspecified,
                )
            }
        }
    }
}

@Composable
private fun SourcePreviewBody(
    sourceText: String,
    language: String?,
    wrapLines: Boolean,
    onToggleWrap: () -> Unit,
    palette: HerdallPalette,
) {
    Column(modifier = Modifier.fillMaxSize()) {
        CodeSubToolbar(
            label = (language?.takeIf { it.isNotBlank() } ?: "SOURCE").uppercase(),
            wrapLines = wrapLines,
            onToggleWrap = onToggleWrap,
            palette = palette,
        )
        HorizontalDivider(thickness = 1.dp, color = palette.hairline)
        if (sourceText.isEmpty()) {
            EmptyPreviewMessage(
                title = "Empty file",
                subtitle = "This file currently has no text content.",
                palette = palette,
            )
        } else {
            val scrollModifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .background(palette.inset)
                .verticalScroll(rememberScrollState())
                .then(if (wrapLines) Modifier else Modifier.horizontalScroll(rememberScrollState()))
            Box(modifier = scrollModifier) {
                SelectionContainer {
                    Text(
                        text = sourceText,
                        style = HerdallTextRoles.bodySmall,
                        lineHeight = 18.sp,
                        fontFamily = FontFamily.Monospace,
                        color = palette.textPrimary,
                        softWrap = wrapLines,
                        modifier = (if (wrapLines) Modifier.fillMaxWidth() else Modifier)
                            .padding(14.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun CodeSubToolbar(
    label: String,
    wrapLines: Boolean,
    onToggleWrap: () -> Unit,
    palette: HerdallPalette,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .background(palette.canvas)
            .padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = label,
            style = HerdallTextRoles.caption,
            fontWeight = FontWeight.Bold,
            fontFamily = FontFamily.Monospace,
            letterSpacing = 0.5.sp,
            color = palette.textMuted,
        )

        Box(
            modifier = Modifier
                .defaultMinSize(minWidth = 48.dp, minHeight = 48.dp)
                .clickable(role = Role.Switch, onClick = onToggleWrap)
                .clearAndSetSemantics {
                    contentDescription = "Wrap lines"
                    stateDescription = if (wrapLines) "On" else "Off"
                },
            contentAlignment = Alignment.Center,
        ) {
            Row(
                modifier = Modifier
                    .height(32.dp)
                    .clip(RoundedCornerShape(7.dp))
                    .background(
                        if (wrapLines) palette.antigravity.copy(alpha = palette.pillTintAlpha) else palette.surface,
                    )
                    .border(
                        1.dp,
                        if (wrapLines) palette.antigravity.copy(alpha = 0.38f) else palette.hairline,
                        RoundedCornerShape(7.dp),
                    )
                    .padding(horizontal = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                val fg = if (wrapLines) palette.antigravity else palette.textSecondary
                Icon(
                    imageVector = Icons.AutoMirrored.Rounded.WrapText,
                    contentDescription = null,
                    tint = fg,
                    modifier = Modifier.size(14.dp),
                )
                Text(
                    text = "Wrap lines",
                    style = HerdallTextRoles.counter,
                    fontWeight = FontWeight.SemiBold,
                    color = fg,
                )
            }
        }
    }
}

// MARK: - Block Markdown Reader

internal sealed interface MarkdownBlock {
    data class Heading(val level: Int, val text: String) : MarkdownBlock
    data class Paragraph(val text: String) : MarkdownBlock
    data class BulletList(val items: List<String>) : MarkdownBlock
    data class NumberedList(val items: List<Pair<String, String>>) : MarkdownBlock
    data class Blockquote(val lines: List<String>) : MarkdownBlock
    data object HorizontalRule : MarkdownBlock
    data class CodeBlock(val language: String?, val code: String) : MarkdownBlock
}

internal object MarkdownBlockParser {
    fun parse(source: String): List<MarkdownBlock> {
        val lines = source.replace("\r\n", "\n").split('\n')
        val blocks = mutableListOf<MarkdownBlock>()
        var idx = 0

        while (idx < lines.size) {
            val trimmed = lines[idx].trim()
            if (trimmed.isEmpty()) {
                idx++
                continue
            }

            // Fenced code block (``` or ~~~)
            if (trimmed.startsWith("```") || trimmed.startsWith("~~~")) {
                val fence = if (trimmed.startsWith("```")) "```" else "~~~"
                val langRaw = trimmed.drop(3).trim()
                val language = langRaw.ifEmpty { null }
                idx++
                val codeLines = mutableListOf<String>()
                while (idx < lines.size) {
                    val candidate = lines[idx]
                    if (candidate.trim().startsWith(fence)) {
                        idx++
                        break
                    }
                    codeLines.add(candidate)
                    idx++
                }
                blocks.add(MarkdownBlock.CodeBlock(language, codeLines.joinToString("\n")))
                continue
            }

            // Horizontal rule
            if (isHorizontalRule(trimmed)) {
                blocks.add(MarkdownBlock.HorizontalRule)
                idx++
                continue
            }

            // ATX Heading
            val heading = parseHeading(trimmed)
            if (heading != null) {
                blocks.add(MarkdownBlock.Heading(heading.first, heading.second))
                idx++
                continue
            }

            // Blockquote
            if (trimmed.startsWith(">")) {
                val quoteLines = mutableListOf<String>()
                while (idx < lines.size) {
                    val qTrim = lines[idx].trim()
                    if (!qTrim.startsWith(">")) break
                    var content = qTrim.drop(1)
                    if (content.startsWith(" ")) content = content.drop(1)
                    quoteLines.add(content)
                    idx++
                }
                blocks.add(MarkdownBlock.Blockquote(quoteLines))
                continue
            }

            // Bullet list
            val firstBullet = parseBullet(trimmed)
            if (firstBullet != null) {
                val items = mutableListOf(firstBullet)
                idx++
                while (idx < lines.size) {
                    val next = parseBullet(lines[idx].trim()) ?: break
                    items.add(next)
                    idx++
                }
                blocks.add(MarkdownBlock.BulletList(items))
                continue
            }

            // Numbered list
            val firstNum = parseNumbered(trimmed)
            if (firstNum != null) {
                val items = mutableListOf(firstNum)
                idx++
                while (idx < lines.size) {
                    val next = parseNumbered(lines[idx].trim()) ?: break
                    items.add(next)
                    idx++
                }
                blocks.add(MarkdownBlock.NumberedList(items))
                continue
            }

            // Paragraph
            val paraLines = mutableListOf(trimmed)
            idx++
            while (idx < lines.size) {
                val nextTrim = lines[idx].trim()
                if (
                    nextTrim.isEmpty() ||
                    nextTrim.startsWith("```") ||
                    nextTrim.startsWith("~~~") ||
                    isHorizontalRule(nextTrim) ||
                    parseHeading(nextTrim) != null ||
                    nextTrim.startsWith(">") ||
                    parseBullet(nextTrim) != null ||
                    parseNumbered(nextTrim) != null
                ) {
                    break
                }
                paraLines.add(nextTrim)
                idx++
            }
            val isTable = paraLines.all { it.startsWith("|") }
            blocks.add(MarkdownBlock.Paragraph(paraLines.joinToString(if (isTable) "\n" else " ")))
        }

        return blocks
    }

    private fun isHorizontalRule(trimmed: String): Boolean {
        val compact = trimmed.replace(" ", "")
        if (compact.length < 3) return false
        return compact.all { it == '-' } || compact.all { it == '*' } || compact.all { it == '_' }
    }

    private fun parseHeading(trimmed: String): Pair<Int, String>? {
        var hashes = 0
        while (hashes < trimmed.length && trimmed[hashes] == '#') {
            hashes++
        }
        if (hashes !in 1..6) return null
        if (hashes >= trimmed.length || trimmed[hashes] != ' ') return null
        val text = trimmed.substring(hashes + 1).trim()
        return if (text.isEmpty()) null else hashes to text
    }

    private fun parseBullet(trimmed: String): String? {
        if (trimmed.length < 2) return null
        val first = trimmed[0]
        if ((first == '-' || first == '*' || first == '+') && trimmed[1] == ' ') {
            return trimmed.substring(2).trim()
        }
        return null
    }

    private fun parseNumbered(trimmed: String): Pair<String, String>? {
        var i = 0
        while (i < trimmed.length && trimmed[i].isDigit()) i++
        if (i == 0 || i + 1 >= trimmed.length) return null
        val delim = trimmed[i]
        if ((delim != '.' && delim != ')') || trimmed[i + 1] != ' ') return null
        return trimmed.substring(0, i) to trimmed.substring(i + 2).trim()
    }
}

internal fun buildInlineMarkdown(raw: String, palette: HerdallPalette): AnnotatedString = buildAnnotatedString {
    var i = 0
    val len = raw.length
    while (i < len) {
        when {
            // Inline code `...`
            raw[i] == '`' -> {
                val end = raw.indexOf('`', i + 1)
                if (end > i + 1) {
                    withStyle(
                        SpanStyle(
                            fontFamily = FontFamily.Monospace,
                            background = palette.surfaceElevated,
                            color = palette.antigravity,
                        ),
                    ) {
                        append(" ")
                        append(raw.substring(i + 1, end))
                        append(" ")
                    }
                    i = end + 1
                } else {
                    append(raw[i])
                    i++
                }
            }
            // Bold + italic ***...***
            raw.startsWith("***", i) -> {
                val end = raw.indexOf("***", i + 3)
                if (end > i + 3) {
                    withStyle(SpanStyle(fontWeight = FontWeight.Bold, fontStyle = FontStyle.Italic)) {
                        append(raw.substring(i + 3, end))
                    }
                    i = end + 3
                } else {
                    append(raw[i])
                    i++
                }
            }
            // Bold **...** or __...__
            raw.startsWith("**", i) || raw.startsWith("__", i) -> {
                val marker = raw.substring(i, i + 2)
                val end = raw.indexOf(marker, i + 2)
                if (end > i + 2) {
                    withStyle(SpanStyle(fontWeight = FontWeight.Bold)) {
                        append(raw.substring(i + 2, end))
                    }
                    i = end + 2
                } else {
                    append(raw[i])
                    i++
                }
            }
            // Italic *...* or boundary-checked _..._ (preserves snake_case identifiers like last_outcome_detail)
            raw[i] == '*' -> {
                val end = raw.indexOf('*', i + 1)
                if (end > i + 1) {
                    withStyle(SpanStyle(fontStyle = FontStyle.Italic)) {
                        append(raw.substring(i + 1, end))
                    }
                    i = end + 1
                } else {
                    append(raw[i])
                    i++
                }
            }
            raw[i] == '_' && (i == 0 || !raw[i - 1].isLetterOrDigit()) -> {
                var end = raw.indexOf('_', i + 1)
                while (end > i + 1 && end + 1 < len && raw[end + 1].isLetterOrDigit()) {
                    end = raw.indexOf('_', end + 1)
                }
                if (end > i + 1) {
                    withStyle(SpanStyle(fontStyle = FontStyle.Italic)) {
                        append(raw.substring(i + 1, end))
                    }
                    i = end + 1
                } else {
                    append(raw[i])
                    i++
                }
            }
            // Markdown link [label](url) -> render label styled without external navigation
            raw[i] == '[' -> {
                val closeBracket = raw.indexOf(']', i + 1)
                if (closeBracket > i + 1 && closeBracket + 1 < len && raw[closeBracket + 1] == '(') {
                    val closeParen = raw.indexOf(')', closeBracket + 2)
                    if (closeParen > closeBracket + 2) {
                        withStyle(SpanStyle(color = palette.antigravity, fontWeight = FontWeight.Medium)) {
                            append(raw.substring(i + 1, closeBracket))
                        }
                        i = closeParen + 1
                        continue
                    }
                }
                append(raw[i])
                i++
            }
            else -> {
                append(raw[i])
                i++
            }
        }
    }
}

@Composable
private fun MarkdownPreviewBody(
    markdown: String,
    palette: HerdallPalette,
) {
    val blocks = remember(markdown) { MarkdownBlockParser.parse(markdown) }
    if (blocks.isEmpty()) {
        EmptyPreviewMessage(
            title = "Empty document",
            subtitle = "This Markdown file has no content.",
            palette = palette,
        )
        return
    }

    SelectionContainer(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState()),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 18.dp, vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            blocks.forEach { block ->
                when (block) {
                    is MarkdownBlock.Heading -> {
                        val size = when (block.level) {
                            1 -> 21.sp
                            2 -> 17.5.sp
                            else -> 15.5.sp
                        }
                        val weight = if (block.level <= 2) FontWeight.Bold else FontWeight.SemiBold
                        Text(
                            text = remember(block.text, palette) { buildInlineMarkdown(block.text, palette) },
                            fontSize = size,
                            lineHeight = (size.value + 6f).sp,
                            fontWeight = weight,
                            color = palette.textPrimary,
                            modifier = Modifier.padding(top = if (block.level == 1) 6.dp else 4.dp),
                        )
                    }
                    is MarkdownBlock.Paragraph -> {
                        Text(
                            text = remember(block.text, palette) { buildInlineMarkdown(block.text, palette) },
                            style = HerdallTextRoles.subheadline,
                            lineHeight = 21.sp,
                            color = palette.textPrimary,
                        )
                    }
                    is MarkdownBlock.BulletList -> {
                        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            block.items.forEach { item ->
                                Row(
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    verticalAlignment = Alignment.Top,
                                ) {
                                    Text(
                                        text = "•",
                                        style = HerdallTextRoles.subheadline,
                                        fontWeight = FontWeight.Bold,
                                        color = palette.antigravity,
                                    )
                                    Text(
                                        text = remember(item, palette) { buildInlineMarkdown(item, palette) },
                                        style = HerdallTextRoles.subheadline,
                                        lineHeight = 20.sp,
                                        color = palette.textPrimary,
                                        modifier = Modifier.weight(1f),
                                    )
                                }
                            }
                        }
                    }
                    is MarkdownBlock.NumberedList -> {
                        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            block.items.forEach { (num, itemText) ->
                                Row(
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    verticalAlignment = Alignment.Top,
                                ) {
                                    Text(
                                        text = "$num.",
                                        fontSize = 13.5.sp,
                                        fontWeight = FontWeight.SemiBold,
                                        fontFamily = FontFamily.Monospace,
                                        color = palette.antigravity,
                                        style = MaterialTheme.typography.bodyMedium.copy(fontFeatureSettings = "tnum"),
                                    )
                                    Text(
                                        text = remember(itemText, palette) { buildInlineMarkdown(itemText, palette) },
                                        style = HerdallTextRoles.subheadline,
                                        lineHeight = 20.sp,
                                        color = palette.textPrimary,
                                        modifier = Modifier.weight(1f),
                                    )
                                }
                            }
                        }
                    }
                    is MarkdownBlock.Blockquote -> {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(8.dp))
                                .background(palette.surface)
                                .padding(horizontal = 10.dp, vertical = 8.dp),
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            Box(
                                modifier = Modifier
                                    .width(3.dp)
                                    .heightIn(min = 20.dp)
                                    .clip(RoundedCornerShape(2.dp))
                                    .background(palette.antigravity.copy(alpha = 0.55f)),
                            )
                            Column(
                                modifier = Modifier.weight(1f),
                                verticalArrangement = Arrangement.spacedBy(4.dp),
                            ) {
                                block.lines.forEach { line ->
                                    Text(
                                        text = remember(line, palette) { buildInlineMarkdown(line, palette) },
                                        style = HerdallTextRoles.body,
                                        lineHeight = 20.sp,
                                        fontStyle = FontStyle.Italic,
                                        color = palette.textSecondary,
                                    )
                                }
                            }
                        }
                    }
                    MarkdownBlock.HorizontalRule -> {
                        HorizontalDivider(
                            thickness = 1.dp,
                            color = palette.hairlineStrong,
                            modifier = Modifier.padding(vertical = 4.dp),
                        )
                    }
                    is MarkdownBlock.CodeBlock -> {
                        MarkdownCodeBlockCard(
                            language = block.language,
                            code = block.code,
                            palette = palette,
                        )
                    }
                }
            }
        }
    }
}

@Composable
internal fun MarkdownCodeBlockCard(
    language: String?,
    code: String,
    palette: HerdallPalette,
) {
    val context = LocalContext.current
    val haptics = LocalHapticFeedback.current
    val scope = rememberCoroutineScope()
    var copied by remember(code) { mutableStateOf(false) }
    var copyJob by remember(code) { mutableStateOf<Job?>(null) }

    DisposableEffect(code) {
        onDispose { copyJob?.cancel() }
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(9.dp))
            .border(1.dp, palette.hairlineStrong, RoundedCornerShape(9.dp)),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(palette.surface)
                .padding(start = 12.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = (language?.takeIf { it.isNotBlank() } ?: "CODE").uppercase(),
                style = HerdallTextRoles.caption,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
                letterSpacing = 0.5.sp,
                color = palette.textMuted,
            )

            Box(
                modifier = Modifier
                    .defaultMinSize(minWidth = 48.dp, minHeight = 48.dp)
                    .clickable(role = Role.Button) {
                        val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                        cm?.setPrimaryClip(ClipData.newPlainText("Code block", code))
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        copied = true
                        copyJob?.cancel()
                        copyJob = scope.launch {
                            delay(1_500L)
                            copied = false
                        }
                    }
                    .clearAndSetSemantics {
                        contentDescription = if (copied) "Copied code block" else "Copy code block"
                    },
                contentAlignment = Alignment.Center,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                    modifier = Modifier.padding(horizontal = 8.dp),
                ) {
                    val fg = if (copied) palette.running else palette.textSecondary
                    Icon(
                        imageVector = if (copied) Icons.Rounded.Check else Icons.Rounded.ContentCopy,
                        contentDescription = null,
                        tint = fg,
                        modifier = Modifier.size(13.dp),
                    )
                    Text(
                        text = if (copied) "Copied" else "Copy",
                        style = HerdallTextRoles.label,
                        fontWeight = FontWeight.SemiBold,
                        color = fg,
                    )
                }
            }
        }

        HorizontalDivider(thickness = 1.dp, color = palette.hairline)

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .background(palette.inset)
                .horizontalScroll(rememberScrollState()),
        ) {
            Text(
                text = code.ifEmpty { " " },
                style = HerdallTextRoles.bodySmall,
                lineHeight = 18.sp,
                fontFamily = FontFamily.Monospace,
                color = palette.textPrimary,
                softWrap = false,
                modifier = Modifier.padding(12.dp),
            )
        }
    }
}

// MARK: - Hardened Sandboxed Offline HTML WebView

internal object SandboxedHtmlSanitizer {
    private val cspMetaRegex = Regex(
        """<meta\b[^>]*\bhttp-equiv\s*=\s*(?:"[^"]*content-security-policy[^"]*"|'[^']*content-security-policy[^']*'|content-security-policy\b)[^>]*>""",
        setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL),
    )
    private val baseTagRegex = Regex(
        """<base\b[^>]*>""",
        setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL),
    )
    private val viewportMetaRegex = Regex(
        """<meta\b[^>]*\bname\s*=\s*(?:"viewport"|'viewport'|viewport\b)[^>]*>""",
        setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL),
    )
    // Anchored at document start (\A): matches leading whitespace/BOM, comments, optional <!DOCTYPE>,
    // and optional <html>, followed by an optional real <head> tag. Prevents `<head>` inside
    // `<script>`, `<style>`, or attribute values from hijacking CSP injection.
    private val prologueRegex = Regex(
        """\A(?:[\s\uFEFF]|<!--[\s\S]*?-->)*(?:<!DOCTYPE\b[^>]*>(?:[\s]|<!--[\s\S]*?-->)*)?(?:<html\b[^>]*>(?:[\s]|<!--[\s\S]*?-->)*)?(<head\b[^>]*>)?""",
        setOf(RegexOption.IGNORE_CASE),
    )

    fun prepareHtml(
        rawHtml: String,
        jsEnabled: Boolean,
        viewport: HtmlViewportMode,
    ): String {
        var cleaned = cspMetaRegex.replace(rawHtml, "")
        cleaned = baseTagRegex.replace(cleaned, "")
        cleaned = viewportMetaRegex.replace(cleaned, "")

        val cspDirective = if (jsEnabled) {
            "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'"
        } else {
            "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'"
        }

        val injectedTags = buildString {
            append("""<meta http-equiv="Content-Security-Policy" content="$cspDirective">""")
            append('\n')
            append("""<meta name="viewport" content="${viewport.metaContent}">""")
        }

        val prologueMatch = prologueRegex.find(cleaned)
        val headGroup = prologueMatch?.groups?.get(1)
        if (headGroup != null) {
            val insertAt = headGroup.range.last + 1
            return cleaned.substring(0, insertAt) + "\n" + injectedTags + "\n" + cleaned.substring(insertAt)
        }

        val headBlock = "<head>\n$injectedTags\n</head>"
        val insertAt = if (prologueMatch != null) prologueMatch.range.last + 1 else 0
        return if (insertAt == 0) {
            "$headBlock\n$cleaned"
        } else {
            cleaned.substring(0, insertAt) + "\n" + headBlock + "\n" + cleaned.substring(insertAt)
        }
    }
}

private data class HtmlLoadKey(
    val rawHtml: String,
    val jsEnabled: Boolean,
    val viewportMode: HtmlViewportMode,
    val reloadNonce: Int,
)

@Composable
private fun HtmlPreviewBody(
    rawHtml: String,
    jsEnabled: Boolean,
    viewportMode: HtmlViewportMode,
    reloadNonce: Int,
    blockedToast: String?,
    onToggleJs: () -> Unit,
    onToggleViewport: () -> Unit,
    onReload: () -> Unit,
    onBlockedNavigation: () -> Unit,
    palette: HerdallPalette,
) {
    Column(modifier = Modifier.fillMaxSize()) {
        // HTML Toolbar
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(palette.canvas)
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // Opt-in JS toggle (OFF by default)
            Box(
                modifier = Modifier
                    .defaultMinSize(minWidth = 48.dp, minHeight = 48.dp)
                    .clickable(role = Role.Switch, onClick = onToggleJs)
                    .clearAndSetSemantics {
                        contentDescription = "JavaScript execution"
                        stateDescription = if (jsEnabled) "Enabled" else "Disabled"
                    },
                contentAlignment = Alignment.Center,
            ) {
                Row(
                    modifier = Modifier
                        .height(32.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .background(
                            if (jsEnabled) palette.waiting.copy(alpha = palette.pillTintAlpha) else palette.surface,
                        )
                        .border(
                            1.dp,
                            if (jsEnabled) palette.waiting.copy(alpha = 0.40f) else palette.hairline,
                            RoundedCornerShape(8.dp),
                        )
                        .padding(horizontal = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    val fg = if (jsEnabled) palette.waiting else palette.textSecondary
                    Icon(
                        imageVector = Icons.Rounded.Bolt,
                        contentDescription = null,
                        tint = fg,
                        modifier = Modifier.size(14.dp),
                    )
                    Text(
                        text = if (jsEnabled) "JS On" else "Enable JS",
                        style = HerdallTextRoles.counter,
                        fontWeight = FontWeight.SemiBold,
                        color = fg,
                    )
                }
            }

            // Viewport toggle (Mobile 1:1 <-> Fit Desktop)
            Box(
                modifier = Modifier
                    .defaultMinSize(minWidth = 48.dp, minHeight = 48.dp)
                    .clickable(role = Role.Button, onClick = onToggleViewport)
                    .clearAndSetSemantics {
                        contentDescription = "Viewport mode"
                        stateDescription = viewportMode.label
                    },
                contentAlignment = Alignment.Center,
            ) {
                Row(
                    modifier = Modifier
                        .height(32.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .background(palette.antigravity.copy(alpha = palette.pillTintAlpha))
                        .border(1.dp, palette.antigravity.copy(alpha = 0.35f), RoundedCornerShape(8.dp))
                        .padding(horizontal = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    Icon(
                        imageVector = if (viewportMode == HtmlViewportMode.MOBILE) {
                            Icons.Rounded.PhoneAndroid
                        } else {
                            Icons.Rounded.DesktopWindows
                        },
                        contentDescription = null,
                        tint = palette.antigravity,
                        modifier = Modifier.size(14.dp),
                    )
                    Text(
                        text = viewportMode.label,
                        style = HerdallTextRoles.counter,
                        fontWeight = FontWeight.SemiBold,
                        color = palette.antigravity,
                    )
                }
            }

            // Reload button
            Box(
                modifier = Modifier
                    .defaultMinSize(minWidth = 48.dp, minHeight = 48.dp)
                    .clickable(role = Role.Button, onClick = onReload)
                    .clearAndSetSemantics {
                        contentDescription = "Reload HTML preview"
                    },
                contentAlignment = Alignment.Center,
            ) {
                Row(
                    modifier = Modifier
                        .height(32.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .background(palette.surface)
                        .border(1.dp, palette.hairline, RoundedCornerShape(8.dp))
                        .padding(horizontal = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Refresh,
                        contentDescription = null,
                        tint = palette.textSecondary,
                        modifier = Modifier.size(14.dp),
                    )
                    Text(
                        text = "Reload",
                        style = HerdallTextRoles.counter,
                        fontWeight = FontWeight.SemiBold,
                        color = palette.textSecondary,
                    )
                }
            }
        }

        HorizontalDivider(thickness = 1.dp, color = palette.hairline)

        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .background(Color.White),
            contentAlignment = Alignment.BottomCenter,
        ) {
            SandboxedHtmlWebView(
                rawHtml = rawHtml,
                jsEnabled = jsEnabled,
                viewportMode = viewportMode,
                reloadNonce = reloadNonce,
                onBlockedNavigation = onBlockedNavigation,
                modifier = Modifier.fillMaxSize(),
            )

            androidx.compose.animation.AnimatedVisibility(
                visible = blockedToast != null,
                enter = fadeIn(),
                exit = fadeOut(),
                modifier = Modifier
                    .padding(horizontal = 16.dp, vertical = 16.dp),
            ) {
                Row(
                    modifier = Modifier
                        .shadow(8.dp, RoundedCornerShape(10.dp))
                        .clip(RoundedCornerShape(10.dp))
                        .background(palette.surfaceElevated)
                        .border(1.dp, palette.waiting.copy(alpha = 0.45f), RoundedCornerShape(10.dp))
                        .padding(horizontal = 14.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Shield,
                        contentDescription = null,
                        tint = palette.waiting,
                        modifier = Modifier.size(15.dp),
                    )
                    Text(
                        text = blockedToast.orEmpty(),
                        style = HerdallTextRoles.bodySmall,
                        fontWeight = FontWeight.SemiBold,
                        color = palette.textPrimary,
                    )
                }
            }
        }
    }
}

@Composable
private fun SandboxedHtmlWebView(
    rawHtml: String,
    jsEnabled: Boolean,
    viewportMode: HtmlViewportMode,
    reloadNonce: Int,
    onBlockedNavigation: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var lastLoadKey by remember { mutableStateOf<HtmlLoadKey?>(null) }
    val latestBlockedCallback = remember { mutableStateOf(onBlockedNavigation) }
    latestBlockedCallback.value = onBlockedNavigation

    AndroidView(
        modifier = modifier.background(Color.White),
        factory = { ctx ->
            WebView(ctx).apply {
                setBackgroundColor(AndroidColor.WHITE)
                applySandboxedSettings(jsEnabled = jsEnabled, viewportMode = viewportMode)

                webViewClient = object : WebViewClient() {
                    override fun shouldInterceptRequest(
                        view: WebView?,
                        request: WebResourceRequest?,
                    ): WebResourceResponse {
                        return WebResourceResponse(
                            "text/plain",
                            "utf-8",
                            403,
                            "Blocked",
                            emptyMap(),
                            ByteArrayInputStream(ByteArray(0)),
                        )
                    }

                    override fun shouldOverrideUrlLoading(
                        view: WebView?,
                        request: WebResourceRequest?,
                    ): Boolean {
                        latestBlockedCallback.value()
                        return true
                    }
                }

                webChromeClient = object : WebChromeClient() {
                    override fun onJsAlert(
                        view: WebView?,
                        url: String?,
                        message: String?,
                        result: JsResult?,
                    ): Boolean {
                        result?.cancel()
                        return true
                    }

                    override fun onJsConfirm(
                        view: WebView?,
                        url: String?,
                        message: String?,
                        result: JsResult?,
                    ): Boolean {
                        result?.cancel()
                        return true
                    }

                    override fun onJsPrompt(
                        view: WebView?,
                        url: String?,
                        message: String?,
                        defaultValue: String?,
                        result: JsPromptResult?,
                    ): Boolean {
                        result?.cancel()
                        return true
                    }

                    override fun onCreateWindow(
                        view: WebView?,
                        isDialog: Boolean,
                        isUserGesture: Boolean,
                        resultMsg: Message?,
                    ): Boolean {
                        latestBlockedCallback.value()
                        return false
                    }
                }
            }
        },
        update = { webView ->
            val nextKey = HtmlLoadKey(
                rawHtml = rawHtml,
                jsEnabled = jsEnabled,
                viewportMode = viewportMode,
                reloadNonce = reloadNonce,
            )
            if (lastLoadKey != nextKey) {
                lastLoadKey = nextKey
                webView.applySandboxedSettings(jsEnabled = jsEnabled, viewportMode = viewportMode)
                webView.stopLoading()
                val sanitizedHtml = SandboxedHtmlSanitizer.prepareHtml(
                    rawHtml = rawHtml,
                    jsEnabled = jsEnabled,
                    viewport = viewportMode,
                )
                webView.loadDataWithBaseURL(null, sanitizedHtml, "text/html", "utf-8", null)
            }
        },
        onRelease = { webView ->
            webView.stopLoading()
            webView.loadUrl("about:blank")
            webView.webViewClient = WebViewClient()
            webView.webChromeClient = null
            (webView.parent as? ViewGroup)?.removeView(webView)
            webView.removeAllViews()
            webView.destroy()
        },
    )
}

// JavaScript is OFF by default (`jsEnabled = false`) and requires an explicit user opt-in toggle.
// Even when enabled, the WebView enforces `blockNetworkLoads = true`, unconditional HTTP 403 in
// `shouldInterceptRequest`, no `addJavascriptInterface` bridges, and a strict inline-only CSP.
@SuppressLint("SetJavaScriptEnabled")
@Suppress("DEPRECATION")
private fun WebView.applySandboxedSettings(
    jsEnabled: Boolean,
    viewportMode: HtmlViewportMode,
) {
    settings.javaScriptEnabled = jsEnabled
    settings.blockNetworkLoads = true
    settings.domStorageEnabled = false
    settings.allowFileAccess = false
    settings.allowContentAccess = false
    settings.setGeolocationEnabled(false)
    settings.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
    settings.javaScriptCanOpenWindowsAutomatically = false
    settings.setSupportMultipleWindows(false)
    settings.cacheMode = WebSettings.LOAD_NO_CACHE
    settings.useWideViewPort = viewportMode == HtmlViewportMode.DESKTOP
    settings.loadWithOverviewMode = viewportMode == HtmlViewportMode.DESKTOP
    settings.builtInZoomControls = true
    settings.displayZoomControls = false
}

// MARK: - Actionable Error & Empty States

@Composable
private fun PreviewErrorStateView(
    response: FilePreviewResponse?,
    onRetry: () -> Unit,
    palette: HerdallPalette,
) {
    val info = remember(response, palette) { errorInfoFor(response, palette) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 28.dp, vertical = 24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Box(
            modifier = Modifier
                .size(52.dp)
                .clip(RoundedCornerShape(14.dp))
                .background(info.tint.copy(alpha = palette.pillTintAlpha))
                .border(1.dp, info.tint.copy(alpha = 0.32f), RoundedCornerShape(14.dp)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = info.icon,
                contentDescription = null,
                tint = info.tint,
                modifier = Modifier.size(24.dp),
            )
        }

        Spacer(Modifier.height(14.dp))

        Text(
            text = info.title,
            style = HerdallTextRoles.subheadline,
            fontWeight = FontWeight.SemiBold,
            color = palette.textPrimary,
            textAlign = TextAlign.Center,
        )

        Spacer(Modifier.height(8.dp))

        Text(
            text = info.message,
            style = HerdallTextRoles.bodySmall,
            lineHeight = 20.sp,
            color = palette.textSecondary,
            textAlign = TextAlign.Center,
        )

        if (info.allowRetry) {
            Spacer(Modifier.height(16.dp))
            Box(
                modifier = Modifier
                    .defaultMinSize(minWidth = 48.dp, minHeight = 48.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .clickable(role = Role.Button, onClick = onRetry),
                contentAlignment = Alignment.Center,
            ) {
                Row(
                    modifier = Modifier
                        .height(40.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(palette.antigravity.copy(alpha = palette.pillTintAlpha))
                        .border(1.dp, palette.antigravity.copy(alpha = 0.38f), RoundedCornerShape(10.dp))
                        .padding(horizontal = 18.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Refresh,
                        contentDescription = null,
                        tint = palette.antigravity,
                        modifier = Modifier.size(16.dp),
                    )
                    Text(
                        text = "Retry",
                        style = HerdallTextRoles.body,
                        fontWeight = FontWeight.SemiBold,
                        color = palette.antigravity,
                    )
                }
            }
        }
    }
}

private fun errorInfoFor(
    response: FilePreviewResponse?,
    palette: HerdallPalette,
): PreviewErrorInfo {
    return when (response?.errorCode?.lowercase() ?: "offline") {
        "disabled" -> PreviewErrorInfo(
            icon = Icons.Rounded.VisibilityOff,
            tint = palette.textSecondary,
            title = "File preview is off",
            message = "Enable in Herdall Mac Settings → File & Artifact Preview.",
            allowRetry = false,
        )
        "tcc_blocked" -> PreviewErrorInfo(
            icon = Icons.Rounded.Lock,
            tint = palette.waiting,
            title = "macOS folder access needed",
            message = "Grant Herdall Files & Folders access in Mac System Settings → Privacy & Security.",
            allowRetry = false,
        )
        "blocked_sensitive" -> PreviewErrorInfo(
            icon = Icons.Rounded.Block,
            tint = palette.error,
            title = "Sensitive file blocked",
            message = "Files that may contain secrets or credentials are never sent to mobile.",
            allowRetry = false,
        )
        "binary_file" -> PreviewErrorInfo(
            icon = Icons.Rounded.FolderZip,
            tint = palette.textSecondary,
            title = "Binary file",
            message = "Binary files cannot be previewed on mobile. Open it on your Mac.",
            allowRetry = false,
        )
        "not_allowlisted" -> PreviewErrorInfo(
            icon = Icons.Rounded.FolderOff,
            tint = palette.waiting,
            title = "File not in session scope",
            message = "Only files touched by this session can be previewed.",
            allowRetry = false,
        )
        "not_found" -> PreviewErrorInfo(
            icon = Icons.AutoMirrored.Rounded.HelpOutline,
            tint = palette.textSecondary,
            title = "File not found",
            message = "This file may have been moved or deleted on your Mac.",
            allowRetry = false,
        )
        "timeout" -> PreviewErrorInfo(
            icon = Icons.Rounded.Schedule,
            tint = palette.waiting,
            title = "Preview timed out",
            message = "Your Mac took too long to respond.",
            allowRetry = true,
        )
        "unsupported_daemon" -> PreviewErrorInfo(
            icon = Icons.Rounded.SystemUpdate,
            tint = palette.antigravity,
            title = "Mac update required",
            message = "Update Herdall on your Mac to preview files.",
            allowRetry = false,
        )
        else -> PreviewErrorInfo(
            icon = Icons.Rounded.WifiOff,
            tint = palette.error,
            title = "Mac host is offline",
            message = response?.errorMessage?.takeIf { it.isNotBlank() }
                ?: "Mac host is offline. Reconnect to preview files.",
            allowRetry = true,
        )
    }
}

@Composable
private fun EmptyPreviewMessage(
    title: String,
    subtitle: String,
    palette: HerdallPalette,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = title,
            style = HerdallTextRoles.subheadline,
            fontWeight = FontWeight.SemiBold,
            color = palette.textPrimary,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(6.dp))
        Text(
            text = subtitle,
            style = HerdallTextRoles.bodySmall,
            color = palette.textSecondary,
            textAlign = TextAlign.Center,
        )
    }
}

// MARK: - Helpers

private fun isMarkdownFile(fileName: String, language: String?): Boolean {
    val ext = fileName.substringAfterLast('.', "").lowercase()
    return ext in setOf("md", "markdown", "mdx") || language?.equals("markdown", ignoreCase = true) == true
}

private fun isHtmlFile(fileName: String, language: String?): Boolean {
    val ext = fileName.substringAfterLast('.', "").lowercase()
    return ext in setOf("html", "htm") || language?.equals("html", ignoreCase = true) == true
}

private fun previewFileVisual(fileName: String, palette: HerdallPalette): PreviewFileVisual {
    val ext = fileName.substringAfterLast('.', "").lowercase()
    return when (ext) {
        "md", "markdown", "mdx" -> PreviewFileVisual(Icons.Rounded.Description, palette.antigravity, false)
        "html", "htm" -> PreviewFileVisual(Icons.Rounded.Public, palette.grok, false)
        "json", "yaml", "yml", "toml" -> PreviewFileVisual(Icons.Rounded.DataObject, palette.textSecondary, true)
        "rs", "swift", "kt", "kts", "ts", "tsx", "js", "jsx", "py", "go", "java",
        "c", "h", "cpp", "cc", "cs", "rb", "php", "sh", "zsh", "bash", "sql",
        "css", "scss", "xml", "gradle",
        -> PreviewFileVisual(Icons.Rounded.Code, palette.textSecondary, true)
        else -> PreviewFileVisual(Icons.AutoMirrored.Rounded.InsertDriveFile, palette.textMuted, true)
    }
}
