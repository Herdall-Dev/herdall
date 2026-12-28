import HerdallMacCore
import SwiftUI

/// Host-wide switches. The per-phone choice in Phones covers almost everyone; these are for the rest.
struct AdvancedSettings: View {
    @Environment(MacAppModel.self) private var model
    @State private var relayUrl = ""
    @State private var isRotating = false

    var body: some View {
        SettingsForm {
            answering
            notes
            openReplies
            work
            preview
            nearby
            relay
            service
        }
        .onAppear { relayUrl = model.relayStatus?.url ?? "" }
        .onChange(of: model.relayStatus?.url) { _, url in relayUrl = url ?? "" }
    }

    // MARK: Answering

    private var answering: some View {
        let gate = model.access.gate
        return Section {
            Toggle("Answer requests from Herdall", isOn: .remote(gate.enabled) { on in
                // Without a named scope the daemon would pick one by itself.
                let nobody = !gate.allowLocalMac && !gate.allowRemoteLan && !gate.allowRemoteRelay
                await model.changeSwitches([.gate(GatePatch(enabled: on, allowLocalMac: on ? gate.allowLocalMac || nobody : nil))])
            })
            Group {
                Toggle("On this Mac", isOn: .remote(gate.allowLocalMac) {
                    await model.changeSwitches([.gate(GatePatch(allowLocalMac: $0))])
                })
                Toggle("On phones in this network", isOn: .remote(gate.allowRemoteLan) {
                    await model.changeSwitches([.gate(GatePatch(allowRemoteLan: $0))])
                })
                Toggle("On phones through the relay", isOn: .remote(gate.allowRemoteRelay) {
                    await model.changeSwitches([.gate(GatePatch(allowRemoteRelay: $0))])
                })
                Picker("Hand back to the terminal after", selection: .remote(gate.timeoutSec) {
                    await model.changeSwitches([.gate(GatePatch(timeoutSec: $0))])
                }) {
                    ForEach([30, 60, 120, 180], id: \.self) { Text("\($0) seconds").tag($0) }
                    if ![30, 60, 120, 180].contains(gate.timeoutSec) {
                        Text("\(gate.timeoutSec) seconds").tag(gate.timeoutSec)
                    }
                }
            }
            .disabled(!gate.enabled)
        } header: {
            SettingsHeader("Answering", note: "Phones also need a level that includes answering.")
        }
    }

    // MARK: Notes

    private var notes: some View {
        let steering = model.access.steering
        return Section {
            Toggle(isOn: .remote(steering.enabled) { on in
                let nobody = !steering.allowLocalMac && !steering.allowRemoteLan && !steering.allowRemoteRelay
                await model.changeSwitches([
                    .steering(SteeringPatch(enabled: on, allowLocalMac: on ? steering.allowLocalMac || nobody : nil)),
                ])
            }) {
                Text("Send notes and pause agents")
                Text("The agent reads a note at its next step.").foregroundStyle(Theme.quiet)
            }
            Group {
                Toggle("On this Mac", isOn: .remote(steering.allowLocalMac) {
                    await model.changeSwitches([.steering(SteeringPatch(allowLocalMac: $0))])
                })
                Toggle("On phones in this network", isOn: .remote(steering.allowRemoteLan) {
                    await model.changeSwitches([.steering(SteeringPatch(allowRemoteLan: $0))])
                })
                Toggle("On phones through the relay", isOn: .remote(steering.allowRemoteRelay) {
                    await model.changeSwitches([.steering(SteeringPatch(allowRemoteRelay: $0))])
                })
            }
            .disabled(!steering.enabled)
        } header: {
            Text("Notes")
        }
    }

    // MARK: Replies to open sessions

    private var openReplies: some View {
        let handoff = model.access.handoff
        return Section {
            Toggle(isOn: .remote(handoff.openReplyEnabled) {
                await model.changeSwitches([.handoff(HandoffPatch(openReplyEnabled: $0))])
            }) {
                Text("Reply to open sessions")
                Text("When an agent has finished, your reply goes into the session you left open. Adds a small plugin to Claude, OpenCode and Cline.")
                    .foregroundStyle(Theme.quiet)
            }
            if model.isSettingUpOpenReplies {
                HStack(spacing: 7) {
                    ProgressView().controlSize(.small)
                    Text("Changing your agents. This can take half a minute.").foregroundStyle(Theme.quiet)
                }
            }
            ForEach(model.openReplyStatus?.agents ?? []) { agent in
                LabeledContent(agent.name) {
                    Text(agent.stateText)
                        .foregroundStyle(agent.needsAttention ? Theme.warningText : Theme.quiet)
                }
            }
            Toggle(isOn: .remote(handoff.allowRemoteOpenReply) {
                await model.changeSwitches([.handoff(HandoffPatch(allowRemoteOpenReply: $0))])
            }) {
                Text("Also from phones that may send messages")
                Text("A reply counts as if you typed it in that window, with the permissions the session has.")
                    .foregroundStyle(Theme.quiet)
                if handoff.allowRemoteOpenReply, handoff.openReplyDeviceIds != nil {
                    Text("Set for each phone with the herdall command. Turn this off and on to allow all of them.")
                        .foregroundStyle(Theme.quiet)
                }
            }
            .disabled(!handoff.openReplyEnabled)
        } header: {
            Text("Replies")
        }
    }

    // MARK: Work from phones

