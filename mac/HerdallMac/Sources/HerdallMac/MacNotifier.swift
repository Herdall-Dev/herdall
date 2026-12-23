import AppKit
import Foundation
import HerdallMacCore
import UniformTypeIdentifiers
import UserNotifications

/// Posts what `AlertTracker` and `LimitAlertTracker` decide. Notifications never allow or deny
/// anything: the only actions are Mute and handing the request back to the terminal.
@MainActor
final class MacNotifier: NSObject, UNUserNotificationCenterDelegate {
    private static let categoryRequest = "HERDALL_REQUEST"
    private static let categorySession = "HERDALL_SESSION"
    private nonisolated static let actionMute = "HERDALL_MUTE"
    private nonisolated static let actionTerminal = "HERDALL_DEFER"
    private static let soundsKey = "herdall.instrumentSounds"
    private nonisolated static let limitThread = "limits"

    private let defaults: UserDefaults
    private var previousStatuses: [String: SessionStatus]?
    private var lastCueAt: Date = .distantPast
    private var badgeCache: [AgentBrandGlyph: Data] = [:]

    var onMute: ((String) -> Void)?
    /// Session and the request the notification was about.
    var onAnswerInTerminal: ((String, String?) -> Void)?
    var onOpenSession: ((String) -> Void)?
    var onOpenLimits: (() -> Void)?

    init(defaults: UserDefaults) {
        self.defaults = defaults
    }

    var soundsEnabled: Bool {
        get { defaults.bool(forKey: Self.soundsKey) }
        set { defaults.set(newValue, forKey: Self.soundsKey) }
    }

    private var canNotify: Bool {
        Bundle.main.bundleURL.pathExtension == "app" && Bundle.main.bundleIdentifier != nil
    }

    func requestAuthorizationIfNeeded() {
        guard canNotify else { return }
        let center = UNUserNotificationCenter.current()
        center.delegate = self
        let terminal = UNNotificationAction(identifier: Self.actionTerminal, title: "Answer in the terminal")
        let mute = UNNotificationAction(identifier: Self.actionMute, title: "Mute this session")
        center.setNotificationCategories([
            UNNotificationCategory(identifier: Self.categoryRequest, actions: [terminal, mute], intentIdentifiers: []),
            UNNotificationCategory(identifier: Self.categorySession, actions: [mute], intentIdentifiers: []),
        ])
        center.requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in }
    }

    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        let content = response.notification.request.content
        let sessionKey = content.userInfo["session_key"] as? String
        let gateId = content.userInfo["gate_id"] as? String
        let isLimit = content.threadIdentifier == Self.limitThread
        let action = response.actionIdentifier
        Task { @MainActor [weak self] in
            if isLimit, action == UNNotificationDefaultActionIdentifier {
                self?.onOpenLimits?()
            } else if let sessionKey, !sessionKey.isEmpty {
                switch action {
                case Self.actionMute: self?.onMute?(sessionKey)
                case Self.actionTerminal: self?.onAnswerInTerminal?(sessionKey, gateId)
                case UNNotificationDefaultActionIdentifier: self?.onOpenSession?(sessionKey)
                default: break
                }
            }
            completionHandler()
        }
    }

    /// While a Herdall window is in front the system would swallow the banner.
    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        completionHandler([.banner, .list, .sound])
    }

    func post(_ alert: SessionAlert, session: SessionSnapshot?) {
        guard canNotify else { return }
        let content = UNMutableNotificationContent()
        content.title = alert.title
        content.subtitle = alert.subtitle
        content.body = alert.body
        content.sound = .default
        content.threadIdentifier = alert.sessionKey
        content.categoryIdentifier = session?.waiting?.gate == nil ? Self.categorySession : Self.categoryRequest
        content.userInfo = ["session_key": alert.sessionKey]
        if let gateId = session?.waiting?.gate?.gateId { content.userInfo["gate_id"] = gateId }
        let badge = session.flatMap(badgeAttachment)
        if let badge { content.attachments = [badge] }
        add(UNNotificationRequest(identifier: alert.identifier, content: content, trigger: nil), badge: badge)
    }

    func post(_ alert: LimitAlert) {
        guard canNotify else { return }
        let content = UNMutableNotificationContent()
        content.title = alert.title
        content.body = alert.body
        content.sound = .default
        content.threadIdentifier = Self.limitThread
        add(UNNotificationRequest(identifier: alert.identifier, content: content, trigger: nil), badge: nil)
    }

    private func add(_ request: UNNotificationRequest, badge: UNNotificationAttachment?) {
        let file = badge?.url
        UNUserNotificationCenter.current().add(request) { error in
            if error != nil, let file { try? FileManager.default.removeItem(at: file) }
        }
    }

    // MARK: - Trackpad tap and sounds

    private enum Cue { case waiting, done, failed }

    /// A light tap on the trackpad, and a quiet sound if switched on, when a running session stops.
    func playCues(for sessions: [String: SessionSnapshot]) {
        let before = previousStatuses
        previousStatuses = sessions.mapValues(\.status)
        guard let before else { return }
        let stopped = sessions.values.filter { !$0.muted && before[$0.sessionKey] == .running }
        let cue: Cue
        if stopped.contains(where: { $0.status == .waitingInput }) {
            cue = .waiting
        } else if stopped.contains(where: { $0.status == .error }) {
            cue = .failed
        } else if stopped.contains(where: \.isCompletedState) {
            cue = .done
        } else {
            return
        }
        guard Date().timeIntervalSince(lastCueAt) >= 2 else { return }
        lastCueAt = Date()

        let (pattern, soundName): (NSHapticFeedbackManager.FeedbackPattern, String)
        switch cue {
        case .waiting: (pattern, soundName) = (.levelChange, "Tink")
        case .done: (pattern, soundName) = (.generic, "Glass")
        case .failed: (pattern, soundName) = (.alignment, "Basso")
        }
        NSHapticFeedbackManager.defaultPerformer.perform(pattern, performanceTime: .now)
        if soundsEnabled, let sound = NSSound(named: soundName) {
            sound.volume = 0.25
            sound.play()
        }
    }

    // MARK: - Agent picture

    private func badgeAttachment(for session: SessionSnapshot) -> UNNotificationAttachment? {
        guard let glyph = AgentBrandGlyph.resolve(
            agentRaw: session.agent.rawValue,
            surfaceRaw: session.surface.rawValue,
            harnessName: session.stageSubtitleAgent
        ), let png = badgeCache[glyph] ?? glyph.renderBadgePng(size: 128, roundedCorners: true)
        else { return nil }
        badgeCache[glyph] = png
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("herdall-badge-\(UUID().uuidString).png")
        do {
            try png.write(to: file, options: .atomic)
            return try UNNotificationAttachment(
                identifier: "agent-\(glyph.rawValue)",
                url: file,
                options: [UNNotificationAttachmentOptionsTypeHintKey: UTType.png.identifier]
            )
        } catch {
            try? FileManager.default.removeItem(at: file)
            return nil
        }
    }
}
