import Darwin
import Foundation
import XCTest
@testable import HerdallMacCore

@_silgen_name("flock")
private func testPosixFlock(_ fd: Int32, _ operation: Int32) -> Int32

private final class FakeDaemonBackend: DaemonLifecycleBackend {
    var healthyChecksBeforeReady: Int = 0
    var healthy: Bool = false
    var launchAgentLoaded: Bool = false
    var lockHeld: Bool = false
    var ownedChildRunning: Bool = false
    var helperURL: URL? = URL(fileURLWithPath: "/tmp/herdall-helper")
    var syncReturnsUpdated: Bool = false
    var restartLaunchAgentSucceeds: Bool = true

    var spawnCount: Int = 0
    var restartLaunchAgentCount: Int = 0
    var terminateAsyncCount: Int = 0
    var terminateSyncCount: Int = 0
    var syncCount: Int = 0
    var healthCheckDelayNs: UInt64 = 0
    var terminateDelayNs: UInt64 = 0
    var onExitCallback: (@Sendable () -> Void)?

    func checkHealth() async -> Bool {
        if healthCheckDelayNs > 0 {
            try? await Task.sleep(nanoseconds: healthCheckDelayNs)
        }
        if healthyChecksBeforeReady > 0 {
            healthyChecksBeforeReady -= 1
            if healthyChecksBeforeReady == 0 {
                healthy = true
            }
        }
        return healthy
    }

    func isLaunchAgentLoaded() async -> Bool {
        launchAgentLoaded
    }

    func isDaemonLockHeld() -> Bool {
        lockHeld
    }

    func hasRunningOwnedChild() -> Bool {
        ownedChildRunning
    }

    func resolveHelperBinary() -> URL? {
        helperURL
    }

    func syncStableBinaryIfNeeded(from helper: URL) -> Bool {
        syncCount += 1
        return syncReturnsUpdated
    }

    func spawnOwnedChild(binary: URL, onExit: @escaping @Sendable () -> Void) -> Bool {
        spawnCount += 1
        ownedChildRunning = true
        onExitCallback = onExit
        healthy = true
        return true
    }

    func terminateOwnedChildAndWait(timeoutSec: Double) async {
        terminateAsyncCount += 1
        ownedChildRunning = false
        healthy = false
        if terminateDelayNs > 0 {
            try? await Task.sleep(nanoseconds: terminateDelayNs)
        }
        lockHeld = false
    }

    func terminateOwnedChildSynchronously(timeoutSec: Double) {
        terminateSyncCount += 1
        ownedChildRunning = false
        healthy = false
        lockHeld = false
    }

    func restartLaunchAgent(helper: URL) async -> Bool {
        restartLaunchAgentCount += 1
        if restartLaunchAgentSucceeds {
            healthy = true
        }
        return restartLaunchAgentSucceeds
    }

    func sleep(milliseconds: UInt64) async {
        try? await Task.sleep(nanoseconds: 5_000_000)
    }
}

final class DaemonLifecycleTests: XCTestCase {
    @MainActor
    func testDoesNotSpawnCompetingChildWhenLaunchAgentIsLoaded() async {
        let backend = FakeDaemonBackend()
        backend.launchAgentLoaded = true
        backend.healthy = false
        backend.healthyChecksBeforeReady = 3 // becomes healthy while launchd finishes booting

        let coord = DaemonLifecycleCoordinator(
            backend: backend,
            pollIntervalMs: 5,
            launchAgentWaitSec: 1.0,
            externalLockWaitSec: 0.5,
            spawnWaitSec: 1.0,
            restartWaitSec: 1.0
        )

        let ok = await coord.ensureDaemonRunning()
        XCTAssertTrue(ok)
        XCTAssertEqual(backend.spawnCount, 0, "Must never spawn child daemon while LaunchAgent is loaded")
        XCTAssertEqual(backend.restartLaunchAgentCount, 0, "Should wait for booting LaunchAgent before restarting")
        XCTAssertFalse(coord.ownsDaemonProcess)
    }

