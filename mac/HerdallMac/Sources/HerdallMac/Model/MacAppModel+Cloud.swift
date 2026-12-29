import Foundation
import HerdallMacCore

// Cloud sessions: on or off, where they appear, and what the cloud environment needs. The herdall
// command does the work, see `CloudSettings.swift`.
extension MacAppModel {
    func refreshCloud() async {
        do {
            cloud = try await cloudStatus("status")
            cloudMessage = nil
        } catch {
            cloudMessage = explain(error)
        }
    }

    /// True once they are on.
    func turnOnCloud() async -> Bool {
        await changeCloud { cloud = try await cloudStatus("on") }
        return cloud?.isOn == true
    }

    /// True when the phone now needs the link.
    func setCloudPlace(_ place: CloudPlace) async -> Bool {
        let hadPhone = cloud?.phoneLink != nil
        await changeCloud {
            cloud = try await cloudStatus("show", place.rawValue)
            if hadPhone, cloud?.phoneLink == nil {
                cloudMessage = "A phone that scanned the code keeps showing them until you remove Cloud there."
            }
        }
        return !hadPhone && cloud?.phoneLink != nil
    }

    func turnOffCloud() async {
        await changeCloud {
            _ = try await daemon.runHelper(["cloud", "off"])
            cloud = try await cloudStatus("status")
        }
    }

    private func changeCloud(_ work: () async throws -> Void) async {
        setupBusy = true
        cloudMessage = nil
        defer { setupBusy = false }
        do {
            try await work()
        } catch {
            let problem = explain(error)
            // It may have changed all the same, or on another device.
            await refreshCloud()
            cloudMessage = problem
        }
    }

    private func cloudStatus(_ arguments: String...) async throws -> CloudStatus {
        try JSONDecoder().decode(CloudStatus.self, from: await daemon.runHelper(["cloud"] + arguments + ["--json"]))
    }
}
