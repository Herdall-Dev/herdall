package dev.herdall.android.ui.screenshot

import android.graphics.BitmapFactory
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Undo
import androidx.compose.material.icons.outlined.ArrowDropDown
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.DeleteSweep
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.NormalizedStroke
import dev.herdall.android.PendingInboxDraft
import dev.herdall.android.R
import dev.herdall.android.ui.common.PillField
import dev.herdall.android.ui.common.PrimaryButton
import dev.herdall.android.ui.common.QuietButton
import dev.herdall.android.ui.common.VoiceDictationButton
import dev.herdall.android.ui.common.rememberOnDeviceVoiceDictator
import dev.herdall.shared.model.ConnectionState
import dev.herdall.shared.model.InboxRow
import kotlin.math.hypot
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private const val GENERAL = "shared-inbox"
private const val MAX_CAPTION = 500
private const val MAX_STROKES = 100
private val Pen = Color(0xFFFF3B30)
private val PenEdge = Color(0x78000000)

/**
 * Mark something on a screenshot and hand it to an agent. The picture goes to the computer's inbox
 * folder; the note names the session it is for.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ScreenshotScreen(vm: HerdallAndroidViewModel, draft: PendingInboxDraft) {
    val mission by vm.missionState.collectAsStateWithLifecycle()
    val connection by vm.connectionState.collectAsStateWithLifecycle()
    val isDemo by vm.isDemoMode.collectAsStateWithLifecycle()
    val capabilities by vm.hostCapabilities.collectAsStateWithLifecycle()
    val busy by vm.inboxBusy.collectAsStateWithLifecycle()
    val seenOutcomes by vm.seenOutcomes.collectAsStateWithLifecycle()

    var picture by remember(draft.id) { mutableStateOf<ImageBitmap?>(null) }
    var isDecoded by remember(draft.id) { mutableStateOf(false) }
    LaunchedEffect(draft.id) {
        picture = withContext(Dispatchers.Default) {
            runCatching {
                BitmapFactory.decodeByteArray(draft.previewJpegBytes, 0, draft.previewJpegBytes.size)?.asImageBitmap()
            }.getOrNull()
        }
        isDecoded = true
    }

    val hosts by vm.pairedHosts.collectAsStateWithLifecycle()
    val host by vm.pairedHost.collectAsStateWithLifecycle()
    val rows = remember(mission, seenOutcomes) {
        mission.inboxSections(seenOutcomes, System.currentTimeMillis()).flatMap { it.rows }
            // The picture goes to the computer, where a cloud session cannot open it.
            .filter { it.session.cloud == null }
    }
    var chosen by remember(draft.id) { mutableStateOf<String?>(null) }
    // The session it was taken for, then the first one in the list, until the user picks.
    val target = chosen?.takeIf { key -> key == GENERAL || rows.any { it.sessionKey == key } }
        ?: draft.preferredSessionKey?.takeIf { key -> rows.any { it.sessionKey == key } }
        ?: rows.firstOrNull()?.sessionKey
        ?: GENERAL
    var caption by remember(draft.id) { mutableStateOf(draft.initialCaption.take(MAX_CAPTION)) }
    var strokes by remember(draft.id) { mutableStateOf<List<NormalizedStroke>>(emptyList()) }
    val voice = rememberOnDeviceVoiceDictator(draft.id) { caption = it.take(MAX_CAPTION) }

    val problem = when {
        isDemo -> null
        host?.isCloud == true ->
            if (hosts.all { it.isCloud }) R.string.screenshot_unpaired else R.string.screenshot_cloud
        connection is ConnectionState.Unpaired || connection is ConnectionState.Revoked -> R.string.screenshot_unpaired
        connection is ConnectionState.HostOffline -> R.string.screenshot_offline
        connection !is ConnectionState.Connected || !mission.isInitialLoaded -> R.string.screenshot_connecting
        !capabilities.inboxEnabled -> R.string.screenshot_unsupported
        else -> null
    }

    Dialog(
        onDismissRequest = vm::dismissPendingInboxDraft,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        DialogStatusBar()
        Scaffold(
            containerColor = MaterialTheme.colorScheme.background,
            topBar = {
                CenterAlignedTopAppBar(
                    title = {
                        Text(
                            stringResource(R.string.screenshot_title),
                            style = MaterialTheme.typography.titleLarge,
                            modifier = Modifier.semantics { heading() },
                        )
                    },
                    navigationIcon = {
                        IconButton(onClick = vm::dismissPendingInboxDraft) {
                            Icon(Icons.Outlined.Close, stringResource(R.string.action_cancel))
                        }
                    },
                    actions = {
                        IconButton(onClick = { strokes = strokes.dropLast(1) }, enabled = strokes.isNotEmpty()) {
                            Icon(Icons.AutoMirrored.Outlined.Undo, stringResource(R.string.screenshot_undo))
                        }
                        IconButton(onClick = { strokes = emptyList() }, enabled = strokes.isNotEmpty()) {
                            Icon(Icons.Outlined.DeleteSweep, stringResource(R.string.screenshot_clear))
                        }
                    },
                    colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
                )
            },
            bottomBar = {
                Column(
                    Modifier
                        .imePadding()
                        .navigationBarsPadding()
                        .heightIn(max = 420.dp)
                        .verticalScroll(rememberScrollState())
                        .padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    TargetPicker(rows, target, onPick = { chosen = it })
                    voice.errorMessage?.let {
                        Text(
                            it,
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                        )
                    }
                    PillField(
                        value = caption,
                        onValueChange = { caption = it.take(MAX_CAPTION) },
                        placeholder = stringResource(R.string.screenshot_caption),
                        trailing = { VoiceDictationButton(voice, caption) },
                        modifier = Modifier.fillMaxWidth(),
                    )
                    if (problem != null) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                stringResource(problem),
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier
                                    .weight(1f)
                                    .padding(horizontal = 4.dp)
                                    .semantics { liveRegion = LiveRegionMode.Polite },
                            )
                            if (problem == R.string.screenshot_offline || problem == R.string.screenshot_connecting) {
                                QuietButton(stringResource(R.string.action_retry), onClick = vm::retryNow)
                            }
                        }
                    }
                    PrimaryButton(
                        stringResource(if (busy) R.string.request_sending else R.string.action_send),
                        onClick = {
                            voice.stop()
                            vm.sendAnnotatedInboxDraft(target, strokes, caption)
                        },
                        enabled = problem == null && !busy && picture != null,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            },
        ) { padding ->
            Column(
                Modifier
                    .fillMaxSize()
                    .padding(padding),
            ) {
                Text(
                    stringResource(R.string.screenshot_hint),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp),
                )
                BoxWithConstraints(
                    Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 8.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    val image = picture
                    when {
                        image != null && draft.width > 0 && draft.height > 0 -> {
                            // The canvas has exactly the shape of the picture, so strokes land where they are drawn.
                            val aspect = draft.width.toFloat() / draft.height
                            val fit = if (maxWidth / maxHeight > aspect) {
                                Modifier.size(maxHeight * aspect, maxHeight)
                            } else {
                                Modifier.size(maxWidth, maxWidth / aspect)
                            }
                            DrawingCanvas(draft.id, image, strokes, onStroke = { if (strokes.size < MAX_STROKES) strokes = strokes + it }, fit)
                        }
                        !isDecoded -> CircularProgressIndicator()
                        else -> Text(stringResource(R.string.error_read_image), style = MaterialTheme.typography.bodyLarge)
                    }
                }
            }
        }
    }
}

@Composable
private fun TargetPicker(rows: List<InboxRow>, target: String, onPick: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val general = stringResource(R.string.screenshot_general)
    val name = rows.firstOrNull { it.sessionKey == target }?.title ?: general
    Box {
        QuietButton(
            stringResource(R.string.screenshot_for, name),
            onClick = { open = true },
            trailing = { Icon(Icons.Outlined.ArrowDropDown, contentDescription = null) },
        )
        DropdownMenu(open, onDismissRequest = { open = false }) {
            rows.forEach { row ->
                DropdownMenuItem(
                    text = {
                        Column {
                            Text(
                                row.title,
                                style = MaterialTheme.typography.bodyLarge,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                row.place,
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    },
                    onClick = {
                        open = false
                        onPick(row.sessionKey)
                    },
                )
            }
            DropdownMenuItem(
                text = { Text(general, style = MaterialTheme.typography.bodyLarge) },
                onClick = {
                    open = false
                    onPick(GENERAL)
                },
            )
        }
    }
}

@Composable
private fun DrawingCanvas(
    id: Long,
    image: ImageBitmap,
    strokes: List<NormalizedStroke>,
    onStroke: (NormalizedStroke) -> Unit,
    modifier: Modifier,
) {
    val current = remember(id) { mutableStateListOf<Pair<Float, Float>>() }
    Box(
        modifier
            .clip(RoundedCornerShape(16.dp))
            .pointerInput(id) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    down.consume()
                    val width = size.width.toFloat().coerceAtLeast(1f)
                    val height = size.height.toFloat().coerceAtLeast(1f)
                    fun point(at: Offset) = (at.x / width).coerceIn(0f, 1f) to (at.y / height).coerceIn(0f, 1f)
                    current.clear()
                    current.add(point(down.position))
                    while (true) {
                        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        change.consume()
                        if (!change.pressed) break
                        val next = point(change.position)
                        val last = current.last()
                        if (current.size < 2_000 && hypot(next.first - last.first, next.second - last.second) > 0.0025f) {
                            current.add(next)
                        }
                    }
                    onStroke(NormalizedStroke(current.toList()))
                    current.clear()
                }
            },
    ) {
        Image(
            image,
            contentDescription = stringResource(R.string.screenshot_picture),
            contentScale = ContentScale.FillBounds,
            modifier = Modifier.fillMaxSize(),
        )
        Canvas(Modifier.fillMaxSize()) {
            strokes.forEach { drawStroke(it.points) }
            if (current.isNotEmpty()) drawStroke(current)
        }
    }
}

private fun DrawScope.drawStroke(points: List<Pair<Float, Float>>) {
    val width = (maxOf(size.width, size.height) * 0.0065f).coerceIn(3.dp.toPx(), 10.dp.toPx())
    fun at(point: Pair<Float, Float>) = Offset(point.first * size.width, point.second * size.height)
    if (points.size == 1) {
        drawCircle(PenEdge, width * 0.85f, at(points[0]))
        drawCircle(Pen, width * 0.6f, at(points[0]))
        return
    }
    val path = Path()
    points.forEachIndexed { index, point ->
        val p = at(point)
        if (index == 0) path.moveTo(p.x, p.y) else path.lineTo(p.x, p.y)
    }
    drawPath(path, PenEdge, style = Stroke(width * 1.45f, cap = StrokeCap.Round, join = StrokeJoin.Round))
    drawPath(path, Pen, style = Stroke(width, cap = StrokeCap.Round, join = StrokeJoin.Round))
}

/** The dialog has a window of its own, which starts with white status bar icons. */
@Composable
private fun DialogStatusBar() {
    val view = LocalView.current
    val dark = isSystemInDarkTheme()
    SideEffect {
        val window = (view.parent as? DialogWindowProvider)?.window ?: return@SideEffect
        WindowCompat.getInsetsController(window, view).apply {
            isAppearanceLightStatusBars = !dark
            isAppearanceLightNavigationBars = !dark
        }
    }
}