    private var work: some View {
        let handoff = model.access.handoff
        return Section {
            Toggle(isOn: .remote(handoff.allowRemoteIdleReply) {
                await model.changeSwitches([.handoff(HandoffPatch(allowRemoteIdleReply: $0))])
            }) {
                Text("Continue finished work")
                Text("Claude, Codex and Gemini.").foregroundStyle(Theme.quiet)
            }
            Toggle(isOn: .remote(handoff.allowRemotePlanHandoff) {
                await model.changeSwitches([.handoff(HandoffPatch(allowRemotePlanHandoff: $0))])
            }) {
                Text("Start a handoff")
                Text("In read-only plan mode, with Claude, Codex or Gemini.").foregroundStyle(Theme.quiet)
            }
        } header: {
            SettingsHeader("Phones that can send messages may", note: "Only in the folders listed in Phones.")
        }
    }

    // MARK: File preview

    private var preview: some View {
        let config = model.filePreviewConfig
        return Section {
            Picker("Show file contents on phones", selection: .remote(config.mode) {
                await model.updateFilePreviewConfig(FilePreviewConfig(mode: $0, allowRemote: config.allowRemote))
            }) {
                Text("Never").tag("off")
                Text("Plans and documents").tag("artifacts_only")
                Text("Every file a session touched").tag("all_touched")
            }
            Toggle("Let every paired phone open them", isOn: .remote(config.allowRemote) {
                await model.updateFilePreviewConfig(FilePreviewConfig(mode: config.mode, allowRemote: $0))
            })
            .disabled(config.mode == "off")
        } header: {
            SettingsHeader("Files", note: "Secrets are blanked out. If macOS blocks a folder, allow Herdall in System Settings, Privacy & Security, Files & Folders.")
        }
    }

    // MARK: Connections

    @ViewBuilder
    private var nearby: some View {
        if let bridge = model.setupStatus?.bridge {
            Section("This network") {
                Toggle(isOn: .remote(bridge.enabled, set: model.setBridgeEnabled)) {
                    Text("Phones connect over Wi-Fi or Tailscale")
                    Text("Encrypted, and only for paired phones.").foregroundStyle(Theme.quiet)
                }
                if bridge.enabled {
                    LabeledContent("Address") {
                        Text((bridge.lanIps + bridge.tailscaleIps).map { "\($0):\(bridge.tlsPort)" }.joined(separator: "\n"))
                            .multilineTextAlignment(.trailing)
                            .textSelection(.enabled)
                    }
                    if let print = bridge.fingerprintB64Url {
                        LabeledContent("Certificate") { Text(print).font(.callout.monospaced()).textSelection(.enabled) }
                    }
                }
                if !bridge.hasTailscale, let url = URL(string: "https://tailscale.com") {
                    LabeledContent("Tailscale is not installed") { Link("Open tailscale.com", destination: url) }
                }
            }
        }
    }

    @ViewBuilder
    private var relay: some View {
        if let relay = model.relayStatus {
            Section("Relay") {
                LabeledContent("Status") { Text(relayLine(relay)) }
                TextField("Address", text: $relayUrl)
                    .onSubmit { Task { await model.setRelayUrl(relayUrl) } }
                if relayUrl != relay.url {
                    HStack {
                        Spacer()
                        Button("Undo") { relayUrl = relay.url }
                        Button("Save") { Task { await model.setRelayUrl(relayUrl) } }.disabled(relayUrl.isBlank)
                    }
                }
                LabeledContent {
                    Button("Reset\u{2026}") { isRotating = true }
                } label: {
                    Text("New encryption key and room")
                    Text("Room \(relay.roomId)").foregroundStyle(Theme.quiet).textSelection(.enabled)
                }
            }
            .alert("Reset the relay?", isPresented: $isRotating) {
                Button("Reset", role: .destructive) { Task { await model.rotateRelayRoom() } }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("Your phones lose access away from this network until you pair them again.")
            }
        }
    }

    private func relayLine(_ relay: RelayStatusResponse) -> String {
        guard relay.enabled else { return "Off" }
        guard relay.connected else { return "Connecting" }
        switch relay.remoteClients {
        case 0: return "Connected"
        case 1: return "Connected, 1 phone"
        default: return "Connected, \(relay.remoteClients) phones"
        }
    }

    // MARK: Background service

    private var service: some View {
        Section {
            if let status = model.setupStatus {
                LabeledContent("Version") { Text(status.version) }
                LabeledContent("Running for") { Text(InboxFormat.duration(ms: status.uptimeSec * 1000)) }
                LabeledContent("Starts by itself") { Text(status.serviceInstalled ? "Yes" : "With this app") }
                LabeledContent("Command") { Text(tildePath(status.binaryPath)).textSelection(.enabled) }
                if !status.udsOk {
                    Text("Agents cannot reach Herdall right now.").foregroundStyle(Theme.warningText)
                }
                ForEach(status.agents.filter(\.hooksInstalled)) { agent in
                    if let counts = status.ingestDiagnostics[agent.agent.rawValue] {
                        LabeledContent("Events from \(agent.displayName)") {
                            Text(counts.droppedCount == 0
                                ? "\(counts.acceptedCount)"
                                : "\(counts.acceptedCount), \(counts.droppedCount) ignored")
                                .help(counts.lastDropReason ?? "")
                        }
                    }
                }
            } else {
                Text("Not reachable").foregroundStyle(Theme.warningText)
            }
            Button("Check again") { Task { await model.refreshSetupAndDevices() } }
        } header: {
            SettingsHeader("Background service", note: "For other tools: herdall mcp, herdall channel and herdall acp speak their protocols over standard input. See herdall --help.")
        }
    }
}
