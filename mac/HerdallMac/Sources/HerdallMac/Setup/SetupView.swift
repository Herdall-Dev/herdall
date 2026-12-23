import HerdallMacCore
import SwiftUI

/// The first window: which agents, then a phone if there is one.
struct SetupView: View {
    private enum Step { case agents, phone }

    @Environment(MacAppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var step = Step.agents
    @State private var ticked: Set<AgentKind> = []
    @State private var hasTicked = false
    @State private var phonesNearby = true
    @State private var loginItem = true

    var body: some View {
        VStack(spacing: 0) {
            switch step {
            case .agents: agents
            case .phone: phone
            }
        }
        .frame(width: 480, height: 560)
        .tracksDockPresence(.setup)
        .task {
            await model.refreshSetupAndDevices()
            tickFoundAgents()
        }
        .onChange(of: model.setupStatus) { tickFoundAgents() }
        .onDisappear {
            model.finishPairing()
            model.hasCompletedOnboarding = true
            // The next time it reads the state again.
            hasTicked = false
            step = .agents
        }
    }

    private func tickFoundAgents() {
        guard !hasTicked, let found = model.setupStatus?.agents else { return }
        hasTicked = true
        // Opened again later, it starts from what is set up now: Continue must not bring back
        // what was switched off since.
        let isFirstTime = !model.hasCompletedOnboarding
        ticked = Set(found.filter { $0.hooksInstalled || (isFirstTime && $0.detected) }.map(\.agent))
        if !isFirstTime {
            phonesNearby = model.setupStatus?.bridge.enabled == true
            loginItem = model.loginItemEnabled
        }
    }

    // MARK: Agents

    private var agents: some View {
        VStack(spacing: 0) {
            heading(
                "Which agents do you use?",
                "Herdall adds its own hook to the agents you tick and backs up any file it changes. It only watches until you allow more."
            )
            Form {
                Section {
                    AgentTickList(ticked: ticked) { agent, on in
                        if on { ticked.insert(agent) } else { ticked.remove(agent) }
                    }
                }
                Section {
                    Toggle(isOn: $phonesNearby) {
                        Text("Let phones connect over Wi-Fi")
                        Text("Encrypted, and only for phones you pair.").foregroundStyle(Theme.quiet)
                    }
                    if model.daemon.isBundledApp { Toggle("Open Herdall when I log in", isOn: $loginItem) }
                }
            }
            .formStyle(.grouped)
            .disabled(model.setupBusy)
            bar {
                if let message = model.setupMessage {
                    Text(message).foregroundStyle(Theme.failedText).lineLimit(3)
                } else if model.setupBusy {
                    ProgressView().controlSize(.small)
                    Text("Setting up").foregroundStyle(Theme.quiet)
                } else if !hasTicked {
                    ConnectionLine()
                }
                Spacer()
                Button("Continue") {
                    Task {
                        let ok = await model.applySetup(
                            agents: ticked.sorted { $0.rawValue < $1.rawValue },
                            phonesNearby: phonesNearby, loginItem: loginItem
                        )
                        guard ok else { return }
                        if phonesNearby {
                            step = .phone
                            model.startPairingSession()
                        } else {
                            dismiss()
                        }
                    }
                }
                .primaryButtonStyle()
                .keyboardShortcut(.defaultAction)
                // Without the current list, Continue would take the hooks out of every agent.
                .disabled(model.setupBusy || !hasTicked)
            }
        }
    }

    // MARK: Phone

    private var phone: some View {
        VStack(spacing: 0) {
            heading("Pair a phone", "Optional. Your agents show up in the menu bar either way. Restart sessions that are already open.")
            Spacer(minLength: 0)
            PairingView().padding(.horizontal, 24)
            Spacer(minLength: 0)
            bar {
                Button("Back") {
                    model.finishPairing()
                    step = .agents
                }
                Spacer()
                Button(model.newlyPairedDevice == nil ? "Skip" : "Done") { dismiss() }
                    .primaryButtonStyle()
                    .keyboardShortcut(.defaultAction)
            }
        }
    }

    private func heading(_ title: String, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(title).font(.title2.bold()).accessibilityAddTraits(.isHeader)
            Text(text).foregroundStyle(Theme.quiet).fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 24)
        .padding(.top, 24)
        .padding(.bottom, 8)
    }

    private func bar(@ViewBuilder _ content: () -> some View) -> some View {
        VStack(spacing: 0) {
            Divider()
            HStack(spacing: 10) { content() }
                .controlSize(.large)
                .padding(.horizontal, 24)
                .padding(.vertical, 14)
        }
    }
}
