import HerdallMacCore
import SwiftUI

struct AlertsSettings: View {
    @Environment(MacAppModel.self) private var model

    var body: some View {
        @Bindable var model = model
        SettingsForm {
            Section {
                Toggle("Needs me", isOn: $model.alertPreferences.needsMe)
                Toggle("Fails", isOn: $model.alertPreferences.fails)
                Toggle(doneTitle, isOn: $model.alertPreferences.isDone)
                Toggle("Has 25% or less of a limit left", isOn: $model.alertPreferences.lowLimit)
            } header: {
                SettingsHeader("Notify me when an agent", note: "Muted sessions stay quiet. Notifications never allow or deny anything.")
            }
            .toggleStyle(.checkbox)
            Section {
                Toggle("Play a sound when an agent stops", isOn: $model.instrumentSoundsEnabled)
            }
            Section {
                Toggle("Suggest a handoff when a limit runs low", isOn: $model.handoffNudgeEnabled)
                if model.handoffNudgeEnabled {
                    LabeledContent("When a limit drops to \(Text("\(model.handoffThresholdPct)%").bold())") {
                        Slider(value: Binding(
                            get: { Double(model.handoffThresholdPct) },
                            set: { model.handoffThresholdPct = Int($0.rounded()) }
                        ), in: 15...35, step: 10)
                            .labelsHidden()
                            .frame(width: 180)
                            .accessibilityLabel("Suggest a handoff at")
                            .accessibilityValue("\(model.handoffThresholdPct) percent")
                    }
                }
            }
            if let relay = model.relayStatus {
                Section {
                    Toggle(isOn: .remote(relay.pushPrivacyMode, set: model.setRelayPrivacyMode)) {
                        Text("Hide details in iPhone alerts")
                        Text("Alerts then only say that something happened, and Live Activities stop. Android alerts are always encrypted.")
                            .foregroundStyle(Theme.quiet)
                    }
                }
            }
        }
    }

    private var doneTitle: String {
        let seconds = model.longTurnSeconds
        if seconds <= 0 || seconds == 60 { return "Is done, after a minute or more" }
        return "Is done, after \(InboxFormat.duration(ms: Int64(seconds) * 1000)) or more"
    }
}
