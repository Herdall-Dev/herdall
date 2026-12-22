import AppIntents
import Foundation
#if HERDALL_MAIN_APP
import HerdallShared
#endif

/// Safe lock-screen & Dynamic Island triage intents ONLY (`Decide on computer` defer + `Mute`).
/// ARCHITECTURAL RED LINE: NEVER expose 1-tap `Allow` from Dynamic Island or Lock Screen!
///
/// Compiled into BOTH `Herdall` (executes `perform()` in-process) and `HerdallWidgetExtension`
/// (provides the `LiveActivityIntent` type for `Button(intent:)` without linking `HerdallShared`).
@available(iOS 17.0, *)
struct MuteSessionLiveIntent: LiveActivityIntent {
    static var title: LocalizedStringResource = "Mute Agent Session"
    static var description = IntentDescription("Mutes alerts for a coding agent session.")
    static var openAppWhenRun: Bool = false
    static var isDiscoverable: Bool = false

    @Parameter(title: "Session Key")
    var sessionKey: String

    @Parameter(title: "Host ID")
    var hostId: String?

    init() {
        self.sessionKey = ""
        self.hostId = nil
    }

    init(sessionKey: String, hostId: String? = nil) {
        self.sessionKey = sessionKey
        self.hostId = hostId
    }

    func perform() async throws -> some IntentResult {
        let key = sessionKey.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !key.isEmpty else { return .result() }
        #if HERDALL_MAIN_APP
        let handler = await MainActor.run { HerdallAppDelegate.backgroundActionHandler }
        if let handler {
            _ = await handler(IosNotifier.actionMute, key, nil, nil, hostId)
        } else {
            let ctrl = IosHerdallFactory.shared.createController(crypto: IosPlatformCrypto())
            defer { ctrl.destroy() }
            _ = try? await ctrl.muteSessionBackground(sessionKey: key, muted: true, hostId: hostId)
        }
        #endif
        return .result()
    }
}

/// Safe lock-screen & Dynamic Island `Decide on computer` (Defer Local) intent.
/// Returns the pending permission prompt to the host terminal without approving it remotely.
@available(iOS 17.0, *)
struct DeferGateLiveIntent: LiveActivityIntent {
    static var title: LocalizedStringResource = "Decide on Computer"
    static var description = IntentDescription("Defers a pending permission prompt to the host terminal.")
    static var openAppWhenRun: Bool = false
    static var isDiscoverable: Bool = false

    @Parameter(title: "Gate ID")
    var gateId: String

    @Parameter(title: "Payload Digest")
    var payloadDigest: String

    @Parameter(title: "Host ID")
    var hostId: String?

    init() {
        self.gateId = ""
        self.payloadDigest = ""
        self.hostId = nil
    }

    init(gateId: String, payloadDigest: String, hostId: String? = nil) {
        self.gateId = gateId
        self.payloadDigest = payloadDigest
        self.hostId = hostId
    }

    func perform() async throws -> some IntentResult {
        let gid = gateId.trimmingCharacters(in: .whitespacesAndNewlines)
        let dig = payloadDigest.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !gid.isEmpty, !dig.isEmpty else { return .result() }
        #if HERDALL_MAIN_APP
        let handler = await MainActor.run { HerdallAppDelegate.backgroundActionHandler }
        if let handler {
            _ = await handler(IosNotifier.actionDefer, nil, gid, dig, hostId)
        } else {
            let ctrl = IosHerdallFactory.shared.createController(crypto: IosPlatformCrypto())
            defer { ctrl.destroy() }
            _ = try? await ctrl.deferGateBackground(gateId: gid, payloadDigest: dig, hostId: hostId)
        }
        #endif
        return .result()
    }
}