    @MainActor
    func testRestartsStalledLaunchAgentWithoutSpawningChild() async {
        let backend = FakeDaemonBackend()
        backend.launchAgentLoaded = true
        backend.healthy = false

        let coord = DaemonLifecycleCoordinator(
            backend: backend,
            pollIntervalMs: 5,
            launchAgentWaitSec: 0.03,
            externalLockWaitSec: 0.03,
            spawnWaitSec: 0.2,
            restartWaitSec: 0.5
        )

        let ok = await coord.ensureDaemonRunning()
        XCTAssertTrue(ok)
        XCTAssertEqual(backend.spawnCount, 0)
        XCTAssertEqual(backend.restartLaunchAgentCount, 1)
        XCTAssertFalse(coord.ownsDaemonProcess)
    }

    @MainActor
    func testWaitsInsteadOfSpawningWhenExternalDaemonHoldsLock() async {
        let backend = FakeDaemonBackend()
        backend.launchAgentLoaded = false
        backend.lockHeld = true
        backend.healthy = false
        backend.healthyChecksBeforeReady = 3

        let coord = DaemonLifecycleCoordinator(
            backend: backend,
            pollIntervalMs: 5,
            launchAgentWaitSec: 0.2,
            externalLockWaitSec: 1.0,
            spawnWaitSec: 0.5,
            restartWaitSec: 0.5
        )

        let ok = await coord.ensureDaemonRunning()
        XCTAssertTrue(ok)
        XCTAssertEqual(backend.spawnCount, 0, "Must never race against an external daemon holding daemon.lock")
        XCTAssertFalse(coord.ownsDaemonProcess)
    }

    @MainActor
    func testCoalescesConcurrentEnsureDaemonRunningCallsToSingleSpawn() async {
        let backend = FakeDaemonBackend()
        backend.healthy = false
        backend.healthCheckDelayNs = 20_000_000 // 20ms suspend window

        let coord = DaemonLifecycleCoordinator(backend: backend, pollIntervalMs: 5)

        async let r1 = coord.ensureDaemonRunning()
        async let r2 = coord.ensureDaemonRunning()
        async let r3 = coord.ensureDaemonRunning()
        let results = await [r1, r2, r3]

        XCTAssertEqual(results, [true, true, true])
        XCTAssertEqual(backend.spawnCount, 1, "Concurrent callers must coalesce to a single spawn")
        XCTAssertTrue(coord.ownsDaemonProcess)
    }

    @MainActor
    func testRestartOwnedChildTerminatesCleanlyAndSyncShutdownReleasesOwnership() async {
        let backend = FakeDaemonBackend()
        let coord = DaemonLifecycleCoordinator(backend: backend, pollIntervalMs: 5)

        let started = await coord.ensureDaemonRunning()
        XCTAssertTrue(started)
        XCTAssertEqual(backend.spawnCount, 1)
        XCTAssertTrue(coord.ownsDaemonProcess)

        let restarted = await coord.restartDaemon()
        XCTAssertTrue(restarted)
        XCTAssertEqual(backend.terminateAsyncCount, 1)
        XCTAssertEqual(backend.spawnCount, 2)
        XCTAssertTrue(coord.ownsDaemonProcess)

        coord.stopIfOwnedSynchronously(timeoutSec: 0.5)
        XCTAssertEqual(backend.terminateSyncCount, 1)
        XCTAssertFalse(coord.ownsDaemonProcess)
    }

