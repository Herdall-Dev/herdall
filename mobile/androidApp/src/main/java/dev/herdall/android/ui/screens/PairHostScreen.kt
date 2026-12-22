package dev.herdall.android.ui.screens

import android.Manifest
import android.app.NotificationManager
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.mlkit.vision.barcode.BarcodeScanning
import com.google.mlkit.vision.common.InputImage
import dev.herdall.android.R
import dev.herdall.android.ui.theme.LocalHerdallPalette
import dev.herdall.shared.model.HostCapabilities
import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.diagnosePairingError
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PairHostScreen(
    pairedHost: PairedHostConfig?,
    pairedHostCount: Int = if (pairedHost != null) 1 else 0,
    pairingBusy: Boolean,
    pairingError: String?,
    manualUri: String,
    liveMonitorEnabled: Boolean = true,
    fcmTokenSynced: Boolean = false,
    isDemoMode: Boolean = false,
    hostCapabilities: HostCapabilities = HostCapabilities(),
    showRunway: Boolean = true,
    showIdleFlightLog: Boolean = true,
    showApprovalCards: Boolean = true,
    showHandoffPrompts: Boolean = true,
    onToggleLiveMonitor: (Boolean) -> Unit = {},
    onToggleRunway: (Boolean) -> Unit = {},
    onToggleIdleFlightLog: (Boolean) -> Unit = {},
    onToggleApprovalCards: (Boolean) -> Unit = {},
    onToggleHandoffPrompts: (Boolean) -> Unit = {},
    onOpenFlightLog: () -> Unit = {},
    onManualUriChange: (String) -> Unit,
    onPairUri: (String) -> Unit,
    onUnpair: () -> Unit,
    onBack: () -> Unit,
) {
    val palette = LocalHerdallPalette.current
    val context = LocalContext.current
    var hasCameraPerm by remember {
        mutableStateOf(
            ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) ==
                PackageManager.PERMISSION_GRANTED
        )
    }
    var scannedOnce by remember { mutableStateOf(false) }
    var showUnpairConfirm by remember { mutableStateOf(false) }

    if (showUnpairConfirm && pairedHost != null) {
        AlertDialog(
            onDismissRequest = { showUnpairConfirm = false },
            title = { Text("Unpair ${pairedHost.hostName}?", color = palette.textPrimary) },
            text = {
                Text(
                    text = "This device will stop receiving live session updates and alerts from ${pairedHost.hostName} until you pair again.",
                    color = palette.textSecondary,
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        showUnpairConfirm = false
                        onUnpair()
                    },
                ) {
                    Text("Unpair Device", color = palette.error)
                }
            },
            dismissButton = {
                TextButton(onClick = { showUnpairConfirm = false }) {
                    Text("Cancel", color = palette.textSecondary)
                }
            },
            containerColor = palette.surfaceElevated,
        )
    }

    val permLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        hasCameraPerm = granted
    }

    LaunchedEffect(pairingError) {
        if (pairingError != null) {
            scannedOnce = false
        }
    }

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
                        if (pairedHost != null || isDemoMode) {
                            stringResource(R.string.pair_title_paired)
                        } else {
                            stringResource(R.string.pair_title_unpaired)
                        },
                    )
                },
            )
        },
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .consumeWindowInsets(innerPadding)
                .imePadding()
                .verticalScroll(rememberScrollState())
                .padding(bottom = 28.dp),
        ) {
            HorizontalDivider(thickness = 1.dp, color = palette.hairline)

            if (pairedHost != null) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp, vertical = 18.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = "PAIRED HOST",
                            style = MaterialTheme.typography.labelMedium,
                            color = palette.running,
                            modifier = Modifier
                                .clip(RoundedCornerShape(6.dp))
                                .background(palette.running.copy(alpha = 0.13f))
                                .padding(horizontal = 8.dp, vertical = 4.dp),
                        )
                        Text(
                            text = when {
                                pairedHost.isRelayOnly -> "VPS · E2EE RELAY"
                                pairedHost.hasRelay -> "E2EE RELAY · TLS 1.3"
                                else -> "TLS 1.3 PINNED"
                            },
                            style = MaterialTheme.typography.labelSmall,
                            color = palette.textMuted,
                        )
                    }
                    Spacer(Modifier.height(10.dp))
                    Text(
                        text = pairedHost.hostName,
                        style = MaterialTheme.typography.headlineSmall,
                        color = palette.textPrimary,
                    )
                    Spacer(Modifier.height(6.dp))
                    Text(
                        text = "ENDPOINTS  ${pairedHost.endpointDisplay}",
                        style = MaterialTheme.typography.labelSmall,
                        color = palette.textSecondary,
                    )
                    Spacer(Modifier.height(2.dp))
                    Text(
                        text = "SHA-256    ${pairedHost.shortFingerprint}…",
                        style = MaterialTheme.typography.labelSmall,
                        color = palette.textMuted,
                    )
                    Spacer(Modifier.height(14.dp))
                    OutlinedButton(
                        onClick = { showUnpairConfirm = true },
                        shape = RoundedCornerShape(10.dp),
                        border = BorderStroke(1.dp, palette.error.copy(alpha = 0.42f)),
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 48.dp),
                    ) {
                        Text(
                            text = if (pairedHostCount > 1) "Unpair ${pairedHost.hostName}" else "Unpair This Device",
                            color = palette.error,
                        )
                    }
                }

                HorizontalDivider(thickness = 1.dp, color = palette.hairline)
            }

            if (pairedHost != null || isDemoMode) {
                val approvalStatusText = when {
                    isDemoMode -> stringResource(R.string.pair_approval_demo)
                    hostCapabilities.canApprove -> stringResource(R.string.pair_approval_authorized)
                    hostCapabilities.gateEnabled -> stringResource(R.string.pair_approval_enable_on_computer)
                    else -> stringResource(R.string.pair_approval_off)
                }
                val approvalStatusColor = if (isDemoMode || hostCapabilities.canApprove) palette.running else palette.waiting

                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp, vertical = 16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = stringResource(R.string.settings_section_title),
                            style = MaterialTheme.typography.labelMedium,
                            color = palette.textMuted,
                        )
                        TextButton(onClick = onOpenFlightLog) {
                            Text(stringResource(R.string.settings_view_activity), color = palette.antigravity)
                        }
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                            Text(stringResource(R.string.settings_usage_limits_title), style = MaterialTheme.typography.titleSmall, color = palette.textPrimary)
                            Text(stringResource(R.string.settings_usage_limits_subtitle), style = MaterialTheme.typography.bodySmall, color = palette.textSecondary)
                        }
                        Switch(checked = showRunway, onCheckedChange = onToggleRunway)
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                            Text(stringResource(R.string.settings_daily_activity_title), style = MaterialTheme.typography.titleSmall, color = palette.textPrimary)
                            Text(stringResource(R.string.settings_daily_activity_subtitle), style = MaterialTheme.typography.bodySmall, color = palette.textSecondary)
                        }
                        Switch(checked = showIdleFlightLog, onCheckedChange = onToggleIdleFlightLog)
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                            Text(stringResource(R.string.settings_handoff_title), style = MaterialTheme.typography.titleSmall, color = palette.textPrimary)
                            Text(stringResource(R.string.settings_handoff_subtitle), style = MaterialTheme.typography.bodySmall, color = palette.textSecondary)
                        }
                        Switch(checked = showHandoffPrompts, onCheckedChange = onToggleHandoffPrompts)
                    }

                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Column(modifier = Modifier.fillMaxWidth()) {
                            Text(stringResource(R.string.settings_remote_approvals_title), style = MaterialTheme.typography.titleSmall, color = palette.textPrimary)
                            Text(stringResource(R.string.settings_remote_approvals_subtitle), style = MaterialTheme.typography.bodySmall, color = palette.textSecondary)
                        }
                        Text(
                            text = approvalStatusText,
                            style = MaterialTheme.typography.labelSmall,
                            fontFamily = FontFamily.Monospace,
                            color = approvalStatusColor,
                            modifier = Modifier
                                .clip(RoundedCornerShape(6.dp))
                                .background(approvalStatusColor.copy(alpha = 0.13f))
                                .padding(horizontal = 8.dp, vertical = 3.dp),
                        )
                    }
                }

                HorizontalDivider(thickness = 1.dp, color = palette.hairline)
            }

            if (pairedHost != null) {

                val canPromoteLiveUpdates = remember(context) {
                    if (Build.VERSION.SDK_INT >= 36) {
                        val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
                        nm?.canPostPromotedNotifications() ?: true
                    } else {
                        true
                    }
                }
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp, vertical = 16.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                            Text(
                                text = "LIVE UPDATES & PUSH ALERTS",
                                style = MaterialTheme.typography.labelMedium,
                                color = if (liveMonitorEnabled) palette.running else palette.textMuted,
                            )
                            Spacer(Modifier.height(4.dp))
                            Text(
                                text = when {
                                    !liveMonitorEnabled -> "Live progress cards paused · E2EE push alerts remain active"
                                    fcmTokenSynced -> "Active · Live updates on screen + E2EE FCM push in background"
                                    else -> "Active · Live updates while open · syncing E2EE push…"
                                },
                                style = MaterialTheme.typography.bodySmall,
                                color = palette.textSecondary,
                            )
                        }
                        Switch(
                            checked = liveMonitorEnabled,
                            onCheckedChange = onToggleLiveMonitor,
                        )
                    }
                    if (Build.VERSION.SDK_INT >= 36 && liveMonitorEnabled && !canPromoteLiveUpdates) {
                        Spacer(Modifier.height(10.dp))
                        OutlinedButton(
                            onClick = {
                                val intent = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).apply {
                                    putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
                                }
                                runCatching { context.startActivity(intent) }
                            },
                            shape = RoundedCornerShape(10.dp),
                            border = BorderStroke(1.dp, palette.antigravity.copy(alpha = 0.45f)),
                        ) {
                            Text("Enable Android Live Updates", color = palette.antigravity)
                        }
                    }
                }

                HorizontalDivider(thickness = 1.dp, color = palette.hairline)
            }

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp, vertical = 18.dp),
            ) {
                Text("QR CODE SCANNER", style = MaterialTheme.typography.labelMedium, color = palette.textMuted)
                Spacer(Modifier.height(6.dp))
                Text(
                    text = stringResource(R.string.pair_scanner_hint),
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.textSecondary,
                )
                Spacer(Modifier.height(10.dp))
                if (hasCameraPerm) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(232.dp)
                            .clip(RoundedCornerShape(12.dp))
                            .border(1.dp, palette.hairlineStrong, RoundedCornerShape(12.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        QrCameraPreview(
                            onQrDetected = { code ->
                                if (!scannedOnce && !pairingBusy && code.startsWith("herdall://pair?")) {
                                    scannedOnce = true
                                    onManualUriChange(code)
                                    onPairUri(code)
                                }
                            },
                        )
                        Box(
                            modifier = Modifier
                                .size(164.dp)
                                .border(2.dp, palette.antigravity, RoundedCornerShape(14.dp)),
                        )
                    }
                } else {
                    Text(
                        text = stringResource(R.string.pair_camera_permission_hint),
                        style = MaterialTheme.typography.bodyMedium,
                        color = palette.textSecondary,
                    )
                    Spacer(Modifier.height(12.dp))
                    Button(
                        onClick = { permLauncher.launch(Manifest.permission.CAMERA) },
                        shape = RoundedCornerShape(12.dp),
                        colors = ButtonDefaults.buttonColors(
                            containerColor = palette.textPrimary,
                            contentColor = palette.canvas,
                        ),
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(46.dp),
                    ) {
                        Text("Enable Camera Scanner")
                    }
                }
            }

            HorizontalDivider(thickness = 1.dp, color = palette.hairline)

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp, vertical = 18.dp),
            ) {
                Text("MANUAL PAIRING URI", style = MaterialTheme.typography.labelMedium, color = palette.textMuted)
                val copiedPairUri = remember(manualUri) {
                    val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                    val clip = cm?.primaryClip?.getItemAt(0)?.coerceToText(context)?.toString()?.trim()
                    clip?.takeIf { it.startsWith("herdall://pair?") && it != manualUri.trim() }
                }
                if (copiedPairUri != null) {
                    Spacer(Modifier.height(10.dp))
                    OutlinedButton(
                        onClick = {
                            onManualUriChange(copiedPairUri)
                            onPairUri(copiedPairUri)
                        },
                        enabled = !pairingBusy,
                        shape = RoundedCornerShape(10.dp),
                        border = BorderStroke(1.dp, palette.antigravity.copy(alpha = 0.45f)),
                    ) {
                        Text(stringResource(R.string.pair_use_copied_link), color = palette.antigravity)
                    }
                }
                Spacer(Modifier.height(10.dp))
                OutlinedTextField(
                    value = manualUri,
                    onValueChange = onManualUriChange,
                    placeholder = {
                        Text(
                            "herdall://pair?v=1&h=…",
                            style = MaterialTheme.typography.labelSmall,
                        )
                    },
                    textStyle = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
                    maxLines = 4,
                    shape = RoundedCornerShape(10.dp),
                    modifier = Modifier.fillMaxWidth(),
                )
                if (!pairingError.isNullOrBlank()) {
                    val advice = remember(pairingError) { diagnosePairingError(pairingError) }
                    Spacer(Modifier.height(12.dp))
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(palette.error.copy(alpha = 0.09f))
                            .border(1.dp, palette.error.copy(alpha = 0.32f), RoundedCornerShape(12.dp))
                            .padding(14.dp),
                    ) {
                            Text(
                                text = advice.title,
                                style = MaterialTheme.typography.titleSmall,
                                color = palette.error,
                            )
                            Spacer(Modifier.height(3.dp))
                            Text(
                                text = advice.guidance,
                                style = MaterialTheme.typography.bodySmall,
                                color = palette.textSecondary,
                            )
                            if (advice.suggestOpenSettings) {
                                Spacer(Modifier.height(8.dp))
                                OutlinedButton(
                                    onClick = {
                                        val intent = Intent(
                                            Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                                            Uri.fromParts("package", context.packageName, null),
                                        )
                                        runCatching { context.startActivity(intent) }
                                    },
                                    shape = RoundedCornerShape(9.dp),
                                    border = BorderStroke(1.dp, palette.error.copy(alpha = 0.45f)),
                                ) {
                                    Text("Open App Settings", color = palette.error)
                                }
                            }
                    }
                }
                Spacer(Modifier.height(14.dp))
                Button(
                    onClick = { onPairUri(manualUri) },
                    enabled = !pairingBusy && manualUri.isNotBlank(),
                    shape = RoundedCornerShape(12.dp),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = palette.textPrimary,
                        contentColor = palette.canvas,
                    ),
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(48.dp),
                ) {
                    if (pairingBusy) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(16.dp),
                            strokeWidth = 2.dp,
                            color = palette.canvas,
                        )
                    } else {
                        Text("Connect Securely")
                    }
                }
            }
        }
    }
}

