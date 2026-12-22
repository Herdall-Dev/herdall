import CryptoKit
import Darwin
import Foundation

/// Protocol abstracting process, LaunchAgent, health, and file-lock operations so
/// `DaemonLifecycleCoordinator` is 100% deterministic and unit-testable without spawning real daemons.
public protocol DaemonLifecycleBackend: AnyObject {
    func checkHealth() async -> Bool
    func isLaunchAgentLoaded() async -> Bool
    func isDaemonLockHeld() -> Bool
    func hasRunningOwnedChild() -> Bool
    func resolveHelperBinary() -> URL?
    /// Atomically syncs `helper` into `~/.herdall/bin/herdall` when SHA-256 differs. Returns true if updated.
    func syncStableBinaryIfNeeded(from helper: URL) -> Bool
    func spawnOwnedChild(binary: URL, onExit: @escaping @Sendable () -> Void) -> Bool
    func terminateOwnedChildAndWait(timeoutSec: Double) async
    func terminateOwnedChildSynchronously(timeoutSec: Double)
    func restartLaunchAgent(helper: URL) async -> Bool
    func sleep(milliseconds: UInt64) async
}

/// Coordinates daemon startup, attachment, LaunchAgent handoff, and restart without ever spawning
/// a competing child daemon while `dev.herdall.daemon` LaunchAgent or another daemon holds `daemon.lock`.
@MainActor
public final class DaemonLifecycleCoordinator {
    private let backend: DaemonLifecycleBackend
    private let pollIntervalMs: UInt64
    private let launchAgentWaitSec: Double
    private let externalLockWaitSec: Double
    private let spawnWaitSec: Double
    private let restartWaitSec: Double

    public private(set) var ownsDaemonProcess: Bool = false
    private var inFlightTask: Task<Bool, Never>?

    public init(
        backend: DaemonLifecycleBackend,
        pollIntervalMs: UInt64 = 180,
        launchAgentWaitSec: Double = 6.5,
        externalLockWaitSec: Double = 6.0,
        spawnWaitSec: Double = 8.0,
        restartWaitSec: Double = 8.0
    ) {
        self.backend = backend
        self.pollIntervalMs = pollIntervalMs
        self.launchAgentWaitSec = launchAgentWaitSec
        self.externalLockWaitSec = externalLockWaitSec
        self.spawnWaitSec = spawnWaitSec
        self.restartWaitSec = restartWaitSec
    }

    /// Coalesced entry point: concurrent callers share a single in-flight startup/restart task.
    public func ensureDaemonRunning() async -> Bool {
        if let existing = inFlightTask {
            return await existing.value
        }
        let task = Task { @MainActor [weak self] () -> Bool in
            guard let self else { return false }
            return await self.performEnsureDaemonRunning()
        }
        inFlightTask = task
        let result = await task.value
        if inFlightTask == task {
            inFlightTask = nil
        }
        return result
    }

    public func restartDaemon() async -> Bool {
        // Wait for any prior startup/restart task to finish before starting a new serialized restart.
        while let existing = inFlightTask {
            _ = await existing.value
        }

        let task = Task { @MainActor [weak self] () -> Bool in
            guard let self else { return false }
            return await self.performRestartDaemon()
        }
        inFlightTask = task
        let result = await task.value
        if inFlightTask == task {
            inFlightTask = nil
        }
        return result
    }

    private func performRestartDaemon() async -> Bool {
        if ownsDaemonProcess && backend.hasRunningOwnedChild() {
            ownsDaemonProcess = false
            await backend.terminateOwnedChildAndWait(timeoutSec: 5.0)
            await waitForLockRelease(timeoutSec: 1.5)
            return await performEnsureDaemonRunning()
        }

        // Stale ownership flag after child exited unexpectedly -> clear and proceed normally.
        if ownsDaemonProcess && !backend.hasRunningOwnedChild() {
            ownsDaemonProcess = false
        }

        if await backend.isLaunchAgentLoaded(), let helper = backend.resolveHelperBinary() {
            _ = backend.syncStableBinaryIfNeeded(from: helper)
            if await backend.restartLaunchAgent(helper: helper) {
                return await waitForHealthy(timeoutSec: restartWaitSec)
            }
        }

        if await backend.checkHealth() {
            return true
        }
        return await performEnsureDaemonRunning()
    }

    /// Synchronous shutdown hook for `applicationWillTerminate` — gracefully signals the owned
    /// child daemon and waits briefly for SQLite WAL checkpoint & Relay WS Close frame.
    public func stopIfOwnedSynchronously(timeoutSec: Double = 1.5) {
        inFlightTask?.cancel()
        inFlightTask = nil
        guard ownsDaemonProcess || backend.hasRunningOwnedChild() else { return }
        backend.terminateOwnedChildSynchronously(timeoutSec: timeoutSec)
        ownsDaemonProcess = false
    }

