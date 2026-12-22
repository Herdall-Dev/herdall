import Foundation
import HerdallMacCore
import IOKit.ps
import IOKit.pwr_mgt

/// Agent-aware macOS idle-sleep guard powered natively by `IOKit.pwr_mgt`
/// (`kIOPMAssertionTypePreventUserIdleSystemSleep`). Never spawns external `caffeinate` processes.
/// Opt-in (default OFF) with hard safety guardrails: AC-only option, battery floor, and max duration cap.
@MainActor
final class SmartAwakeGuard {
    struct Policy: Equatable {
        var enabled: Bool = false
        var onlyOnACPower: Bool = true
        var minBatteryPercent: Int = 20
        var maxDurationMinutes: Int = 120
    }

    private var assertionID: IOPMAssertionID = 0
    private var assertionAcquiredAt: Date?
    private var capExhaustedForActiveBurst: Bool = false

    private(set) var isAssertionActive: Bool = false
    private(set) var lastPowerState: HostPowerState = HostPowerState(
        onAc: true,
        batteryPct: nil,
        awakeGuardActive: false,
        updatedAtMs: 0
    )

    /// Reads current macOS AC/battery status via `IOPSCopyPowerSourcesInfo`.
    static func readSystemPower() -> (onAc: Bool, batteryPct: Int?) {
        guard let blob = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(),
              let list = IOPSCopyPowerSourcesList(blob)?.takeRetainedValue() as? [CFTypeRef],
              !list.isEmpty
        else {
            // Desktop Macs (Mac Studio, Mac mini, iMac) have no battery source -> always on AC.
            return (true, nil)
        }

        let providingSource = IOPSGetProvidingPowerSourceType(blob)?.takeRetainedValue() as? String
        let onAc = (providingSource == kIOPSACPowerValue) || (providingSource == nil)

        var batteryPct: Int? = nil
        for ps in list {
            guard let desc = IOPSGetPowerSourceDescription(blob, ps)?.takeUnretainedValue() as? [String: Any] else {
                continue
            }
            if let cur = desc[kIOPSCurrentCapacityKey] as? Int,
               let maxCap = desc[kIOPSMaxCapacityKey] as? Int,
               maxCap > 0
            {
                batteryPct = Swift.max(0, Swift.min(100, Int((Double(cur) / Double(maxCap) * 100.0).rounded())))
                break
            }
        }
        return (onAc, batteryPct)
    }

    /// Evaluates whether the idle-sleep assertion should currently be held given active agent count
    /// and user guardrails, acquires or releases natively via IOKit, and returns the latest `HostPowerState`.
    @discardableResult
    func reconcile(activeRunCount: Int, policy: Policy, now: Date = Date()) -> HostPowerState {
        let (onAc, batteryPct) = Self.readSystemPower()

        // Only clear burst cap lockout once all runs go idle or the user disables & re-enables the guard.
        if activeRunCount <= 0 || !policy.enabled {
            capExhaustedForActiveBurst = false
        }

        let exceedsCap: Bool = {
            guard let acquired = assertionAcquiredAt else { return false }
            let capSec = TimeInterval(max(15, policy.maxDurationMinutes) * 60)
            return now.timeIntervalSince(acquired) >= capSec
        }()
        if exceedsCap {
            capExhaustedForActiveBurst = true
        }

        let powerAllowed: Bool = {
            if onAc { return true }
            if policy.onlyOnACPower { return false }
            if let pct = batteryPct, pct < policy.minBatteryPercent { return false }
            return true
        }()

        let shouldHold = policy.enabled
            && activeRunCount > 0
            && powerAllowed
            && !exceedsCap
            && !capExhaustedForActiveBurst

        if shouldHold && !isAssertionActive {
            acquireAssertion(now: now)
        } else if !shouldHold && isAssertionActive {
            releaseAssertion()
        }

        let state = HostPowerState(
            onAc: onAc,
            batteryPct: batteryPct,
            awakeGuardActive: isAssertionActive,
            updatedAtMs: Int64(now.timeIntervalSince1970 * 1000)
        )
        lastPowerState = state
        return state
    }

    func releaseIfHeld() {
        capExhaustedForActiveBurst = false
        if isAssertionActive {
            releaseAssertion()
        }
        let (onAc, batteryPct) = Self.readSystemPower()
        lastPowerState = HostPowerState(
            onAc: onAc,
            batteryPct: batteryPct,
            awakeGuardActive: false,
            updatedAtMs: Int64(Date().timeIntervalSince1970 * 1000)
        )
    }

    private func acquireAssertion(now: Date) {
        var id: IOPMAssertionID = 0
        let reason = "Herdall Smart Awake Guard: coding agent active" as CFString
        let status = IOPMAssertionCreateWithName(
            kIOPMAssertionTypePreventUserIdleSystemSleep as CFString,
            IOPMAssertionLevel(kIOPMAssertionLevelOn),
            reason,
            &id
        )
        if status == kIOReturnSuccess {
            assertionID = id
            assertionAcquiredAt = now
            isAssertionActive = true
        }
    }

    private func releaseAssertion() {
        guard isAssertionActive else { return }
        IOPMAssertionRelease(assertionID)
        assertionID = 0
        assertionAcquiredAt = nil
        isAssertionActive = false
    }

    deinit {
        if isAssertionActive {
            IOPMAssertionRelease(assertionID)
        }
    }
}
