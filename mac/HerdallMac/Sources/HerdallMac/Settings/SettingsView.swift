import HerdallMacCore
import SwiftUI

/// The settings window. Three tabs for what people change, two for the rest.
struct SettingsView: View {
    @Environment(MacAppModel.self) private var model

    var body: some View {
        @Bindable var model = model
        TabView(selection: $model.settingsTab) {
            PhonesSettings()
                .tabItem { Label("Phones", systemImage: "iphone") }
                .tag(SettingsTab.phones)
            AgentsSettings()
                .tabItem { Label("Agents", systemImage: "terminal") }
                .tag(SettingsTab.agents)
            AlertsSettings()
                .tabItem { Label("Alerts", systemImage: "bell") }
                .tag(SettingsTab.alerts)
            GeneralSettings()
                .tabItem { Label("General", systemImage: "gearshape") }
                .tag(SettingsTab.general)
            AdvancedSettings()
                .tabItem { Label("Advanced", systemImage: "slider.horizontal.3") }
                .tag(SettingsTab.advanced)
        }
        .frame(width: 560, height: 560)
        .tracksDockPresence(.settings)
        .task { await model.refreshSetupAndDevices() }
        .task { await model.refreshCloud() }
        .onChange(of: model.settingsTab) { model.setupMessage = nil }
        .alert(
            model.accessQuestion?.title ?? "",
            isPresented: Binding(get: { model.accessQuestion != nil }, set: { if !$0 { model.accessQuestion = nil } }),
            presenting: model.accessQuestion
        ) { question in
            switch question.subject {
            case .level:
                Button("Only this phone") { Task { await model.answerAccessQuestion(question, others: .keepOut) } }
                Button("Give them access too") { Task { await model.answerAccessQuestion(question, others: .letThemGain) } }
            case .switches:
                Button("Give access") { Task { await model.answerAccessQuestion(question, others: .letThemGain) } }
            }
            Button("Cancel", role: .cancel) {}
        } message: { Text($0.message) }
    }
}

/// A grouped form with the last result on top, so an error is never below the fold.
struct SettingsForm<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(MacAppModel.self) private var model

    var body: some View {
        Form {
            if let message = model.setupMessage {
                Section {
                    Text(message)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                        .onAppear { postAccessibilityAnnouncement(message) }
                }
            }
            content
        }
        .formStyle(.grouped)
        .disabled(model.setupBusy)
    }
}

/// One choice of a radio group with a line that explains it.
struct ChoiceLabel: View {
    let title: String
    let explanation: String

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title)
            Text(explanation).font(.callout).foregroundStyle(Theme.quiet).fixedSize(horizontal: false, vertical: true)
        }
        .padding(.vertical, 3)
    }
}

extension Binding {
    /// A switch whose change has to go through the daemon first.
    @MainActor
    static func remote(_ value: Value, set: @escaping @MainActor (Value) async -> Void) -> Binding<Value> where Value: Sendable {
        Binding(get: { value }, set: { next in Task { await set(next) } })
    }
}