    private func performEnsureDaemonRunning() async -> Bool {
        // Reconcile stale ownership if child died out-of-band.
        if ownsDaemonProcess && !backend.hasRunningOwnedChild() {
            ownsDaemonProcess = false
        }

        let helper = backend.resolveHelperBinary()
        let didUpdateBinary = helper.map { backend.syncStableBinaryIfNeeded(from: $0) } ?? false

        if await backend.checkHealth() {
            // If an app upgrade just replaced ~/.herdall/bin/herdall while an older LaunchAgent
            // daemon is running, seamlessly restart LaunchAgent once so the daemon upgrades too.
            if didUpdateBinary, !ownsDaemonProcess, let helper, await backend.isLaunchAgentLoaded() {
                if await backend.restartLaunchAgent(helper: helper) {
                    return await waitForHealthy(timeoutSec: restartWaitSec)
                }
            }
            return true
        }

        // Owned child is already booting: wait for it instead of double-spawning.
        if ownsDaemonProcess && backend.hasRunningOwnedChild() {
            return await waitForHealthy(timeoutSec: 5.0)
        }

        // LaunchAgent (`dev.herdall.daemon`) is loaded -> NEVER spawn a competing child daemon!
        // Wait past launchd's 5s ThrottleInterval first; kickstart/restart only if still down.
        if await backend.isLaunchAgentLoaded() {
            if await waitForHealthy(timeoutSec: launchAgentWaitSec) {
                return true
            }
            if let helper, await backend.restartLaunchAgent(helper: helper) {
                return await waitForHealthy(timeoutSec: restartWaitSec)
            }
            return await backend.checkHealth()
        }

        // Another external daemon (manual CLI or booting LaunchAgent) already holds `daemon.lock`.
        // Wait for it to finish binding loopback HTTP rather than racing on `daemon.lock`.
        if backend.isDaemonLockHeld() {
            if await waitForHealthy(timeoutSec: externalLockWaitSec) {
                return true
            }
            // Re-check lock after waiting; only spawn if the lock holder genuinely exited.
            if backend.isDaemonLockHeld() {
                return false
            }
        }

        guard let helper else {
            return false
        }

        let spawned = backend.spawnOwnedChild(binary: helper) { [weak self] in
            Task { @MainActor [weak self] in
                guard let self else { return }
                if !self.backend.hasRunningOwnedChild() {
                    self.ownsDaemonProcess = false
                }
            }
        }
        guard spawned else {
            ownsDaemonProcess = false
            return false
        }
        ownsDaemonProcess = true

        let ready = await waitForHealthy(timeoutSec: spawnWaitSec)
        if !backend.hasRunningOwnedChild() {
            ownsDaemonProcess = false
        }
        return ready
    }

    private func waitForHealthy(timeoutSec: Double) async -> Bool {
        let deadline = Date().addingTimeInterval(max(0, timeoutSec))
        while true {
            if Task.isCancelled { return false }
            if await backend.checkHealth() {
                return true
            }
            if Date() >= deadline {
                return false
            }
            await backend.sleep(milliseconds: pollIntervalMs)
        }
    }

    private func waitForLockRelease(timeoutSec: Double) async {
        let deadline = Date().addingTimeInterval(max(0, timeoutSec))
        while backend.isDaemonLockHeld() && Date() < deadline {
            if Task.isCancelled { return }
            await backend.sleep(milliseconds: 50)
        }
    }
}

@_silgen_name("flock")
private func posixFlock(_ fd: Int32, _ operation: Int32) -> Int32

/// Low-level POSIX & CryptoKit helpers for single-instance lock probing and atomic binary sync.
public enum DaemonFilesystemHelpers {
    /// Non-blocking `flock(LOCK_EX | LOCK_NB)` probe on `lockURL`.
    /// Never creates a missing lock file; returns `true` iff another process currently holds the lock.
    public static func isDaemonLockHeld(at lockURL: URL) -> Bool {
        let fd = Darwin.open(lockURL.path, O_RDONLY | O_NONBLOCK)
        if fd < 0 {
            return false
        }
        defer { Darwin.close(fd) }
        if posixFlock(fd, LOCK_EX | LOCK_NB) == 0 {
            _ = posixFlock(fd, LOCK_UN)
            return false
        }
        return errno == EWOULDBLOCK || errno == EAGAIN
    }

    /// Computes SHA-256 digest of a file in streaming chunks.
    public static func sha256Hex(of fileURL: URL) -> String? {
        guard let handle = try? FileHandle(forReadingFrom: fileURL) else { return nil }
        defer { try? handle.close() }
        var hasher = SHA256()
        while autoreleasepool(invoking: {
            let chunk = (try? handle.read(upToCount: 64 * 1024)) ?? Data()
            if chunk.isEmpty { return false }
            hasher.update(data: chunk)
            return true
        }) {}
        let digest = hasher.finalize()
        return digest.map { String(format: "%02x", $0) }.joined()
    }

    /// Atomically copies `source` into `<herdallRoot>/bin/herdall` (mode `0700`) whenever the
    /// target is missing or has a different SHA-256 digest. Returns `true` if the binary was replaced.
    @discardableResult
    public static func syncStableBinaryIfNeeded(from source: URL, herdallRoot: URL) -> Bool {
        let fm = FileManager.default
        let binDir = herdallRoot.appendingPathComponent("bin")
        let target = binDir.appendingPathComponent("herdall")
        guard source.standardizedFileURL != target.standardizedFileURL else { return false }
        guard fm.isExecutableFile(atPath: source.path) else { return false }

        if fm.isExecutableFile(atPath: target.path),
           let srcHash = sha256Hex(of: source),
           let dstHash = sha256Hex(of: target),
           srcHash == dstHash {
            return false
        }

        do {
            try fm.createDirectory(
                at: binDir,
                withIntermediateDirectories: true,
                attributes: [.posixPermissions: 0o700]
            )
            let tmp = binDir.appendingPathComponent(".herdall.tmp.\(UUID().uuidString.prefix(8))")
            defer {
                if fm.fileExists(atPath: tmp.path) {
                    try? fm.removeItem(at: tmp)
                }
            }
            try fm.copyItem(at: source, to: tmp)
            try fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: tmp.path)
            _ = try fm.replaceItemAt(target, withItemAt: tmp)
            return true
        } catch {
            return false
        }
    }
}