@androidx.annotation.OptIn(androidx.camera.core.ExperimentalGetImage::class)
@Composable
private fun QrCameraPreview(onQrDetected: (String) -> Unit) {
    val lifecycleOwner = LocalLifecycleOwner.current
    val currentOnQrDetected by rememberUpdatedState(onQrDetected)
    val executor = remember { Executors.newSingleThreadExecutor() }
    val scanner = remember { BarcodeScanning.getClient() }
    val providerRef = remember { AtomicReference<ProcessCameraProvider?>(null) }
    val disposed = remember { AtomicBoolean(false) }

    DisposableEffect(Unit) {
        onDispose {
            disposed.set(true)
            runCatching { providerRef.getAndSet(null)?.unbindAll() }
            runCatching { scanner.close() }
            executor.shutdown()
        }
    }

    AndroidView(
        modifier = Modifier.fillMaxSize(),
        factory = { ctx ->
            val previewView = PreviewView(ctx)
            val providerFuture = ProcessCameraProvider.getInstance(ctx)
            providerFuture.addListener({
                if (disposed.get()) return@addListener
                val provider = runCatching { providerFuture.get() }.getOrNull() ?: return@addListener
                providerRef.set(provider)
                val preview = Preview.Builder().build().apply {
                    surfaceProvider = previewView.surfaceProvider
                }
                val analysis = ImageAnalysis.Builder()
                    .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                    .build()
                analysis.setAnalyzer(executor) { imageProxy ->
                    if (disposed.get()) {
                        imageProxy.close()
                        return@setAnalyzer
                    }
                    val mediaImage = imageProxy.image
                    if (mediaImage == null) {
                        imageProxy.close()
                        return@setAnalyzer
                    }
                    try {
                        val input = InputImage.fromMediaImage(
                            mediaImage,
                            imageProxy.imageInfo.rotationDegrees,
                        )
                        scanner.process(input)
                            .addOnSuccessListener { barcodes ->
                                if (disposed.get()) return@addOnSuccessListener
                                for (b in barcodes) {
                                    val raw = b.rawValue
                                    if (!raw.isNullOrBlank()) {
                                        currentOnQrDetected(raw)
                                    }
                                }
                            }
                            .addOnCompleteListener { imageProxy.close() }
                    } catch (_: Throwable) {
                        imageProxy.close()
                    }
                }
                runCatching {
                    provider.unbindAll()
                    provider.bindToLifecycle(
                        lifecycleOwner,
                        CameraSelector.DEFAULT_BACK_CAMERA,
                        preview,
                        analysis,
                    )
                }
            }, ContextCompat.getMainExecutor(ctx))
            previewView
        },
    )
}
