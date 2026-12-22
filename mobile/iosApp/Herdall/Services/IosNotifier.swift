import Foundation
import HerdallShared
import UniformTypeIdentifiers
import UserNotifications

/// Posts deduplicated local alerts when an unmuted coding agent enters `waiting_input` or `error`,
/// seeds silently on first snapshot to avoid cold-launch alert storms, and clears delivered
/// notifications once resolved, muted, or unpaired.
@MainActor
final class IosNotifier {
    static let categoryAttention = "HERDALL_ATTENTION"
    static let actionDefer = "HERDALL_DEFER"
    static let actionMute = "HERDALL_MUTE"

    private var didRequestAuth = false
    private var seeded = false
    private var notifiedTransitions: [String: Int64] = [:]
    private var deliveredIdentifiers: Set<String> = []
    private var badgePngCache: [AgentBrandGlyph: Data] = [:]

    func requestAuthorizationIfNeeded() {
        guard !didRequestAuth else { return }
        didRequestAuth = true
        // Safe lock-screen & Apple Watch triage ONLY: Decide on computer (Defer) + Mute. NEVER 1-tap Allow!
        // Titles are registered once, so they cannot name the host; the identifiers stay HERDALL_DEFER/MUTE.
        let deferAction = UNNotificationAction(
            identifier: Self.actionDefer,
            title: L10n.lockDecideOnComputer,
            options: []
        )
        let muteAction = UNNotificationAction(
            identifier: Self.actionMute,
            title: L10n.lockMute,
            options: []
        )
        let category = UNNotificationCategory(
            identifier: Self.categoryAttention,
            actions: [deferAction, muteAction],
            intentIdentifiers: [],
            options: []
        )
        let center = UNUserNotificationCenter.current()
        center.setNotificationCategories([category])
        center.requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in }
    }

    func syncAttentionAlerts(
        _ items: [AttentionItem],
        sessions: [String: SessionSnapshot] = [:],
        hostId: String? = nil,
        hostName: String? = nil,
        showHostBadge: Bool = false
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
            let verb: String = {
                if item.status == .error {
                    return L10n.notifVerbError
                }
                switch session?.waiting?.reason {
                case .question: return L10n.notifVerbQuestion
                case .permission: return L10n.notifVerbApprove
                default: return L10n.notifVerbAttention
                }
            }()
            content.title = "\(item.projectName) · \(verb)"
            let resolvedAgent = session?.stageSubtitleAgent
                ?? HerdallModelsKt.formatAgentDisplayName(
                    rawAgent: item.agent,
                    surface: nil,
                    harnessName: nil
                )
            if showHostBadge, let hostName, !hostName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                content.subtitle = "\(hostName) · \(resolvedAgent)"
            } else {
                content.subtitle = resolvedAgent
            }
            let baseBody = item.detail ?? item.headline
            if item.status == .waitingInput, session?.waiting?.gate != nil {
                content.body = "\(baseBody)\n\(L10n.lockOpenToApprove)"
            } else {
                content.body = baseBody
            }
            content.sound = .default
            content.interruptionLevel = .active
            content.categoryIdentifier = Self.categoryAttention
            var info: [String: Any] = ["session_key": item.sessionKey]
            if let hostId, !hostId.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                info["room_id"] = hostId
            }
            if let gate = session?.waiting?.gate {
                info["gate_id"] = gate.gateId
                info["payload_digest"] = gate.payloadDigest
            }
            content.userInfo = info
            let badgeAttachment = makeBadgeAttachment(
                agentRaw: session?.agent.wireName ?? item.agent,
                surfaceRaw: session?.surface.name.lowercased(),
                harnessName: resolvedAgent
            )
            if let (attachment, _) = badgeAttachment {
                content.attachments = [attachment]
            }
            let attachmentURL = badgeAttachment?.1

            let sinceMs = item.sinceMs
            let identifier = notificationId(for: item.sessionKey, scope: scope)
            let request = UNNotificationRequest(identifier: identifier, content: content, trigger: nil)
            UNUserNotificationCenter.current().add(request) { [weak self] error in
                if error != nil {
                    if let url = attachmentURL {
                        try? FileManager.default.removeItem(at: url)
                    }
                    return
                }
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

    private func cachedBadgePng(for glyph: AgentBrandGlyph) -> Data? {
        if let cached = badgePngCache[glyph] {
            return cached
        }
        guard let rendered = glyph.renderBadgePng(size: 128, roundedCorners: true) else {
            return nil
        }
        badgePngCache[glyph] = rendered
        return rendered
    }

    private func makeBadgeAttachment(
        agentRaw: String,
        surfaceRaw: String?,
        harnessName: String?
    ) -> (UNNotificationAttachment, URL)? {
        guard let glyph = AgentBrandGlyph.resolve(
            agentRaw: agentRaw,
            surfaceRaw: surfaceRaw,
            harnessName: harnessName
        ),
              let pngData = cachedBadgePng(for: glyph)
        else {
            return nil
        }
        let fileURL = FileManager.default.temporaryDirectory
            .appendingPathComponent("herdall-badge-\(UUID().uuidString).png")
        do {
            try pngData.write(to: fileURL, options: .atomic)
            let attachment = try UNNotificationAttachment(
                identifier: "agent-badge-\(glyph.rawValue)",
                url: fileURL,
                options: [UNNotificationAttachmentOptionsTypeHintKey: UTType.png.identifier]
            )
            return (attachment, fileURL)
        } catch {
            try? FileManager.default.removeItem(at: fileURL)
            return nil
        }
    }
}
