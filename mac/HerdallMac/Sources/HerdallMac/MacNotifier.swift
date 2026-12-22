import AppKit
import Foundation
import HerdallMacCore
import UniformTypeIdentifiers
import UserNotifications

@MainActor
final class MacNotifier: NSObject, UNUserNotificationCenterDelegate {
    static let categoryAttention = "HERDALL_ATTENTION"
    static let actionMute = "HERDALL_MUTE"
    static let actionDefer = "HERDALL_DEFER"

    private var seeded = false
    private var notifiedKeys: Set<String> = []
    private var transitionsSeeded = false
    private var previousStatuses: [String: SessionStatus] = [:]
    private var lastCueAt: Date = .distantPast
    private var badgePngCache: [AgentBrandGlyph: Data] = [:]

    var onMuteFromNotification: ((String) -> Void)?
    var onDeferGateFromNotification: ((String) -> Void)?

    var enabled: Bool {
        get { UserDefaults.standard.object(forKey: "herdall.notifications.enabled") as? Bool ?? true }
        set { UserDefaults.standard.set(newValue, forKey: "herdall.notifications.enabled") }
    }

    var instrumentSoundsEnabled: Bool {
        get { UserDefaults.standard.bool(forKey: "herdall.instrumentSounds") }
        set { UserDefaults.standard.set(newValue, forKey: "herdall.instrumentSounds") }
    }

    private var canUseUserNotifications: Bool {
        Bundle.main.bundleURL.pathExtension == "app" && Bundle.main.bundleIdentifier != nil
    }

