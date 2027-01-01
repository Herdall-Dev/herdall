import HerdallShared
import SwiftUI
import UIKit
import UserNotifications

extension Notification.Name {
    static let herdallDidRegisterApnsToken = Notification.Name("herdall.didRegisterApnsToken")
    static let herdallDidTapNotificationSession = Notification.Name("herdall.didTapNotificationSession")
}

final class HerdallAppDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    /// The daemon's collapse id for low-limit alerts, which APNs hands over as the identifier.
    private static let limitAlertPrefix = "herdall.quota."

    @MainActor static var backgroundActionHandler: ((_ action: String, _ sessionKey: String?, _ gateId: String?, _ payloadDigest: String?, _ hostId: String?) async -> Bool)?

    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil
    ) -> Bool {
        CrashReports.shared.start()
        UNUserNotificationCenter.current().delegate = self
        return true
    }

    func application(
        _ application: UIApplication,
        didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data
    ) {
        let hex = deviceToken.map { String(format: "%02x", $0) }.joined()
        NotificationCenter.default.post(
            name: .herdallDidRegisterApnsToken,
            object: nil,
            userInfo: ["token": hex]
        )
    }

    func application(
        _ application: UIApplication,
        didFailToRegisterForRemoteNotificationsWithError error: Error
    ) {
        // Non-fatal: expected on iOS Simulator or when push notifications are disabled.
    }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        // Suppress duplicate remote banners while Herdall Mission Control is already active on screen.
        if UIApplication.shared.applicationState == .active {
            completionHandler([])
        } else if notification.request.content.interruptionLevel == .passive {
            // The same limit from a second computer: it only takes the place of the first one.
            completionHandler([.list])
        } else {
            completionHandler([.banner, .sound])
        }
    }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        let userInfo = response.notification.request.content.userInfo
        // Strictly extract only a session key + optional host/room id (NEVER pass notification deep_link into herdall://pair?)
        let directKey = (userInfo["session_key"] as? String)?
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let parsedTarget: SessionDeepLinkTarget? = (userInfo["deep_link"] as? String).flatMap {
            LiveSurfaceProjector.shared.parseSessionDeepLink(rawUri: $0)
        }
        let sessionKey = (directKey?.isEmpty == false ? directKey : nil) ?? parsedTarget?.sessionKey
        let directRoomId = (userInfo["room_id"] as? String)?
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let roomId = (directRoomId?.isEmpty == false ? directRoomId : nil) ?? parsedTarget?.hostId
        let actionId = response.actionIdentifier
        if actionId == IosNotifier.actionMute || actionId == IosNotifier.actionDefer {
            let gid = (userInfo["gate_id"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
            let dig = (userInfo["payload_digest"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
            // Keep iOS background execution alive until LAN / one-shot E2EE Relay RPC finishes!
            Task { @MainActor in
                defer { completionHandler() }
                if let handler = Self.backgroundActionHandler {
                    _ = await handler(actionId, sessionKey, gid, dig, roomId)
                } else {
                    // Cold background wake before SwiftUI creates HerdallAppModel: run a one-shot controller.
                    let ctrl = IosHerdallFactory.shared.createController(crypto: IosPlatformCrypto())
                    defer { ctrl.destroy() }
                    if actionId == IosNotifier.actionMute, let sk = sessionKey, !sk.isEmpty {
                        _ = try? await ctrl.muteSessionBackground(sessionKey: sk, muted: true, hostId: roomId)
                    } else if actionId == IosNotifier.actionDefer,
                              let gid, !gid.isEmpty,
                              let dig, !dig.isEmpty
                    {
                        _ = try? await ctrl.deferGateBackground(gateId: gid, payloadDigest: dig, hostId: roomId)
                    }
                }
            }
            return
        }
        if response.notification.request.identifier.hasPrefix(Self.limitAlertPrefix) {
            // A low-limit alert belongs to an account, not to a session. Its identifier is all it says.
            NotificationCenter.default.post(
                name: .herdallDidTapNotificationSession,
                object: nil,
                userInfo: ["limit_alert": response.notification.request.identifier]
            )
        } else if let sessionKey, !sessionKey.isEmpty {
            var payload: [String: Any] = ["session_key": sessionKey]
            if let roomId, !roomId.isEmpty {
                payload["room_id"] = roomId
            }
            let directGateId = (userInfo["gate_id"] as? String)?
                .trimmingCharacters(in: .whitespacesAndNewlines)
            if let gateId = (directGateId?.isEmpty == false ? directGateId : nil) ?? parsedTarget?.gateId,
               !gateId.isEmpty
            {
                payload["gate_id"] = gateId
            }
            NotificationCenter.default.post(
                name: .herdallDidTapNotificationSession,
                object: nil,
                userInfo: payload
            )
        }
        completionHandler()
    }
}

@main
struct HerdallApp: App {
    @UIApplicationDelegateAdaptor(HerdallAppDelegate.self) private var appDelegate
    @State private var model = HerdallAppModel()
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(model)
                .onOpenURL { url in
                    model.handleDeepLink(url)
                }
                .onChange(of: scenePhase) { _, nextPhase in
                    model.onScenePhaseChanged(nextPhase)
                }
        }
    }
}
