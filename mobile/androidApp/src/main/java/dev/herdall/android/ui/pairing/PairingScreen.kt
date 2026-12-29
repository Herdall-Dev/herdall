package dev.herdall.android.ui.pairing

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.herdall.android.HerdallAndroidViewModel
import dev.herdall.android.R
import dev.herdall.android.ui.common.PillField
import dev.herdall.android.ui.common.PrimaryButton
import dev.herdall.android.ui.common.QuietButton
import dev.herdall.android.ui.common.SubScreenList
import dev.herdall.android.ui.common.TonalButton
import dev.herdall.android.ui.common.openAppSettings
import dev.herdall.android.ui.common.readClipboard
import dev.herdall.android.ui.theme.herdallColors
import dev.herdall.shared.cloud.CLOUD_LINK_PREFIX
import dev.herdall.shared.model.diagnosePairingError

/** A link of a computer, or the one link of the user's cloud sessions. */
internal fun isPairingLink(text: String): Boolean =
    text.startsWith("herdall://pair?") || text.startsWith(CLOUD_LINK_PREFIX)

/** Scan the code of the computer, or paste its link. */
@Composable
internal fun PairingScreen(vm: HerdallAndroidViewModel, onBack: () -> Unit, onPaired: () -> Unit) {
    val context = LocalContext.current
    val busy by vm.pairingBusy.collectAsStateWithLifecycle()
    val error by vm.pairingError.collectAsStateWithLifecycle()
    val link by vm.pairUriInput.collectAsStateWithLifecycle()
    fun hasCamera() =
        ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
    var canScan by remember { mutableStateOf(hasCamera()) }
    var refused by rememberSaveable { mutableStateOf(false) }
    var scanned by remember { mutableStateOf<String?>(null) }
    var showsLink by rememberSaveable { mutableStateOf(link.isNotBlank()) }
    var nothingCopied by remember { mutableStateOf(false) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { canScan = hasCamera() }
    DisposableEffect(Unit) { onDispose { vm.clearPairingError() } }
    // The same code can be tried again after a failure.
    LaunchedEffect(error) { if (error != null) scanned = null }

    val askForCamera = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        canScan = granted
        refused = !granted
    }
    fun pair(uri: String) {
        if (!busy) vm.pairWithUri(uri, onPaired)
    }

    SubScreenList(stringResource(R.string.pairing_title), onBack) {
        item {
            Column(
                Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp),
            ) {
                Text(stringResource(R.string.pairing_text), style = MaterialTheme.typography.bodyLarge)
                Spacer(Modifier.height(16.dp))
                if (canScan) {
                    val label = stringResource(R.string.pairing_camera)
                    Box(
                        Modifier
                            .align(Alignment.CenterHorizontally)
                            .widthIn(max = 420.dp)
                            .fillMaxWidth()
                            .aspectRatio(1f)
                            .clip(RoundedCornerShape(28.dp))
                            .semantics { contentDescription = label },
                        contentAlignment = Alignment.Center,
                    ) {
                        QrCameraPreview(Modifier.fillMaxSize()) { code ->
                            if (scanned == null && !busy && isPairingLink(code)) {
                                scanned = code
                                pair(code)
                            }
                        }
                        Box(
                            Modifier
                                .size(200.dp)
                                .border(3.dp, Color.White.copy(alpha = 0.9f), RoundedCornerShape(24.dp)),
                        )
                    }
                } else {
                    PrimaryButton(
                        stringResource(if (refused) R.string.pairing_camera_settings else R.string.pairing_camera_allow),
                        onClick = {
                            if (refused) openAppSettings(context) else askForCamera.launch(Manifest.permission.CAMERA)
                        },
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                if (busy) {
                    Row(Modifier.padding(top = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                        CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
                        Spacer(Modifier.width(12.dp))
                        Text(
                            stringResource(R.string.pairing_busy),
                            style = MaterialTheme.typography.bodyLarge,
                            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                        )
                    }
                }
                error?.takeIf { it.isNotBlank() && !busy }?.let { PairingProblem(it) }
                Spacer(Modifier.height(16.dp))
                // The clipboard is read on this tap and never before it.
                TonalButton(
                    stringResource(R.string.pairing_paste),
                    onClick = {
                        val copied = readClipboard(context)?.takeIf(::isPairingLink)
                        nothingCopied = copied == null
                        if (copied == null) {
                            showsLink = true
                        } else {
                            vm.updatePairUriInput(copied)
                            pair(copied)
                        }
                    },
                    enabled = !busy,
                    modifier = Modifier.fillMaxWidth(),
                )
                if (nothingCopied) {
                    Text(
                        stringResource(R.string.pairing_nothing_copied),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier
                            .padding(top = 8.dp)
                            .semantics { liveRegion = LiveRegionMode.Polite },
                    )
                }
                if (showsLink) {
                    Spacer(Modifier.height(16.dp))
                    PillField(
                        value = link,
                        onValueChange = {
                            nothingCopied = false
                            vm.updatePairUriInput(it)
                        },
                        placeholder = "herdall://pair?\u2026",
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
                        keyboardActions = KeyboardActions(onGo = { if (link.isNotBlank()) pair(link.trim()) }),
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Spacer(Modifier.height(8.dp))
                    PrimaryButton(
                        stringResource(R.string.pairing_connect),
                        onClick = { pair(link.trim()) },
                        enabled = !busy && link.isNotBlank(),
                        modifier = Modifier.fillMaxWidth(),
                    )
                } else {
                    QuietButton(
                        stringResource(R.string.pairing_type),
                        onClick = { showsLink = true },
                        modifier = Modifier
                            .align(Alignment.CenterHorizontally)
                            .padding(top = 4.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun PairingProblem(message: String) {
    val context = LocalContext.current
    val advice = remember(message) { diagnosePairingError(message) }
    Column(
        Modifier
            .padding(top = 16.dp)
            .semantics(mergeDescendants = false) { liveRegion = LiveRegionMode.Polite },
    ) {
        Text(advice.title, style = MaterialTheme.typography.titleMedium, color = herdallColors.fail)
        Text(advice.guidance.replace("`", ""), style = MaterialTheme.typography.bodyLarge)
        if (advice.suggestOpenSettings) {
            QuietButton(stringResource(R.string.pairing_open_settings), onClick = { openAppSettings(context) })
        }
    }
}
