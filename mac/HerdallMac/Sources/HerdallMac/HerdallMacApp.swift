import AppKit
import HerdallMacCore
import SwiftUI

final class HerdallAppDelegate: NSObject, NSApplicationDelegate {
    var onTerminate: (@MainActor () -> Void)?
    var onReopen: (@MainActor () -> Void)?

    func applicationWillTerminate(_ notification: Notification) {
        MainActor.assumeIsolated { onTerminate?() }
    }

    /// Opening the app again, from the Finder or the Dock, shows the window.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        if !hasVisibleWindows { MainActor.assumeIsolated { onReopen?() } }
        return true
    }
}

struct HerdallMacApp: App {
    @NSApplicationDelegateAdaptor(HerdallAppDelegate.self) private var appDelegate
    @State private var model = Self.makeModel()

    private static func makeModel() -> MacAppModel {
        #if DEBUG
        if Harness.isLive { return Harness.liveModel() }
        #endif
        return MacAppModel()
    }

    var body: some Scene {
        MenuBarExtra {
            PanelView().environment(model)
        } label: {
            MenuBarLabel(model: model, appDelegate: appDelegate)
        }
        .menuBarExtraStyle(.window)

        Window("Herdall", id: AppWindow.main.rawValue) {
            MainWindow().environment(model)
        }
        .defaultSize(width: 1040, height: 700)
        .commands { SessionCommands(model: model) }
        .opensOnlyWhenAsked()

        Window("Set up Herdall", id: AppWindow.setup.rawValue) {
            SetupView().environment(model)
        }
        .windowResizability(.contentSize)
        .opensOnlyWhenAsked()

        Settings {
            SettingsView().environment(model)
        }
    }
}

private extension Scene {
    /// A menu bar app starts quietly: no window at launch.
    func opensOnlyWhenAsked() -> some Scene {
        if #available(macOS 15.0, *) {
            return defaultLaunchBehavior(.suppressed)
        } else {
            return self
        }
    }
}

/// The menu bar item: the mark, a number while something needs the user, another shape after a failure.
/// It lives as long as the app, so it also starts the model and lends it the way to open windows.
private struct MenuBarLabel: View {
    let model: MacAppModel
    let appDelegate: HerdallAppDelegate
    @Environment(\.openWindow) private var openWindow
    @Environment(\.openSettings) private var openSettings

    var body: some View {
        let waiting = model.missionState.needsYouCount
        let failed = model.missionState.unseenFailureCount(seenOutcomes: model.seenOutcomes)
        HStack(spacing: 4) {
            if waiting == 0, failed > 0 {
                Image(systemName: "xmark.square.fill")
            } else {
                Image(nsImage: HerdallMenuBarIcon.image(active: model.missionState.summary.running > 0))
                    .renderingMode(.template)
            }
            if waiting > 0 { Text("\(waiting)").monospacedDigit() }
        }
        .accessibilityLabel(spoken(waiting: waiting, failed: failed))
        .onAppear(perform: start)
    }

    private func spoken(waiting: Int, failed: Int) -> String {
        if waiting > 0 { return waiting == 1 ? "Herdall, 1 needs you" : "Herdall, \(waiting) need you" }
        if failed > 0 { return failed == 1 ? "Herdall, 1 failed" : "Herdall, \(failed) failed" }
        return "Herdall"
    }

    private func start() {
        model.openWindowById = { window in
            NSApp.activate()
            if window == .settings { openSettings() } else { openWindow(id: window.rawValue) }
        }
        appDelegate.onTerminate = { [weak model] in model?.shutdown() }
        appDelegate.onReopen = { [weak model] in model?.openWindowById?(.main) }
        model.startIfNeeded()
    }
}