    @MainActor
    func testConcurrentEnsureCoalescesOntoInFlightRestartAndPreservesOwnership() async {
        let backend = FakeDaemonBackend()
        backend.terminateDelayNs = 30_000_000 // 30ms window while old child drains
        let coord = DaemonLifecycleCoordinator(backend: backend, pollIntervalMs: 5)

        let started = await coord.ensureDaemonRunning()
        XCTAssertTrue(started)
        XCTAssertEqual(backend.spawnCount, 1)
        XCTAssertTrue(coord.ownsDaemonProcess)

        // Start restart and immediately issue a concurrent ensureDaemonRunning (as SSE reconnect does).
        async let restartResult = coord.restartDaemon()
        try? await Task.sleep(nanoseconds: 5_000_000)
        async let ensureResult = coord.ensureDaemonRunning()

        let (rOk, eOk) = await (restartResult, ensureResult)
        XCTAssertTrue(rOk)
        XCTAssertTrue(eOk)
        XCTAssertEqual(backend.terminateAsyncCount, 1)
        XCTAssertEqual(backend.spawnCount, 2, "Concurrent ensure during restart must coalesce without double-spawning")
        XCTAssertTrue(coord.ownsDaemonProcess, "Ownership of the newly spawned replacement child must be preserved")
    }

    @MainActor
    func testUpgradesRunningLaunchAgentWhenBundledHelperBinaryChanges() async {
        let backend = FakeDaemonBackend()
        backend.healthy = true
        backend.launchAgentLoaded = true
        backend.syncReturnsUpdated = true

        let coord = DaemonLifecycleCoordinator(backend: backend, pollIntervalMs: 5)
        let ok = await coord.ensureDaemonRunning()
        XCTAssertTrue(ok)
        XCTAssertEqual(backend.syncCount, 1)
        XCTAssertEqual(backend.restartLaunchAgentCount, 1)
        XCTAssertEqual(backend.spawnCount, 0)
    }

    func testFilesystemLockProbeAndSha256BinarySync() throws {
        let tmp = FileManager.default.temporaryDirectory
            .appendingPathComponent("herdall-daemon-tests-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tmp) }

        // 1. Lock probe returns false when missing or unlocked, true when flock'd
        let lockFile = tmp.appendingPathComponent("daemon.lock")
        XCTAssertFalse(DaemonFilesystemHelpers.isDaemonLockHeld(at: lockFile))

        let fd = Darwin.open(lockFile.path, O_CREAT | O_RDWR, 0o600)
        XCTAssertGreaterThanOrEqual(fd, 0)
        defer { Darwin.close(fd) }
        XCTAssertEqual(testPosixFlock(fd, LOCK_EX | LOCK_NB), 0)
        XCTAssertTrue(DaemonFilesystemHelpers.isDaemonLockHeld(at: lockFile))

        XCTAssertEqual(testPosixFlock(fd, LOCK_UN), 0)
        XCTAssertFalse(DaemonFilesystemHelpers.isDaemonLockHeld(at: lockFile))

        // 2. SHA-256 binary sync copies only when content differs
        let src = tmp.appendingPathComponent("helper-bin")
        let root = tmp.appendingPathComponent("herdall-home")
        try Data("#!/bin/sh\necho v1\n".utf8).write(to: src)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: src.path)

        XCTAssertTrue(DaemonFilesystemHelpers.syncStableBinaryIfNeeded(from: src, herdallRoot: root))
        XCTAssertFalse(
            DaemonFilesystemHelpers.syncStableBinaryIfNeeded(from: src, herdallRoot: root),
            "Identical SHA-256 should be a no-op"
        )

        // Overwrite source with older mtime but DIFFERENT content -> SHA-256 still detects upgrade!
        try Data("#!/bin/sh\necho v2-upgraded\n".utf8).write(to: src)
        try FileManager.default.setAttributes(
            [.modificationDate: Date(timeIntervalSince1970: 1_000_000), .posixPermissions: 0o755],
            ofItemAtPath: src.path
        )
        XCTAssertTrue(
            DaemonFilesystemHelpers.syncStableBinaryIfNeeded(from: src, herdallRoot: root),
            "Changed SHA-256 must update even if source mtime is older"
        )
        let synced = try Data(contentsOf: root.appendingPathComponent("bin/herdall"))
        XCTAssertEqual(String(data: synced, encoding: .utf8), "#!/bin/sh\necho v2-upgraded\n")
    }
}
