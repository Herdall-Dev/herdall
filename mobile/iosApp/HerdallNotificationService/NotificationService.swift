import Foundation
import UniformTypeIdentifiers
import UserNotifications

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

        let userInfo = mutableContent.userInfo
        if let agentRaw = userInfo["agent"] as? String {
            let surfaceRaw = userInfo["surface"] as? String
            let harnessName = userInfo["harness_name"] as? String
            if let glyph = AgentBrandGlyph.resolve(
                agentRaw: agentRaw,
                surfaceRaw: surfaceRaw,
                harnessName: harnessName
            ),
            let pngData = glyph.renderBadgePng(size: 128) {
                let tempURL = FileManager.default.temporaryDirectory
                    .appendingPathComponent("herdall-nse-\(UUID().uuidString).png")
                do {
                    try pngData.write(to: tempURL, options: .atomic)
                    let attachment = try UNNotificationAttachment(
                        identifier: "agent-badge",
                        url: tempURL,
                        options: [UNNotificationAttachmentOptionsTypeHintKey: UTType.png.identifier]
                    )
                    lock.lock()
                    if !delivered {
                        mutableContent.attachments.append(attachment)
                    }
                    lock.unlock()
                } catch {
                    try? FileManager.default.removeItem(at: tempURL)
                }
            }
        }

        deliverOnce()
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
