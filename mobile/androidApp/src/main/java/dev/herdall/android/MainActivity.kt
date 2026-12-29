package dev.herdall.android

import android.Manifest
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.core.content.ContextCompat
import dev.herdall.android.ui.HerdallApp
import dev.herdall.android.ui.pairing.isPairingLink
import dev.herdall.android.ui.theme.HerdallTheme
import dev.herdall.shared.model.parseSessionDeepLink

class MainActivity : ComponentActivity() {
    private val vm: HerdallAndroidViewModel by viewModels()

    private val notificationPermLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (granted) {
            vm.onNotificationPermissionGranted()
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        if (savedInstanceState == null) {
            handleDeepLink(intent)
        }

        setContent {
            HerdallTheme {
                HerdallApp(vm, onAskForNotifications = ::requestNotificationPermissionIfNeeded)
            }
        }
    }

    override fun onStart() {
        super.onStart()
        vm.onForeground()
    }

    override fun onStop() {
        vm.onBackground()
        super.onStop()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleDeepLink(intent)
    }

    private fun requestNotificationPermissionIfNeeded() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            notificationPermLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    private fun handleDeepLink(intent: Intent?) {
        if ((applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0 &&
            intent?.getBooleanExtra("demo", false) == true
        ) {
            intent.removeExtra("demo")
            vm.enterDemoMode()
            val selectKey = intent.getStringExtra("select_session")?.trim()?.takeIf { it.isNotEmpty() }
            intent.removeExtra("select_session")
            if (selectKey != null) {
                vm.onSessionDeepLink(selectKey, null, null)
            }
            return
        }
        if (intent?.action == Intent.ACTION_SEND && intent.type?.startsWith("image/") == true) {
            val streamUri: Uri? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
            } else {
                @Suppress("DEPRECATION")
                intent.getParcelableExtra(Intent.EXTRA_STREAM)
            }
            val imageUri: Uri? = streamUri
                ?: intent.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.uri
            if (imageUri != null) {
                val caption = intent.getStringExtra(Intent.EXTRA_TEXT)?.trim()?.takeIf { it.isNotEmpty() }
                intent.action = null
                intent.removeExtra(Intent.EXTRA_STREAM)
                intent.clipData = null
                vm.handleSharedImage(imageUri, caption)
                return
            }
        }
        if (intent?.action == ACTION_OPEN_LIMITS) {
            intent.action = null
            vm.requestOpenLimits(intent.getStringExtra(EXTRA_HOST_ID))
            return
        }
        val uri = intent?.data?.toString() ?: return
        if (isPairingLink(uri)) {
            intent.data = null
            vm.onDeepLinkReceived(uri)
            return
        }
        val target = parseSessionDeepLink(uri)
        if (target != null && target.sessionKey.isNotBlank()) {
            intent.data = null
            vm.onSessionDeepLink(target.sessionKey, target.hostId, target.gateId)
        }
    }

    companion object {
        /** From a low limit notification. */
        const val ACTION_OPEN_LIMITS = "dev.herdall.android.action.OPEN_LIMITS"
        const val EXTRA_HOST_ID = "host_id"
    }
}
