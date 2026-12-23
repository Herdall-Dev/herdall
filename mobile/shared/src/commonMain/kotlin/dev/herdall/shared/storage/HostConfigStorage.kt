package dev.herdall.shared.storage

import dev.herdall.shared.model.PairedHostConfig
import dev.herdall.shared.model.PairedHostsStoreState

interface HostConfigStorage {
    fun load(): PairedHostConfig?
    fun save(config: PairedHostConfig)
    fun clear()

    fun loadFleet(): PairedHostsStoreState {
        val single = load() ?: return PairedHostsStoreState()
        return PairedHostsStoreState(
            hosts = listOf(single),
            activeHostId = single.hostId,
        )
    }

    /** Null while the computers cannot be read yet, see `IosKeychainHostStore`. */
    fun loadFleetOrNull(): PairedHostsStoreState? = loadFleet()

    fun saveFleet(state: PairedHostsStoreState) {
        val active = state.activeHost
        if (active == null) clear() else save(active)
    }
}

class InMemoryHostConfigStorage(initial: PairedHostConfig? = null) : HostConfigStorage {
    private var fleet: PairedHostsStoreState = if (initial != null) {
        PairedHostsStoreState(hosts = listOf(initial), activeHostId = initial.hostId)
    } else {
        PairedHostsStoreState()
    }

    override fun load(): PairedHostConfig? = fleet.activeHost

    override fun save(config: PairedHostConfig) {
        val nextHosts = fleet.hosts.filterNot {
            it.hostId == config.hostId ||
                (config.fingerprintB64Url.isNotBlank() && it.fingerprintB64Url == config.fingerprintB64Url)
        } + config
        fleet = PairedHostsStoreState(hosts = nextHosts, activeHostId = config.hostId)
    }

    override fun clear() {
        fleet = PairedHostsStoreState()
    }

    override fun loadFleet(): PairedHostsStoreState = fleet

    override fun saveFleet(state: PairedHostsStoreState) {
        val normalizedActive = state.activeHost?.hostId
        fleet = PairedHostsStoreState(hosts = state.hosts, activeHostId = normalizedActive)
    }
}
