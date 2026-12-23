import AppKit
import HerdallMacCore
import SwiftUI

/// Asks VoiceOver to read a status that appeared without moving the focus.
@MainActor
func postAccessibilityAnnouncement(_ text: String) {
    let clean = text.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !clean.isEmpty, let app = NSApp else { return }
    let element: Any = app.keyWindow ?? app.mainWindow ?? app
    NSAccessibility.post(
        element: element,
        notification: .announcementRequested,
        userInfo: [.announcement: clean, .priority: NSAccessibilityPriorityLevel.medium.rawValue]
    )
}

/// Tells a view when its window comes up and goes away. `onAppear` is not enough: a menu bar panel
/// keeps its content alive between openings.
struct WindowObserver: NSViewRepresentable {
    var onShow: (NSWindow) -> Void
    var onHide: () -> Void

    func makeNSView(context: Context) -> ObserverView { ObserverView(onShow: onShow, onHide: onHide) }
    func updateNSView(_ view: ObserverView, context: Context) {
        view.onShow = onShow
        view.onHide = onHide
    }

    final class ObserverView: NSView {
        var onShow: (NSWindow) -> Void
        var onHide: () -> Void
        private var observation: NSKeyValueObservation?
        private var wasVisible = false

        init(onShow: @escaping (NSWindow) -> Void, onHide: @escaping () -> Void) {
            self.onShow = onShow
            self.onHide = onHide
            super.init(frame: .zero)
        }

        @available(*, unavailable)
        required init?(coder: NSCoder) { fatalError("not used") }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            NotificationCenter.default.removeObserver(self)
            observation = window?.observe(\.isVisible, options: [.initial, .new]) { [weak self] _, _ in
                Task { @MainActor in self?.check() }
            }
            // The system's panel may be ordered in and out without a change notice for `isVisible`.
            for name in [
                NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification,
                NSWindow.didChangeOcclusionStateNotification,
            ] where window != nil {
                NotificationCenter.default.addObserver(self, selector: #selector(windowChanged), name: name, object: window)
            }
            if window == nil { report(false, nil) }
        }

        @objc private func windowChanged() {
            // Resigning comes before the window goes away.
            DispatchQueue.main.async { [weak self] in self?.check() }
        }

        private func check() { report(window?.isVisible == true, window) }

        private func report(_ visible: Bool, _ window: NSWindow?) {
            guard visible != wasVisible else { return }
            wasVisible = visible
            if visible, let window { onShow(window) } else { onHide() }
        }
    }
}

/// The Dock icon is there while a real window is open, so Command-Tab finds it.
@MainActor
enum DockPresence {
    private static var open: Set<AppWindow> = []

    static func opened(_ window: AppWindow) {
        open.insert(window)
        if NSApp.activationPolicy() != .regular { NSApp.setActivationPolicy(.regular) }
        NSApp.activate()
    }

    static func closed(_ window: AppWindow) {
        open.remove(window)
        if open.isEmpty { NSApp.setActivationPolicy(.accessory) }
    }
}

extension View {
    func tracksDockPresence(_ window: AppWindow) -> some View {
        background(WindowObserver(onShow: { _ in DockPresence.opened(window) }, onHide: { DockPresence.closed(window) }))
    }
}

extension Date {
    var ms: Int64 { Int64(timeIntervalSince1970 * 1000) }
}

/// "16:40" in the user's own format; with the weekday when the time alone could mean another day.
func clockLabel(_ ms: Int64, nowMs: Int64) -> String {
    let date = Date(timeIntervalSince1970: Double(ms) / 1000)
    return ms - nowMs <= 12 * 3_600_000
        ? date.formatted(date: .omitted, time: .shortened)
        : date.formatted(.dateTime.weekday(.abbreviated).hour().minute())
}

extension LimitWindow {
    /// "Resets 16:40" or "Resets Sun 09:00".
    func resetLine(nowMs: Int64) -> String? { resetsAtMs.map { "Resets \(clockLabel($0, nowMs: nowMs))" } }
}

/// "4:32", for a pairing code.
func countdownLabel(untilMs: Int64, nowMs: Int64) -> String {
    let seconds = max(0, (untilMs - nowMs) / 1000)
    return "\(seconds / 60):\(String(format: "%02lld", seconds % 60))"
}

/// A path with the home folder as "~".
func tildePath(_ path: String) -> String { (path as NSString).abbreviatingWithTildeInPath }
