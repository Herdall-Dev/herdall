import AppKit
import HerdallMacCore
import SwiftUI

struct GeneralSettings: View {
    @Environment(MacAppModel.self) private var model

    var body: some View {
        @Bindable var model = model
        SettingsForm {
            Section {
                Toggle("Open Herdall when I log in", isOn: Binding(
                    get: { model.loginItemEnabled }, set: { model.setLoginItem(enabled: $0) }
                ))
                Toggle(isOn: $model.globalHotkeyEnabled) {
                    Text("Shift-Command-H goes to the agent that needs me")
                    Text("Works in every app.").foregroundStyle(Theme.quiet)
                }
                Toggle(isOn: $model.allowTerminalTabScripting) {
                    Text("Find the exact tab in iTerm2 and Terminal")
                    Text("macOS asks for permission the first time. Other terminals do not need this.").foregroundStyle(Theme.quiet)
                }
            }
            Section("Menu bar panel") {
                Toggle("Show limits at the bottom", isOn: $model.showRunway)
                Toggle("Show today's runs when nothing is working", isOn: $model.showIdleFlightLog)
                Toggle(isOn: Binding(
                    get: { model.isFloatingHudVisible },
                    set: { $0 ? model.openFloatingHud() : model.closeFloatingHud() }
                )) {
                    Text("Floating panel")
                    Text("Stays on top of other windows and never takes the keyboard.").foregroundStyle(Theme.quiet)
                }
            }
            Section {
                Toggle(isOn: $model.awakeGuardEnabled) {
                    Text("Keep this Mac awake while agents work")
                    Text(model.awakeGuardActive
                        ? "Active now. Closing the lid still puts it to sleep."
                        : "Closing the lid still puts it to sleep.")
                        .foregroundStyle(Theme.quiet)
                }
                if model.awakeGuardEnabled {
                    Toggle("Only on the power adapter", isOn: $model.awakeGuardOnlyOnAC)
                    Picker("Stop below this battery level", selection: $model.awakeGuardMinBatteryPct) {
                        ForEach([15, 20, 30], id: \.self) { Text("\($0)%").tag($0) }
                    }
                    Picker("Stop after", selection: $model.awakeGuardMaxMinutes) {
                        Text("1 hour").tag(60)
                        Text("2 hours").tag(120)
                        Text("4 hours").tag(240)
                    }
                }
            }
            Section {
                LabeledContent {
                    update
                } label: {
                    Text("Herdall \(model.appVersion)")
                    Text(updateLine).foregroundStyle(Theme.quiet)
                }
                HStack {
                    Button("Open setup") { model.openWindowById?(.setup) }
                    Spacer()
                    Button("Quit Herdall") { NSApp.terminate(nil) }
                }
            }
        }
    }

    @ViewBuilder
    private var update: some View {
        switch model.updateCheckState {
        case .available(_, let url):
            Link("Download", destination: url)
        case .checking:
            ProgressView().controlSize(.small)
        default:
            Button("Check for updates") { Task { await model.checkForUpdates() } }
        }
    }

    private var updateLine: String {
        switch model.updateCheckState {
        case .idle: return "Herdall looks for updates only when you ask."
        case .checking: return "Checking"
        case .upToDate: return "This is the newest version."
        case .available(let version, _): return "Herdall \(version) is available."
        case .failed(let problem): return problem
        }
    }
}
