package dev.herdall.shared.discovery

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo

/**
 * Discovers `_herdall._tcp.` advertised on the local Wi-Fi LAN by the macOS daemon's Bonjour
 * advertiser so DHCP IP changes reconnect automatically without re-scanning QR.
 *
 * Serializes `NsdManager.resolveService` calls so concurrent discoveries never fail with
 * `FAILURE_ALREADY_ACTIVE`.
 */
class AndroidLanDiscovery(
    context: Context,
    private val onServiceFoundHint: (String) -> Unit = {},
    private val onHostResolved: (host: String, port: Int, fpPrefix: String?) -> Unit,
) {
    private val nsdManager =
        context.applicationContext.getSystemService(Context.NSD_SERVICE) as? NsdManager
    private val lock = Any()
    private var listener: NsdManager.DiscoveryListener? = null
    private val pendingResolves = ArrayDeque<NsdServiceInfo>()
    private var resolving = false

    fun start() {
        synchronized(lock) {
            val mgr = nsdManager ?: return
            if (listener != null) return
            val dl = object : NsdManager.DiscoveryListener {
                override fun onDiscoveryStarted(serviceType: String) = Unit
                override fun onDiscoveryStopped(serviceType: String) = Unit
                override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
                    stop()
                }
                override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) = Unit
                override fun onServiceLost(serviceInfo: NsdServiceInfo) = Unit

                override fun onServiceFound(serviceInfo: NsdServiceInfo) {
                    if (!serviceInfo.serviceType.contains("_herdall._tcp")) return
                    serviceInfo.serviceName?.takeIf { it.isNotBlank() }?.let(onServiceFoundHint)
                    enqueueResolve(serviceInfo)
                }
            }
            listener = dl
            runCatching {
                mgr.discoverServices("_herdall._tcp.", NsdManager.PROTOCOL_DNS_SD, dl)
            }.onFailure {
                listener = null
            }
        }
    }

    fun stop() {
        synchronized(lock) {
            val dl = listener ?: return
            listener = null
            pendingResolves.clear()
            resolving = false
            runCatching { nsdManager?.stopServiceDiscovery(dl) }
        }
    }

    private fun enqueueResolve(info: NsdServiceInfo) {
        synchronized(lock) {
            if (listener == null) return
            if (pendingResolves.none { it.serviceName == info.serviceName }) {
                pendingResolves.addLast(info)
            }
            if (!resolving) {
                drainNextLocked()
            }
        }
    }

    @Suppress("DEPRECATION")
    private fun drainNextLocked() {
        val mgr = nsdManager
        if (mgr == null || listener == null || pendingResolves.isEmpty()) {
            resolving = false
            return
        }
        resolving = true
        val next = pendingResolves.removeFirst()
        val started = runCatching {
            mgr.resolveService(next, object : NsdManager.ResolveListener {
                override fun onResolveFailed(info: NsdServiceInfo, errorCode: Int) {
                    synchronized(lock) { drainNextLocked() }
                }

                override fun onServiceResolved(info: NsdServiceInfo) {
                    val ip = info.host?.hostAddress
                    val port = info.port
                    val fpPrefix = info.attributes["fp"]?.decodeToString()
                    if (ip != null && port > 0) {
                        onHostResolved(ip, port, fpPrefix)
                    }
                    synchronized(lock) { drainNextLocked() }
                }
            })
        }.isSuccess
        if (!started) {
            drainNextLocked()
        }
    }
}