    func requestAuthorizationIfNeeded() {
        guard canUseUserNotifications else { return }
        let center = UNUserNotificationCenter.current()
        center.delegate = self
        // Safe lock-screen triage ONLY: Defer to Terminal + Mute. NEVER 1-tap Allow!
        // This notification is shown on the Mac host itself, so the defer title says what
        // the action does (hand the prompt back to the terminal) rather than naming the host.
        let deferAction = UNNotificationAction(
            identifier: Self.actionDefer,
            title: "Defer to Terminal",
            options: []
        )
        let muteAction = UNNotificationAction(
            identifier: Self.actionMute,
            title: "Mute Session",
            options: []
        )
        let category = UNNotificationCategory(
            identifier: Self.categoryAttention,
            actions: [deferAction, muteAction],
            intentIdentifiers: [],
            options: []
        )
        center.setNotificationCategories([category])
        center.requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in }
    }

    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        let sessionKey = response.notification.request.content.userInfo["session_key"] as? String
        let actionId = response.actionIdentifier
        Task { @MainActor [weak self] in
            if let sessionKey, !sessionKey.isEmpty {
                if actionId == Self.actionMute {
                    self?.onMuteFromNotification?(sessionKey)
                } else if actionId == Self.actionDefer {
                    self?.onDeferGateFromNotification?(sessionKey)
                }
            }
            completionHandler()
        }
    }

    func syncAttentionAlerts(_ items: [AttentionItem], sessions: [String: SessionSnapshot] = [:]) {
        guard canUseUserNotifications else { return }
        let activeUnmuted = items.filter { !$0.muted }
        let activeKeys = Set(activeUnmuted.map { "\($0.sessionKey)|\($0.status.rawValue)|\($0.sinceMs)" })

        if !seeded {
            seeded = true
            notifiedKeys = activeKeys
            return
        }

        guard enabled else {
            notifiedKeys = activeKeys
            return
        }

        for item in activeUnmuted {
            let key = "\(item.sessionKey)|\(item.status.rawValue)|\(item.sinceMs)"
            if !notifiedKeys.contains(key) {
                postNotification(for: item, session: sessions[item.sessionKey], identifier: key)
            }
        }
        notifiedKeys = activeKeys
    }

    /// Subtle foreground trackpad haptic + optional opt-in audio cue on live Running transitions.
    func syncSessionTransitions(_ sessions: [String: SessionSnapshot]) {
        let nextStatuses = sessions.mapValues(\.status)
        if !transitionsSeeded {
            transitionsSeeded = true
            previousStatuses = nextStatuses
            return
        }

        var cueKind: InstrumentCueKind?
        for (key, sess) in sessions where !sess.muted {
            guard previousStatuses[key] == .running else { continue }
            if sess.status == .waitingInput {
                cueKind = .waiting
                break
            } else if sess.status == .error {
                cueKind = .error
            } else if sess.isCompletedState && cueKind == nil {
                cueKind = .done
                if sess.watched && canUseUserNotifications && enabled {
                    postWatchedCompletionNotification(for: sess)
                }
            }
        }
        previousStatuses = nextStatuses

        guard let cueKind else { return }
        let now = Date()
        guard now.timeIntervalSince(lastCueAt) >= 2.0 else { return }
        lastCueAt = now

        let feedback: NSHapticFeedbackManager.FeedbackPattern = {
            switch cueKind {
            case .waiting: return .levelChange
            case .done: return .generic
            case .error: return .alignment
            }
        }()
        NSHapticFeedbackManager.defaultPerformer.perform(feedback, performanceTime: .now)

        if instrumentSoundsEnabled {
            let soundName: NSSound.Name = {
                switch cueKind {
                case .waiting: return NSSound.Name("Tink")
                case .done: return NSSound.Name("Glass")
                case .error: return NSSound.Name("Basso")
                }
            }()
            if let sound = NSSound(named: soundName) {
                sound.volume = 0.25
                sound.play()
            }
        }
    }

    private enum InstrumentCueKind {
        case waiting
        case done
        case error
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

    private func postNotification(for item: AttentionItem, session: SessionSnapshot?, identifier: String) {
        let content = UNMutableNotificationContent()
        let verb: String = {
            if item.status == .error {
                return "Error"
            }
            switch session?.waiting?.reason {
            case .question: return "Question"
            case .permission: return "Approve"
            case .unknown, .none: return "Input needed"
            }
        }()
        content.title = "\(item.projectName) · \(verb)"
        let resolvedAgent = session?.stageSubtitleAgent
            ?? formatAgentDisplayName(rawAgent: item.agent)
        content.subtitle = resolvedAgent
        if let detail = item.detail?.trimmingCharacters(in: .whitespacesAndNewlines),
           !detail.isEmpty,
           detail != item.headline {
            content.body = "\(item.headline) — \(detail)"
        } else {
            content.body = item.headline
        }
        content.sound = .default
        content.categoryIdentifier = Self.categoryAttention
        content.userInfo = ["session_key": item.sessionKey]
        let badgeAttachment = makeBadgeAttachment(
            agentRaw: session?.agent.rawValue ?? item.agent,
            surfaceRaw: session?.surface.rawValue,
            harnessName: resolvedAgent
        )
        if let (attachment, _) = badgeAttachment {
            content.attachments = [attachment]
        }
        let attachmentURL = badgeAttachment?.1

        let req = UNNotificationRequest(identifier: identifier, content: content, trigger: nil)
        UNUserNotificationCenter.current().add(req) { error in
            if error != nil, let url = attachmentURL {
                try? FileManager.default.removeItem(at: url)
            }
        }
    }

    private func postWatchedCompletionNotification(for sess: SessionSnapshot) {
        let content = UNMutableNotificationContent()
        content.title = "\(sess.displayTitle) finished turn"
        content.subtitle = sess.stageSubtitleAgent
        content.body = sess.lastOutcomePreview ?? "Watched turn completed."
        content.sound = .default
        content.userInfo = ["session_key": sess.sessionKey]
        let badgeAttachment = makeBadgeAttachment(
            agentRaw: sess.agent.rawValue,
            surfaceRaw: sess.surface.rawValue,
            harnessName: sess.stageSubtitleAgent
        )
        if let (attachment, _) = badgeAttachment {
            content.attachments = [attachment]
        }
        let attachmentURL = badgeAttachment?.1
        let req = UNNotificationRequest(
            identifier: "watched-\(sess.sessionKey)-\(sess.lastEventAtMs)",
            content: content,
            trigger: nil
        )
        UNUserNotificationCenter.current().add(req) { error in
            if error != nil, let url = attachmentURL {
                try? FileManager.default.removeItem(at: url)
            }
        }
    }
}
