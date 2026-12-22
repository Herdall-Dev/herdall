import AppKit
import HerdallMacCore
import SwiftUI

final class HerdallAppDelegate: NSObject, NSApplicationDelegate {
    var onTerminate: (@MainActor () -> Void)?

    func applicationWillTerminate(_ notification: Notification) {
        MainActor.assumeIsolated {
            onTerminate?()
        }
    }
}

@main
struct HerdallMacApp: App {
    @NSApplicationDelegateAdaptor(HerdallAppDelegate.self) private var appDelegate
    @State private var model = MacAppModel()

    var body: some Scene {
        MenuBarExtra {
            MenuBarPopoverView()
                .environment(model)
                .onAppear {
                    wireLifecycleAndStart()
                }
        } label: {
            HStack(spacing: 4) {
                if model.missionState.hasUnmutedWaitingAlert {
                    Image(systemName: "exclamationmark.circle.fill")
                } else {
                    Image(nsImage: HerdallMenuBarIcon.image(active: model.missionState.summary.running > 0))
                        .renderingMode(.template)
                }
                if let badge = model.menuBarBadgeText {
                    Text(badge)
                        .font(.system(size: 11, weight: .semibold, design: .rounded))
                        .monospacedDigit()
                }
            }
            .onAppear {
                wireLifecycleAndStart()
            }
        }
        .menuBarExtraStyle(.window)

        Window("Herdall Setup", id: "onboarding") {
            OnboardingWizardView()
                .environment(model)
                .onAppear {
                    wireLifecycleAndStart()
                }
        }
        .windowStyle(.hiddenTitleBar)
        .windowResizability(.contentSize)

        Window("Herdall Settings", id: "settings") {
            SettingsView()
                .environment(model)
                .onAppear {
                    wireLifecycleAndStart()
                }
        }
        .windowResizability(.contentSize)
    }

    @MainActor
    private func wireLifecycleAndStart() {
        if appDelegate.onTerminate == nil {
            let m = model
            appDelegate.onTerminate = { [weak m] in
                m?.shutdown()
            }
        }
        model.startIfNeeded()
    }
}

/// Crisp vector template rendering of Herdall's B1 Vanguard Fleet mark for the macOS Menu Bar.
enum HerdallMenuBarIcon {
    private static let idleIcon: NSImage = render(active: false)
    private static let activeIcon: NSImage = render(active: true)

    static func image(active: Bool) -> NSImage {
        active ? activeIcon : idleIcon
    }

    private static func render(active: Bool) -> NSImage {
        let size = NSSize(width: 18, height: 18)
        let img = NSImage(size: size, flipped: true) { rect in
            guard let ctx = NSGraphicsContext.current?.cgContext else { return false }
            let s = rect.width
            // Slight optical shift so up-right vanguard sits dead-center inside 18x18pt Menu Bar slot
            func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
                CGPoint(x: (x - 10) / 1000.0 * s, y: (y + 10) / 1000.0 * s)
            }
            func addRoundedPoly(_ pts: [CGPoint], radius: CGFloat) {
                let n = pts.count
                for i in 0..<n {
                    let prev = pts[(i - 1 + n) % n]
                    let curr = pts[i]
                    let next = pts[(i + 1) % n]
                    let v1 = CGPoint(x: prev.x - curr.x, y: prev.y - curr.y)
                    let v2 = CGPoint(x: next.x - curr.x, y: next.y - curr.y)
                    let l1 = hypot(v1.x, v1.y)
                    let l2 = hypot(v2.x, v2.y)
                    let r = min(radius, min(l1, l2) * 0.34)
                    let start = CGPoint(x: curr.x + v1.x / l1 * r, y: curr.y + v1.y / l1 * r)
                    let end = CGPoint(x: curr.x + v2.x / l2 * r, y: curr.y + v2.y / l2 * r)
                    if i == 0 { ctx.move(to: start) } else { ctx.addLine(to: start) }
                    ctx.addQuadCurve(to: end, control: curr)
                }
                ctx.closePath()
            }

            let r = s * 0.030
            // Flanking escort wings
            ctx.setFillColor(NSColor.labelColor.withAlphaComponent(active ? 0.56 : 0.42).cgColor)
            addRoundedPoly([p(150, 305), p(595, 130), p(435, 300), p(330, 390)], radius: r)
            ctx.fillPath()
            addRoundedPoly([p(695, 850), p(870, 405), p(700, 565), p(610, 670)], radius: r)
            ctx.fillPath()

            // Lead vanguard delta
            ctx.setFillColor(NSColor.labelColor.withAlphaComponent(active ? 1.0 : 0.88).cgColor)
            addRoundedPoly([p(205, 495), p(800, 200), p(505, 795), p(470, 530)], radius: r)
            ctx.fillPath()
            return true
        }
        img.isTemplate = true
        return img
    }
}
