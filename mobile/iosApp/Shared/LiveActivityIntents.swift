import AppIntents
import Foundation
#if HERDALL_MAIN_APP
import HerdallShared
#endif

// SECURITY: the only two things a Live Activity can do. Never add Allow, Deny or More time here.
//
// Compiled into the app, which runs `perform()`, and into the widget extension, which only needs the
// types for `Button(intent:)` and never links `HerdallShared`.

/// No more alerts for this session.
struct MuteSessionLiveIntent: LiveActivityIntent {
    static var title: LocalizedStringResource = "Mute"
    static var description = IntentDescription("No more alerts for this session.")
    static var openAppWhenRun: Bool = false
    static var isDiscoverable: Bool = false

    @Parameter(title: "Session")
    var sessionKey: String

    @Parameter(title: "Computer")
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

/// Hands the open request back to the computer. It allows nothing.
struct DeferGateLiveIntent: LiveActivityIntent {
    static var title: LocalizedStringResource = "Answer on computer"
    static var description = IntentDescription("Hands the request back to the computer.")
    static var openAppWhenRun: Bool = false
    static var isDiscoverable: Bool = false

    @Parameter(title: "Request")
    var gateId: String

    @Parameter(title: "Digest")
    var payloadDigest: String

    @Parameter(title: "Computer")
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
