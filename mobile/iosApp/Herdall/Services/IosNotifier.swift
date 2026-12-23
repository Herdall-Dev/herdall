import Foundation
import HerdallShared
import UserNotifications

/// Posts deduplicated local alerts when an unmuted coding agent enters `waiting_input` or `error`,
/// seeds silently on first snapshot to avoid cold-launch alert storms, and clears delivered
/// notifications once resolved, muted, or unpaired.
@MainActor
final class IosNotifier {
    static let categoryAttention = "HERDALL_ATTENTION"
    /// An alert without a request, or one this phone may only watch: there is nothing to hand back.
    static let categorySession = "HERDALL_SESSION"
    static let actionDefer = "HERDALL_DEFER"
    static let actionMute = "HERDALL_MUTE"

    private var didRequestAuth = false
    private var seeded = false
    private var notifiedTransitions: [String: Int64] = [:]
    private var deliveredIdentifiers: Set<String> = []

    func requestAuthorizationIfNeeded() {
        guard !didRequestAuth else { return }
        didRequestAuth = true
        // SECURITY: only "Answer on computer" and Mute. Never Allow, Deny or More time.
        // Titles are registered once, so they cannot name the computer.
        let deferAction = UNNotificationAction(
            identifier: Self.actionDefer,
            title: L10n.requestAnswerOnShort,
            options: []
        )
        let muteAction = UNNotificationAction(
            identifier: Self.actionMute,
            title: L10n.menuMute,
            options: []
        )
        let category = UNNotificationCategory(
            identifier: Self.categoryAttention,
            actions: [deferAction, muteAction],
            intentIdentifiers: [],
            options: []
        )
        let sessionCategory = UNNotificationCategory(
            identifier: Self.categorySession, actions: [muteAction], intentIdentifiers: [], options: []
        )
        let center = UNUserNotificationCenter.current()
        center.setNotificationCategories([category, sessionCategory])
        center.requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in }
    }

    func syncAttentionAlerts(
        _ items: [AttentionItem],
        sessions: [String: SessionSnapshot] = [:],
        hostId: String? = nil,
        hostName: String? = nil,
        showHostName: Bool = false,
        canAnswer: Bool = false
    ) {
        let scope = hostId?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty == false
            ? (hostId ?? "default")
            : "default"
        let activeKeys = Set(items.map { "\(scope):\($0.sessionKey)" })
        let unmutedIds = Set(items.filter { !$0.muted }.map { notificationId(for: $0.sessionKey, scope: scope) })

        let scopePrefix = "herdall.attention.\(scope)."
        let staleIds = deliveredIdentifiers.filter { $0.hasPrefix(scopePrefix) && !unmutedIds.contains($0) }
        if !staleIds.isEmpty {
            UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: Array(staleIds))
            deliveredIdentifiers.subtract(staleIds)
        }

        notifiedTransitions = notifiedTransitions.filter {
            !$0.key.hasPrefix("\(scope):") || activeKeys.contains($0.key)
        }

        if !seeded {
            seeded = true
            for item in items {
                notifiedTransitions["\(scope):\(item.sessionKey)"] = item.sinceMs
            }
            return
        }

        for item in items {
            if item.muted { continue }
            let transitionKey = "\(scope):\(item.sessionKey)"
            if notifiedTransitions[transitionKey] == item.sinceMs { continue }
            notifiedTransitions[transitionKey] = item.sinceMs

            let session = sessions[item.sessionKey]
            let content = UNMutableNotificationContent()
            // The task and the sentence from the list. The place only matters with several computers.
            content.title = session?.displayTitle ?? item.projectName
            content.body = session?.inboxLine ?? item.detail ?? item.headline
            if showHostName, let hostName, !hostName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                content.subtitle = hostName
            }
            content.sound = .default
            content.interruptionLevel = .active
            var info: [String: Any] = ["session_key": item.sessionKey]
            if let hostId, !hostId.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                info["room_id"] = hostId
            }
            content.categoryIdentifier = Self.categorySession
            if let gate = session?.waiting?.gate {
                if canAnswer, gate.remoteAllowed { content.categoryIdentifier = Self.categoryAttention }
                info["gate_id"] = gate.gateId
                info["payload_digest"] = gate.payloadDigest
            }
            content.userInfo = info
            let sinceMs = item.sinceMs
            let identifier = notificationId(for: item.sessionKey, scope: scope)
            let request = UNNotificationRequest(identifier: identifier, content: content, trigger: nil)
            UNUserNotificationCenter.current().add(request) { [weak self] error in
                guard error == nil else { return }
                Task { @MainActor [weak self] in
                    guard let self else { return }
                    if self.notifiedTransitions[transitionKey] == sinceMs {
                        self.deliveredIdentifiers.insert(identifier)
                    } else {
                        UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: [identifier])
                    }
                }
            }
        }
    }

    func reset() {
        if !deliveredIdentifiers.isEmpty {
            UNUserNotificationCenter.current().removeDeliveredNotifications(
                withIdentifiers: Array(deliveredIdentifiers)
            )
        }
        deliveredIdentifiers.removeAll()
        notifiedTransitions.removeAll()
        seeded = false
    }

    private func notificationId(for sessionKey: String, scope: String = "default") -> String {
        "herdall.attention.\(scope).\(sessionKey)"
    }
}
