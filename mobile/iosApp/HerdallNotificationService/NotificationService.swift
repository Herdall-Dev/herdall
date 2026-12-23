import Foundation
import UserNotifications

/// Brings an alert from the computer into the same form as the app's own alerts: the task as the title
/// and what the agent wants as the text.
final class NotificationService: UNNotificationServiceExtension {
    private let lock = NSLock()
    private var contentHandler: ((UNNotificationContent) -> Void)?
    private var bestAttemptContent: UNMutableNotificationContent?
    private var delivered = false

    override func didReceive(
        _ request: UNNotificationRequest,
        withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void
    ) {
        guard let mutableContent = request.content.mutableCopy() as? UNMutableNotificationContent else {
            contentHandler(request.content)
            return
        }

        lock.lock()
        self.contentHandler = contentHandler
        self.bestAttemptContent = mutableContent
        self.delivered = false
        lock.unlock()

        if let alert = LimitAlert(id: request.identifier) {
            replaceEarlier(alert, id: request.identifier, content: mutableContent)
            return
        }

        // Only session alerts. A private alert carries no session and stays as it is.
        if mutableContent.userInfo["session_key"] is String {
            // The daemon sends "<task> \u{00B7} <kind>" with the agent below it.
            var kind: String?
            if let end = mutableContent.title.range(of: " \u{00B7} ", options: .backwards) {
                kind = String(mutableContent.title[end.upperBound...])
                mutableContent.title = String(mutableContent.title[..<end.lowerBound])
            }
            if mutableContent.subtitle == mutableContent.userInfo["harness_name"] as? String {
                mutableContent.subtitle = ""
            }
            // Without a request there is nothing to hand back: only Mute (`IosNotifier.categorySession`).
            // The relay drops that category, so for a phone that may only watch none arrives.
            let category = mutableContent.categoryIdentifier
            let mayNeedMute = category == "HERDALL_ATTENTION"
                || (category.isEmpty && Self.needsAttention(kind: kind, level: mutableContent.interruptionLevel))
            if mayNeedMute, !(mutableContent.userInfo["gate_id"] is String) {
                mutableContent.categoryIdentifier = "HERDALL_SESSION"
            }
        }

        deliverOnce()
    }

    /// Finished work has no actions. Only its kind and its level tell it from an alert that needs you, and
    /// a long title can lose the kind.
    private static func needsAttention(kind: String?, level: UNNotificationInterruptionLevel) -> Bool {
        if level == .timeSensitive { return true }
        guard let kind else { return false }
        return !["Done", "Completed"].contains { kind == $0 || kind.hasPrefix("\($0) (") }
    }

    /// The first alert of a limit rings. The same one from another computer takes its place quietly.
    private func replaceEarlier(_ alert: LimitAlert, id: String, content: UNMutableNotificationContent) {
        let now = Date()
        let folder = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: "group.dev.herdall.ios")
        let earlier = LimitAlertMemory.earlier(alert, now: now, in: folder)
        if earlier != nil {
            content.sound = nil
            content.interruptionLevel = .passive
        }
        Task {
            let center = UNUserNotificationCenter.current()
            // One that rang a moment ago may still be on its way into the list.
            for _ in 0..<8 {
                let delivered = await center.deliveredNotifications()
                let old = delivered.filter { shown in
                    guard shown.request.identifier != id, let other = LimitAlert(id: shown.request.identifier)
                    else { return false }
                    return alert.replaces(other, deliveredAt: shown.date, now: now)
                }
                if !old.isEmpty {
                    center.removeDeliveredNotifications(withIdentifiers: old.map(\.request.identifier))
                    // Nothing says when it is gone; the next answer comes after it.
                    _ = await center.deliveredNotifications()
                    break
                }
                // Under the same id the system replaces it itself.
                guard let earlier, now.timeIntervalSince(earlier.rangAt) < 3,
                      !delivered.contains(where: { $0.request.identifier == id })
                else { break }
                try? await Task.sleep(for: .milliseconds(300))
            }
            deliverOnce()
        }
    }

    override func serviceExtensionTimeWillExpire() {
        deliverOnce()
    }

    private func deliverOnce() {
        lock.lock()
        guard !delivered,
              let handler = contentHandler,
              let content = bestAttemptContent
        else {
            lock.unlock()
            return
        }
        delivered = true
        contentHandler = nil
        bestAttemptContent = nil
        lock.unlock()

        handler(content)
    }
}
