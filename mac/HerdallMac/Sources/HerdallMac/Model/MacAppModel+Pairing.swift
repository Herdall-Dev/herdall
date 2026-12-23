import Foundation
import HerdallMacCore

// Pairing a phone: one single-use code, confirmed by polling the daemon.
extension MacAppModel {
    func startPairingSession() {
        pairingPollTask?.cancel()
        pairingBusy = true
        pairingError = nil
        newlyPairedDevice = nil

        Task {
            defer { pairingBusy = false }
            do {
                // A phone needs one way to reach this Mac before it can scan anything.
                if setupStatus?.bridge.listening != true && relayStatus?.enabled != true {
                    let res = try await client.updateBridgeConfig(enabled: true, advertiseMdns: true)
                    if res.restartRequired {
                        _ = await daemon.restartDaemon()
                        startStreamLoop()
                    }
                    await refreshSetupAndDevices()
                }
                let started = try await client.startPairing()
                activePairing = started
                beginPairingStatusPolling()
            } catch {
                pairingError = explain(error)
            }
        }
    }

    func stopPairingPolling() {
        pairingPollTask?.cancel()
        pairingPollTask = nil
    }

    private func beginPairingStatusPolling() {
        pairingPollTask?.cancel()
        pairingPollTask = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                guard let self, !Task.isCancelled else { break }
                if let st = try? await self.client.fetchPairingStatus() {
                    if let paired = st.lastPaired {
                        self.newlyPairedDevice = paired
                        self.activePairing = nil
                        await self.refreshSetupAndDevices()
                        break
                    }
                    if !st.pending {
                        // Code expired
                        break
                    }
                }
            }
        }
    }

    func copyPairingUri() {
        guard let uri = activePairing?.pairingUri else { return }
        copyToPasteboard(uri)
    }

    func finishPairing() {
        stopPairingPolling()
        activePairing = nil
        newlyPairedDevice = nil
        pairingError = nil
    }
}
