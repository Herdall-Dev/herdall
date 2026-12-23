import AppKit
import SwiftUI

/// Floats over other apps and never takes the keyboard from the terminal or editor in front.
@MainActor
private final class NonActivatingHudPanel: NSPanel {
    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
}

/// Shows and hides the floating panel and remembers where it was.
@MainActor
final class FloatingHudPanelController: NSObject, NSWindowDelegate {
    private static let originDefaultsKey = "herdall.mac.floatingHudOrigin.v1"

    private var panel: NonActivatingHudPanel?
    private var defaults: UserDefaults = .standard
    private var hostingController: NSHostingController<AnyView>?
    var onVisibilityChanged: ((Bool) -> Void)?

    var isVisible: Bool {
        panel?.isVisible ?? false
    }

    func show(model: MacAppModel) {
        defaults = model.defaults
        if let existing = panel {
            existing.orderFrontRegardless()
            onVisibilityChanged?(true)
            return
        }

        let rootView = AnyView(
            FloatingHudView(onClose: { [weak self] in
                self?.close()
            })
            .environment(model)
        )
        let host = NSHostingController(rootView: rootView)
        host.sizingOptions = [.preferredContentSize]

        let initialRect = NSRect(x: 0, y: 0, width: FloatingHudView.width, height: 120)
        let hud = NonActivatingHudPanel(
            contentRect: initialRect,
            styleMask: [.nonactivatingPanel, .borderless, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        hud.level = .floating
        hud.isFloatingPanel = true
        hud.hidesOnDeactivate = false
        hud.isOpaque = false
        hud.backgroundColor = .clear
        hud.hasShadow = true
        hud.isMovableByWindowBackground = true
        hud.titleVisibility = .hidden
        hud.titlebarAppearsTransparent = true
        hud.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        hud.isReleasedWhenClosed = false
        hud.delegate = self
        hud.contentViewController = host

        let fittingSize = host.view.fittingSize
        let width = max(FloatingHudView.width, fittingSize.width)
        let height = max(120, fittingSize.height)
        let origin = resolvedInitialOrigin(for: NSSize(width: width, height: height))
        hud.setFrame(NSRect(origin: origin, size: NSSize(width: width, height: height)), display: true)

        self.hostingController = host
        self.panel = hud

        // Without activating Herdall.
        hud.orderFrontRegardless()
        onVisibilityChanged?(true)
    }

    func toggle(model: MacAppModel) {
        if isVisible {
            close()
        } else {
            show(model: model)
        }
    }

    func close() {
        guard let existing = panel else { return }
        persistOrigin(existing.frame.origin)
        existing.orderOut(nil)
        existing.delegate = nil
        panel = nil
        hostingController = nil
        onVisibilityChanged?(false)
    }

    func windowDidMove(_ notification: Notification) {
        guard let origin = panel?.frame.origin else { return }
        persistOrigin(origin)
    }

    private func persistOrigin(_ origin: NSPoint) {
        defaults.set(
            ["x": Double(origin.x), "y": Double(origin.y)],
            forKey: Self.originDefaultsKey
        )
    }

    private func resolvedInitialOrigin(for size: NSSize) -> NSPoint {
        let screenFrame = (NSScreen.main ?? NSScreen.screens.first)?.visibleFrame
            ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        if let saved = defaults.dictionary(forKey: Self.originDefaultsKey),
           let x = saved["x"] as? Double,
           let y = saved["y"] as? Double
        {
            let clampedX = min(max(CGFloat(x), screenFrame.minX + 12), screenFrame.maxX - size.width - 12)
            let clampedY = min(max(CGFloat(y), screenFrame.minY + 12), screenFrame.maxY - size.height - 12)
            return NSPoint(x: clampedX, y: clampedY)
        }
        return NSPoint(
            x: screenFrame.maxX - size.width - 20,
            y: screenFrame.maxY - size.height - 20
        )
    }
}
