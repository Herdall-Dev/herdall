import AppKit
import HerdallMacCore
import SwiftUI

struct SettingsView: View {
    @Environment(MacAppModel.self) private var model
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.openWindow) private var openWindow

    @State private var selectedTab: SettingsTab = .agents
    @State private var showPairSheet = false
    @State private var deviceToRevoke: PairedDeviceInfo? = nil
    @State private var customRelayUrlInput: String = ""
    @State private var showRotateRelayConfirm = false

    enum SettingsTab: String, CaseIterable, Identifiable {
        case agents = "Agents"
        case features = "Features"
        case devices = "Devices"
        case network = "Network & Health"
        case general = "General"

        var id: String { rawValue }
        var icon: String {
            switch self {
            case .agents: return "cpu"
            case .features: return "slider.horizontal.3"
            case .devices: return "iphone"
            case .network: return "waveform.path.ecg"
            case .general: return "gearshape"
            }
        }
    }

    var body: some View {
        let palette = MacPalette.forScheme(colorScheme)

        NavigationSplitView {
            List(SettingsTab.allCases, selection: $selectedTab) { tab in
                Label(tab.rawValue, systemImage: tab.icon)
                    .tag(tab)
            }
            .listStyle(.sidebar)
            .navigationSplitViewColumnWidth(min: 165, ideal: 175)
        } detail: {
            ZStack {
                palette.canvas.ignoresSafeArea()
                ScrollView {
                    VStack(alignment: .leading, spacing: 16) {
                        if let message = model.setupMessage, !message.isEmpty {
                            HStack(spacing: 10) {
                                Image(systemName: "info.circle.fill")
                                    .foregroundStyle(palette.antigravity)
                                Text(message)
                                    .font(.system(size: 12))
                                    .foregroundStyle(palette.textPrimary)
                                    .fixedSize(horizontal: false, vertical: true)
                                Spacer(minLength: 8)
                                Button {
                                    model.setupMessage = nil
                                } label: {
                                    Image(systemName: "xmark")
                                        .font(.system(size: 10, weight: .semibold))
                                        .foregroundStyle(palette.textSecondary)
                                }
                                .buttonStyle(.plain)
                                .help("Dismiss")
                            }
                            .padding(.horizontal, 12)
                            .padding(.vertical, 9)
                            .background(
                                RoundedRectangle(cornerRadius: 8)
                                    .fill(palette.surface)
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 8)
                                            .stroke(palette.antigravity.opacity(0.35), lineWidth: 1)
                                    )
                            )
                        }

                        switch selectedTab {
                        case .agents:
                            agentsTab(palette: palette)
                        case .features:
                            featuresTab(palette: palette)
                        case .devices:
                            devicesTab(palette: palette)
                        case .network:
                            networkTab(palette: palette)
                        case .general:
                            generalTab(palette: palette)
                        }
                    }
                    .padding(22)
                }
            }
        }
        .frame(width: 600, height: 470)
        .task {
            await model.refreshSetupAndDevices()
        }
        .sheet(isPresented: $showPairSheet, onDismiss: {
            model.stopPairingPolling()
        }) {
            settingsPairSheet(palette: palette)
        }
        .alert(
            "Revoke \(deviceToRevoke?.deviceName ?? "device")?",
            isPresented: Binding(
                get: { deviceToRevoke != nil },
                set: { if !$0 { deviceToRevoke = nil } }
            )
        ) {
            Button("Revoke Device", role: .destructive) {
                if let dev = deviceToRevoke {
                    Task { await model.revokeDevice(dev.deviceId) }
                }
                deviceToRevoke = nil
            }
            Button("Cancel", role: .cancel) {
                deviceToRevoke = nil
            }
        } message: {
            Text("The revoked phone will immediately lose access to live telemetry and push notifications until paired again.")
        }
    }

    // MARK: - Agents Tab

    private func agentsTab(palette: MacPalette) -> some View {
        let agents = model.setupStatus?.agents ?? []
        let diags = model.setupStatus?.ingestDiagnostics ?? [:]

        return VStack(alignment: .leading, spacing: 14) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Agent Hooks")
                        .font(.system(size: 18, weight: .bold))
                        .foregroundStyle(palette.textPrimary)
                    Text("Non-destructive passive hooks with automatic backups in ~/.herdall/backups.")
                        .font(.system(size: 12))
                        .foregroundStyle(palette.textSecondary)
                }
                Spacer()
                Button {
                    Task { await model.refreshSetupAndDevices() }
                } label: {
                    Image(systemName: "arrow.clockwise")
                }
                .buttonStyle(.bordered)
            }

            ForEach(agents) { st in
                let diag = diags[st.agent.rawValue]
                HStack(spacing: 12) {
                    MacAgentTileMark(
                        agent: st.agent,
                        harnessName: st.displayName,
                        tint: palette.agentColor(st.agent),
                        boxSize: 34,
                        iconSize: 18,
                        cornerRadius: 10
                    )

                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 6) {
                            Text(st.displayName)
                                .font(.system(size: 14, weight: .semibold))
                                .foregroundStyle(palette.textPrimary)
                            if st.detected {
                                Text("Installed")
                                    .font(.system(size: 11, weight: .semibold))
                                    .foregroundStyle(palette.running)
                                    .padding(.horizontal, 7)
                                    .padding(.vertical, 2)
                                    .background(palette.running.opacity(0.14), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                            }
                        }
                        if let diag {
                            Text("\(diag.acceptedCount) events observed · \(diag.droppedCount) dropped")
                                .font(.system(size: 11.5, design: .monospaced))
                                .foregroundStyle(palette.textSecondary)
                        } else {
                            Text(st.configPaths.first ?? "")
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundStyle(palette.textMuted)
                                .lineLimit(1)
                        }
                    }

                    Spacer()

                    Toggle("", isOn: Binding(
                        get: { st.hooksInstalled },
                        set: { enabled in
                            let current = Set(agents.filter(\.hooksInstalled).map(\.agent))
                            var next = current
                            if enabled { next.insert(st.agent) } else { next.remove(st.agent) }
                            Task { await model.syncHooks(enabledAgents: Array(next)) }
                        }
                    ))
                    .toggleStyle(.switch)
                    .labelsHidden()
                    .disabled(model.setupBusy)
                }
                .padding(14)
                .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))
            }
        }
    }

    // MARK: - Devices Tab

    private func devicesTab(palette: MacPalette) -> some View {
        let activeDevices = model.pairedDevices.filter { $0.revokedAtMs == nil }

        return VStack(alignment: .leading, spacing: 14) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Mobile Devices")
                        .font(.system(size: 18, weight: .bold))
                        .foregroundStyle(palette.textPrimary)
                    Text("Each phone uses a pinned TLS 1.3 identity and revocable 256-bit token.")
                        .font(.system(size: 12))
                        .foregroundStyle(palette.textSecondary)
                }
                Spacer()
                Button {
                    model.startPairingSession()
                    showPairSheet = true
                } label: {
                    Label("Pair Phone", systemImage: "qrcode")
                }
                .buttonStyle(.borderedProminent)
            }

            if activeDevices.isEmpty {
                VStack(spacing: 8) {
                    Image(systemName: "iphone.radiowaves.left.and.right")
                        .font(.system(size: 28))
                        .foregroundStyle(palette.textMuted)
                    Text("No paired phones yet")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                    Text("Click Pair Phone above to display a single-use QR code.")
                        .font(.system(size: 12))
                        .foregroundStyle(palette.textSecondary)
                }
                .frame(maxWidth: .infinity)
                .padding(28)
                .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))
            } else {
                ForEach(activeDevices) { dev in
                    HStack(spacing: 12) {
                        Image(systemName: dev.platform == "ios" ? "iphone" : "smartphone")
                            .font(.system(size: 18))
                            .foregroundStyle(palette.antigravity)
                            .frame(width: 34, height: 34)
                            .background(palette.antigravity.opacity(0.14), in: RoundedRectangle(cornerRadius: 10, style: .continuous))

                        VStack(alignment: .leading, spacing: 2) {
                            Text(dev.deviceName)
                                .font(.system(size: 14, weight: .semibold))
                                .foregroundStyle(palette.textPrimary)
                            Text("\(dev.platform.uppercased()) · Last seen \(MacFormatting.relativeAge(timestampMs: dev.lastSeenMs)) ago")
                                .font(.system(size: 11.5, design: .monospaced))
                                .foregroundStyle(palette.textSecondary)
                        }

                        Spacer()

                        if model.gateConfig.enabled {
                            let isAllowed = model.gateConfig.approvedDeviceIds.contains(dev.deviceId)
                            Toggle("Can approve", isOn: Binding(
                                get: { isAllowed },
                                set: { next in
                                    Task { await model.setDeviceApprovalAllowed(deviceId: dev.deviceId, allowed: next) }
                                }
                            ))
                            .toggleStyle(.switch)
                            .controlSize(.small)
                            .disabled(model.setupBusy)
                        }

                        Button("Revoke", role: .destructive) {
                            deviceToRevoke = dev
                        }
                        .buttonStyle(.bordered)
                    }
                    .padding(14)
                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))
                }
            }
        }
    }

    // MARK: - Network & Health Tab

    private func networkTab(palette: MacPalette) -> some View {
        let st = model.setupStatus
        let bridge = st?.bridge
        let relay = model.relayStatus

        return VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text("Network & Health")
                    .font(.system(size: 18, weight: .bold))
                    .foregroundStyle(palette.textPrimary)
                Spacer()
                Button("Run Health Check") {
                    Task { await model.refreshSetupAndDevices() }
                }
                .buttonStyle(.bordered)
            }

            // Remote E2EE Relay Card
            VStack(alignment: .leading, spacing: 10) {
                Toggle(isOn: Binding(
                    get: { relay?.enabled ?? false },
                    set: { next in Task { await model.setRelayEnabled(next) } }
                )) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Remote E2EE Relay (5G / Off-Network)")
                            .font(.system(size: 13.5, weight: .semibold))
                            .foregroundStyle(palette.textPrimary)
                        Text("Monitor sessions from anywhere. Live sessions are end-to-end encrypted.")
                            .font(.system(size: 11.5))
                            .foregroundStyle(palette.textSecondary)
                    }
                }
                .toggleStyle(.switch)
                .disabled(model.setupBusy || relay == nil)

                if let relay {
                    Divider().overlay(palette.hairline)

                    infoRow(
                        "Relay Status",
                        !relay.enabled ? "Disabled (LAN / Tailscale only)" : (relay.connected ? "Connected (\(relay.remoteClients) remote)" : "Connecting…"),
                        palette: palette
                    )
                    infoRow("Room ID", String(relay.roomId.prefix(16)) + "…", palette: palette)

                    Toggle(isOn: Binding(
                        get: { relay.pushPrivacyMode },
                        set: { next in Task { await model.setRelayPrivacyMode(next) } }
                    )) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Hide Details on Lock Screen")
                                .font(.system(size: 12.5, weight: .medium))
                                .foregroundStyle(palette.textPrimary)
                            Text("iPhone alerts pass through the relay and Apple as readable text. Turn this on to send generic alerts and stop Live Activities. Android alerts are always encrypted.")
                                .font(.system(size: 11))
                                .foregroundStyle(palette.textSecondary)
                        }
                    }
                    .toggleStyle(.switch)
                    .disabled(model.setupBusy || !relay.enabled)

                    HStack(spacing: 8) {
                        TextField("https://relay.herdall.dev", text: $customRelayUrlInput)
                            .textFieldStyle(.roundedBorder)
                            .font(.system(size: 11.5, design: .monospaced))
                            .onAppear {
                                if customRelayUrlInput.isEmpty {
                                    customRelayUrlInput = relay.url
                                }
                            }
                            .onChange(of: relay.url) { _, next in
                                customRelayUrlInput = next
                            }
                        Button("Save URL") {
                            Task { await model.setRelayUrl(customRelayUrlInput) }
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                        .disabled(model.setupBusy || customRelayUrlInput.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)

                        Button("Rotate Room…", role: .destructive) {
                            showRotateRelayConfirm = true
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                        .disabled(model.setupBusy)
                    }
                }
            }
            .padding(14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))
            .alert("Rotate Relay Room Identity?", isPresented: $showRotateRelayConfirm) {
                Button("Rotate Room", role: .destructive) {
                    Task { await model.rotateRelayRoom() }
                }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("This generates a brand-new host secret and room ID. Existing remote mobile devices will lose 5G relay and remote push access until you re-pair them.")
            }

            VStack(alignment: .leading, spacing: 10) {
                Toggle(isOn: Binding(
                    get: { bridge?.enabled ?? false },
                    set: { next in Task { await model.setBridgeEnabled(next) } }
                )) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Remote Mobile Bridge (TLS 1.3)")
                            .font(.system(size: 13.5, weight: .semibold))
                            .foregroundStyle(palette.textPrimary)
                        Text("Allows paired phones to connect directly over Wi-Fi LAN or Tailscale.")
                            .font(.system(size: 11.5))
                            .foregroundStyle(palette.textSecondary)
                    }
                }
                .toggleStyle(.switch)
                .disabled(model.setupBusy)

                Divider().overlay(palette.hairline)

                infoRow("LAN IP", bridge?.lanIps.joined(separator: ", ").nilIfEmpty ?? "None detected", palette: palette)
                infoRow("Tailscale", bridge?.hasTailscale == true ? (bridge?.tailscaleIps.joined(separator: ", ") ?? "Ready") : "Not detected (optional)", palette: palette)
                infoRow("TLS Port", bridge.map { ":\($0.tlsPort)" } ?? "—", palette: palette)
                infoRow("SHA-256 Pin", bridge?.fingerprintB64Url.map { String($0.prefix(16)) + "…" } ?? "Not generated", palette: palette)
            }
            .padding(14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))

            VStack(alignment: .leading, spacing: 8) {
                Text("DIAGNOSTICS")
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundStyle(palette.textMuted)
                healthRow("Local Daemon Socket (UDS)", ok: st?.udsOk ?? false, palette: palette)
                healthRow("Stable Hook Binary", ok: st?.binaryInstalled ?? false, palette: palette)
                healthRow("Remote TLS 1.3 Listener", ok: bridge?.listening ?? false, palette: palette)
                healthRow("Remote E2EE Relay", ok: relay?.enabled == true && relay?.connected == true, palette: palette)
                healthRow("Agent Hooks Active", ok: st?.agents.contains(where: \.hooksInstalled) ?? false, palette: palette)
            }
            .padding(14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))

            if bridge?.hasTailscale != true && relay?.enabled != true {
                HStack(alignment: .top, spacing: 12) {
                    Image(systemName: "globe.badge.chevron.backward")
                        .font(.system(size: 18))
                        .foregroundStyle(palette.antigravity)
                        .frame(width: 32, height: 32)
                        .background(palette.antigravity.opacity(0.14), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Remote Access Away from Home")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundStyle(palette.textPrimary)
                        Text("Enable Remote E2EE Relay above or install Tailscale to monitor agents away from home.")
                            .font(.system(size: 11.5))
                            .foregroundStyle(palette.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    Spacer(minLength: 8)
                    Button("Open tailscale.com") {
                        if let url = URL(string: "https://tailscale.com/download") {
                            NSWorkspace.shared.open(url)
                        }
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                }
                .padding(14)
                .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))
            }
        }
    }

    // MARK: - Features Tab (Runway, Flight Log, Baton Pass & Permission Approvals)

    private func featuresTab(palette: MacPalette) -> some View {
        @Bindable var m = model
        let activeDevices = model.pairedDevices.filter { $0.revokedAtMs == nil }
        let detectedAgents = (model.setupStatus?.agents ?? []).filter { $0.detected || $0.hooksInstalled }
        let weekMissions = model.missionState.flightLog.last7Days.reduce(0) { $0 + $1.missions }

        return VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 2) {
                Text("Features & Controls")
                    .font(.system(size: 18, weight: .bold))
                    .foregroundStyle(palette.textPrimary)
                Text("Configure Permission Approvals, Usage Runway, Idle Flight Log, and Baton Pass Handoff.")
                    .font(.system(size: 12))
                    .foregroundStyle(palette.textSecondary)
            }

            // 1. Phase 3 + 4B: Opt-In Multi-Agent Permission Approval Gate
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Text("Permission Approvals")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                    let activeGateAgentsCount = model.gateConfig.activeGateAgents.count
                    Text(model.gateConfig.enabled ? "ACTIVE · \(activeGateAgentsCount) \(activeGateAgentsCount == 1 ? "AGENT" : "AGENTS")" : "OPT-IN · MULTI-AGENT")
                        .font(.system(size: 10, weight: .bold, design: .monospaced))
                        .foregroundStyle(model.gateConfig.enabled ? palette.running : palette.waiting)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(
                            (model.gateConfig.enabled ? palette.running : palette.waiting).opacity(palette.pillTintOpacity),
                            in: RoundedRectangle(cornerRadius: 4, style: .continuous)
                        )
                }

                Toggle(isOn: Binding(
                    get: { model.gateConfig.enabled },
                    set: { next in Task { await model.updateGateConfig(enabled: next) } }
                )) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Enable interactive permission gate")
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(palette.textPrimary)
                        Text("Allow, deny with steering, answer questions, or defer pending approvals from this Mac or authorized phones. Timeouts always fall back safely to the host agent.")
                            .font(.system(size: 11))
                            .foregroundStyle(palette.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .toggleStyle(.switch)
                .disabled(model.setupBusy)

                if model.gateConfig.enabled {
                    Divider().overlay(palette.hairline)

                    Text("GATE-ENABLED AGENTS")
                        .font(.system(size: 10.5, weight: .semibold))
                        .foregroundStyle(palette.textMuted)

                    LazyVGrid(
                        columns: [GridItem(.flexible(), alignment: .topLeading), GridItem(.flexible(), alignment: .topLeading)],
                        alignment: .leading,
                        spacing: 6
                    ) {
                        ForEach(GateConfig.gateCapableAgents, id: \.self) { agent in
                            let isEnabled = model.gateConfig.enabledAgents.contains(agent)
                            Toggle(isOn: Binding(
                                get: { isEnabled },
                                set: { next in Task { await model.setGateAgentEnabled(agent, enabled: next) } }
                            )) {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(agent.displayName)
                                        .font(.system(size: 12, weight: isEnabled ? .semibold : .regular))
                                        .foregroundStyle(isEnabled ? palette.textPrimary : palette.textSecondary)
                                    if let caveat = gateAgentCaveat(agent) {
                                        Text(caveat)
                                            .font(.system(size: 11))
                                            .foregroundStyle(palette.textSecondary)
                                            .fixedSize(horizontal: false, vertical: true)
                                    }
                                }
                            }
                            .toggleStyle(.checkbox)
                            .disabled(model.setupBusy)
                        }
                    }

                    Text("Antigravity and Cline ask for approval in their own app. Herdall shows their activity and questions, but you answer there.")
                        .font(.system(size: 11))
                        .foregroundStyle(palette.textMuted)
                        .fixedSize(horizontal: false, vertical: true)

                    Divider().overlay(palette.hairline)

                    Toggle("Approve from this Mac (menu bar)", isOn: Binding(
                        get: { model.gateConfig.allowLocalMac },
                        set: { next in Task { await model.updateGateConfig(allowLocalMac: next) } }
                    ))
                    .toggleStyle(.switch)
                    .disabled(model.setupBusy)

                    Toggle("Allow remote approvals over LAN / Tailscale", isOn: Binding(
                        get: { model.gateConfig.allowRemoteLan },
                        set: { next in Task { await model.updateGateConfig(allowRemoteLan: next) } }
                    ))
                    .toggleStyle(.switch)
                    .disabled(model.setupBusy)

                    Toggle("Allow remote approvals over 5G E2EE Relay", isOn: Binding(
                        get: { model.gateConfig.allowRemoteRelay },
                        set: { next in Task { await model.updateGateConfig(allowRemoteRelay: next) } }
                    ))
                    .toggleStyle(.switch)
                    .disabled(model.setupBusy)

                    HStack {
                        Text("Fallback to Terminal after")
                            .font(.system(size: 12))
                            .foregroundStyle(palette.textSecondary)
                        Spacer()
                        Picker("", selection: Binding(
                            get: { model.gateConfig.timeoutSec },
                            set: { next in Task { await model.updateGateConfig(timeoutSec: next) } }
                        )) {
                            Text("30s").tag(30)
                            Text("60s").tag(60)
                            Text("120s").tag(120)
                            Text("180s").tag(180)
                        }
                        .labelsHidden()
                        .frame(width: 90)
                        .disabled(model.setupBusy)
                    }

                    if model.gateConfig.allowRemoteLan || model.gateConfig.allowRemoteRelay {
                        Divider().overlay(palette.hairline)

                        Text("AUTHORIZED MOBILE DEVICES")
                            .font(.system(size: 10.5, weight: .semibold))
                            .foregroundStyle(palette.textMuted)

                        if activeDevices.isEmpty {
                            Text("Pair an iPhone or Android device in Settings → Devices to grant approval rights.")
                                .font(.system(size: 11.5))
                                .foregroundStyle(palette.textSecondary)
                        } else {
                            ForEach(activeDevices) { dev in
                                let isAllowed = model.gateConfig.approvedDeviceIds.contains(dev.deviceId)
                                Toggle(isOn: Binding(
                                    get: { isAllowed },
                                    set: { next in
                                        Task { await model.setDeviceApprovalAllowed(deviceId: dev.deviceId, allowed: next) }
                                    }
                                )) {
                                    HStack(spacing: 6) {
                                        Image(systemName: dev.platform == "ios" ? "iphone" : "smartphone")
                                            .font(.system(size: 12))
                                            .foregroundStyle(isAllowed ? palette.running : palette.textSecondary)
                                        Text(dev.deviceName)
                                            .font(.system(size: 12.5, weight: .medium))
                                            .foregroundStyle(palette.textPrimary)
                                        Text(isAllowed ? "Can approve" : "View only")
                                            .font(.system(size: 10.5, design: .monospaced))
                                            .foregroundStyle(isAllowed ? palette.running : palette.textMuted)
                                    }
                                }
                                .toggleStyle(.switch)
                                .controlSize(.small)
                                .disabled(model.setupBusy)
                            }
                        }
                    }
                }
            }
            .padding(14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))

            // 1b. Phase 5: Opt-In Agent Post-It & Safe Brake Steering
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Text("Agent Post-It & Safe Brake")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                    Text(model.steeringConfig.enabled ? "ACTIVE" : "OPT-IN")
                        .font(.system(size: 10, weight: .bold, design: .monospaced))
                        .foregroundStyle(model.steeringConfig.enabled ? palette.running : palette.antigravity)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(
                            (model.steeringConfig.enabled ? palette.running : palette.antigravity).opacity(palette.pillTintOpacity),
                            in: RoundedRectangle(cornerRadius: 4, style: .continuous)
                        )
                }

                Toggle(isOn: Binding(
                    get: { model.steeringConfig.enabled },
                    set: { next in Task { await model.updateSteeringConfig(enabled: next) } }
                )) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Enable async steering notes & clean pause")
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(palette.textPrimary)
                        Text("Whisper a short mid-flight note, queue a single follow-up for turn end, or cleanly pause a running turn via official agent hooks (0ms overhead when off).")
                            .font(.system(size: 11))
                            .foregroundStyle(palette.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .toggleStyle(.switch)
                .disabled(model.setupBusy)

                if model.steeringConfig.enabled {
                    Divider().overlay(palette.hairline)

                    Toggle("Steer from this Mac (menu bar)", isOn: Binding(
                        get: { model.steeringConfig.allowLocalMac },
                        set: { next in Task { await model.updateSteeringConfig(allowLocalMac: next) } }
                    ))
                    .toggleStyle(.switch)
                    .disabled(model.setupBusy)

                    Toggle("Allow remote steering over LAN / Tailscale", isOn: Binding(
                        get: { model.steeringConfig.allowRemoteLan },
                        set: { next in Task { await model.updateSteeringConfig(allowRemoteLan: next) } }
                    ))
                    .toggleStyle(.switch)
                    .disabled(model.setupBusy)

                    Toggle("Allow remote steering over 5G E2EE Relay", isOn: Binding(
                        get: { model.steeringConfig.allowRemoteRelay },
                        set: { next in Task { await model.updateSteeringConfig(allowRemoteRelay: next) } }
                    ))
                    .toggleStyle(.switch)
                    .disabled(model.setupBusy)

                    if (model.steeringConfig.allowRemoteLan || model.steeringConfig.allowRemoteRelay) && !activeDevices.isEmpty {
                        Divider().overlay(palette.hairline)
                        Text("AUTHORIZED STEERING DEVICES")
                            .font(.system(size: 10.5, weight: .semibold))
                            .foregroundStyle(palette.textMuted)
                        ForEach(activeDevices) { dev in
                            let canSteer = model.steeringConfig.approvedDeviceIds.contains(dev.deviceId)
                            Toggle(isOn: Binding(
                                get: { canSteer },
                                set: { next in Task { await model.setDeviceSteeringAllowed(deviceId: dev.deviceId, allowed: next) } }
                            )) {
                                HStack(spacing: 6) {
                                    Text(dev.deviceName)
                                        .font(.system(size: 12.5, weight: .medium))
                                        .foregroundStyle(palette.textPrimary)
                                    Text(canSteer ? "Can steer" : "View only")
                                        .font(.system(size: 10.5, design: .monospaced))
                                        .foregroundStyle(canSteer ? palette.running : palette.textMuted)
                                }
                            }
                            .toggleStyle(.switch)
                            .controlSize(.small)
                            .disabled(model.setupBusy)
                        }
                    }
                }
            }
            .padding(14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))

            // 1c. Phase 6: Baton Pass 2.0 Remote Plan-Mode Handoff & MCP / Channels / ACP Bridges
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Text("Baton Pass 2.0 & Protocol Bridges")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                    let anyRemoteLaunchOn = model.handoffConfig.allowRemotePlanHandoff || model.handoffConfig.allowRemoteIdleReply
                    Text(anyRemoteLaunchOn ? "REMOTE LAUNCH ON" : "OPT-IN")
                        .font(.system(size: 10, weight: .bold, design: .monospaced))
                        .foregroundStyle(anyRemoteLaunchOn ? palette.running : palette.textMuted)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(
                            (anyRemoteLaunchOn ? palette.running : palette.textMuted).opacity(palette.pillTintOpacity),
                            in: RoundedRectangle(cornerRadius: 4, style: .continuous)
                        )
                }

                Toggle(isOn: Binding(
                    get: { model.handoffConfig.allowRemotePlanHandoff },
                    set: { next in Task { await model.updateHandoffConfig(allowRemotePlanHandoff: next) } }
                )) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Allow remote Read-Only Plan Mode handoff")
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(palette.textPrimary)
                        Text("Lets authorized phones start Claude, Codex, or Gemini CLI in read-only Plan Mode inside whitelisted repositories.")
                            .font(.system(size: 11))
                            .foregroundStyle(palette.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .toggleStyle(.switch)
                .disabled(model.setupBusy)

                Toggle(isOn: Binding(
                    get: { model.handoffConfig.allowRemoteIdleReply },
                    set: { next in Task { await model.updateHandoffConfig(allowRemoteIdleReply: next) } }
                )) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Allow remote reply to idle CLI sessions")
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(palette.textPrimary)
                        Text("Lets approved phones resume idle Claude, Codex, or Gemini CLI sessions inside whitelisted repositories (zero-TCC, no terminal keystroke injection).")
                            .font(.system(size: 11))
                            .foregroundStyle(palette.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .toggleStyle(.switch)
                .disabled(model.setupBusy)

                if model.handoffConfig.allowRemotePlanHandoff || model.handoffConfig.allowRemoteIdleReply {
                    if !activeDevices.isEmpty {
                        Divider().overlay(palette.hairline)
                        ForEach(activeDevices) { dev in
                            let allowed = model.handoffConfig.approvedDeviceIds.contains(dev.deviceId)
                            Toggle(isOn: Binding(
                                get: { allowed },
                                set: { next in
                                    Task {
                                        await model.updateHandoffConfig(
                                            addDeviceId: next ? dev.deviceId : nil,
                                            removeDeviceId: next ? nil : dev.deviceId
                                        )
                                    }
                                }
                            )) {
                                Text("\(dev.deviceName) — \(allowed ? "Can launch / reply" : "Brief only")")
                                    .font(.system(size: 12))
                                    .foregroundStyle(palette.textPrimary)
                            }
                            .toggleStyle(.switch)
                            .controlSize(.small)
                            .disabled(model.setupBusy)
                        }
                    }

                    Divider().overlay(palette.hairline)

                    VStack(alignment: .leading, spacing: 6) {
                        HStack {
                            Text("ALLOWED REPOSITORIES")
                                .font(.system(size: 10, weight: .semibold))
                                .foregroundStyle(palette.textMuted)
                            Spacer()
                            Button {
                                let panel = NSOpenPanel()
                                panel.canChooseFiles = false
                                panel.canChooseDirectories = true
                                panel.allowsMultipleSelection = false
                                panel.prompt = "Allow Repository"
                                if panel.runModal() == .OK, let path = panel.url?.path {
                                    Task { await model.updateHandoffConfig(addRepoRoot: path) }
                                }
                            } label: {
                                Label("Add folder…", systemImage: "folder.badge.plus")
                                    .font(.system(size: 11, weight: .medium))
                            }
                            .buttonStyle(.borderless)
                            .disabled(model.setupBusy)
                        }

                        if model.handoffConfig.allowedRepoRoots.isEmpty {
                            Text("No repositories whitelisted yet. Add at least one folder to allow remote launch or idle reply.")
                                .font(.system(size: 11))
                                .foregroundStyle(palette.textSecondary)
                                .fixedSize(horizontal: false, vertical: true)
                        } else {
                            ForEach(model.handoffConfig.allowedRepoRoots, id: \.self) { repo in
                                HStack(spacing: 6) {
                                    Text(repo)
                                        .font(.system(size: 11, design: .monospaced))
                                        .foregroundStyle(palette.textPrimary)
                                        .lineLimit(1)
                                        .truncationMode(.middle)
                                    Spacer()
                                    Button {
                                        Task { await model.updateHandoffConfig(removeRepoRoot: repo) }
                                    } label: {
                                        Image(systemName: "xmark.circle.fill")
                                            .font(.system(size: 12))
                                            .foregroundStyle(palette.textMuted)
                                    }
                                    .buttonStyle(.plain)
                                    .disabled(model.setupBusy)
                                    .accessibilityLabel("Remove \(repo)")
                                }
                            }
                        }
                    }
                }

                Divider().overlay(palette.hairline)

                VStack(alignment: .leading, spacing: 4) {
                    Text("OPT-IN STDIO BRIDGES (MCP · CHANNELS · ACP)")
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundStyle(palette.textMuted)
                    Text("herdall mcp  ·  herdall channel  ·  herdall acp")
                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                        .foregroundStyle(palette.antigravity)
                        .textSelection(.enabled)
                }
            }
            .padding(14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))

            // 1d. File & Artifact Preview
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Text("File & Artifact Preview")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                    let fpActive = model.filePreviewConfig.mode != "off"
                    let fpBadge: String = {
                        switch model.filePreviewConfig.mode {
                        case "artifacts_only": return "ARTIFACTS"
                        case "all_touched": return "ALL FILES"
                        default: return "OFF"
                        }
                    }()
                    Text(fpBadge)
                        .font(.system(size: 10, weight: .bold, design: .monospaced))
                        .foregroundStyle(fpActive ? palette.running : palette.textMuted)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(
                            (fpActive ? palette.running : palette.textMuted).opacity(palette.pillTintOpacity),
                            in: RoundedRectangle(cornerRadius: 4, style: .continuous)
                        )
                }

                Picker(
                    "Preview Scope",
                    selection: Binding(
                        get: { model.filePreviewConfig.mode },
                        set: { nextMode in
                            var updated = model.filePreviewConfig
                            updated.mode = nextMode
                            Task { await model.updateFilePreviewConfig(updated) }
                        }
                    )
                ) {
                    Text("Off").tag("off")
                    Text("Artifacts & Plans").tag("artifacts_only")
                    Text("All Touched Files").tag("all_touched")
                }
                .pickerStyle(.segmented)
                .disabled(model.filePreviewUpdating)

                Toggle(isOn: Binding(
                    get: { model.filePreviewConfig.allowRemote },
                    set: { nextAllow in
                        var updated = model.filePreviewConfig
                        updated.allowRemote = nextAllow
                        Task { await model.updateFilePreviewConfig(updated) }
                    }
                )) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Allow Remote Mobile Preview")
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(palette.textPrimary)
                        Text("Lets paired phones view redacted content and git diffs for files touched by the active session.")
                            .font(.system(size: 11))
                            .foregroundStyle(palette.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .toggleStyle(.switch)
                .disabled(model.filePreviewUpdating || model.filePreviewConfig.mode == "off")

                Text("Preview reads only files touched by the active session. If macOS blocks Desktop, Documents, or Downloads, grant Herdall access in System Settings → Privacy & Security → Files & Folders.")
                    .font(.system(size: 11))
                    .foregroundStyle(palette.textMuted)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))

            // 2. Phase 1: Dual-Rail Usage Runway & Idle Flight Log
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Text("Usage Runway & Idle Flight Log")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                    Spacer()
                    Text("\(weekMissions) \(weekMissions == 1 ? "run" : "runs") · 7d")
                        .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                        .monospacedDigit()
                        .foregroundStyle(palette.running)
                }

                Toggle(isOn: $m.showRunway) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Show Dual-Rail Usage Runway")
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(palette.textPrimary)
                        Text("Displays session context window and 5h / 7d account quota bars in the Menu Bar HUD.")
                            .font(.system(size: 11))
                            .foregroundStyle(palette.textSecondary)
                    }
                }
                .toggleStyle(.switch)

                Toggle(isOn: $m.showIdleFlightLog) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Show Idle Flight Log when quiet")
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(palette.textPrimary)
                        Text("Replaces the blank idle screen with today’s mission time, 7-day cadence, and Fleet Quotas.")
                            .font(.system(size: 11))
                            .foregroundStyle(palette.textSecondary)
                    }
                }
                .toggleStyle(.switch)
            }
            .padding(14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))

            // 3. Phase 2: Baton Pass Cross-Agent Handoff
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Text("Baton Pass Handoff")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                    Spacer()
                    Text("\(detectedAgents.count) \(detectedAgents.count == 1 ? "agent" : "agents") ready")
                        .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                        .foregroundStyle(palette.antigravity)
                }

                Toggle(isOn: $m.handoffNudgeEnabled) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Low-quota handoff nudges")
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(palette.textPrimary)
                        Text("Suggests handing off to another installed agent when remaining quota falls below threshold.")
                            .font(.system(size: 11))
                            .foregroundStyle(palette.textSecondary)
                    }
                }
                .toggleStyle(.switch)

                if model.handoffNudgeEnabled {
                    HStack {
                        Text("Nudge when remaining quota is at or below")
                            .font(.system(size: 12))
                            .foregroundStyle(palette.textSecondary)
                        Spacer()
                        Picker("", selection: $m.handoffThresholdPct) {
                            Text("15%").tag(15)
                            Text("25%").tag(25)
                            Text("35%").tag(35)
                        }
                        .labelsHidden()
                        .frame(width: 90)
                    }
                }

                if !detectedAgents.isEmpty {
                    Divider().overlay(palette.hairline)
                    Text("Installed handoff targets: \(detectedAgents.map(\.displayName).joined(separator: ", "))")
                        .font(.system(size: 11.5))
                        .foregroundStyle(palette.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .padding(14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))
        }
    }

    // MARK: - General Tab

    private func generalTab(palette: MacPalette) -> some View {
        @Bindable var m = model
        return VStack(alignment: .leading, spacing: 14) {
            Text("General")
                .font(.system(size: 18, weight: .bold))
                .foregroundStyle(palette.textPrimary)

            VStack(alignment: .leading, spacing: 12) {
                if model.daemon.isBundledApp {
                    Toggle("Launch Herdall at Login", isOn: Binding(
                        get: { model.loginItemEnabled },
                        set: { model.setLoginItem(enabled: $0) }
                    ))
                }
                Toggle("macOS Notifications on Approval / Error", isOn: $m.notificationsEnabled)
                VStack(alignment: .leading, spacing: 3) {
                    Toggle("Instrument sounds", isOn: $m.instrumentSoundsEnabled)
                    Text("Play subtle audio cues when an active agent finishes or requests approval.")
                        .font(.system(size: 11.5))
                        .foregroundStyle(palette.textSecondary)
                }
                Divider()
                VStack(alignment: .leading, spacing: 3) {
                    HStack {
                        Toggle("Global Teleport Shortcut", isOn: $m.globalHotkeyEnabled)
                        Spacer()
                        Text("⌘⇧H")
                            .font(.system(size: 11, weight: .semibold, design: .monospaced))
                            .foregroundStyle(palette.textSecondary)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(palette.inset, in: RoundedRectangle(cornerRadius: 4, style: .continuous))
                    }
                    Text("Jump directly to the terminal tab, tmux pane, or IDE window of the next waiting agent (no Accessibility permission required).")
                        .font(.system(size: 11.5))
                        .foregroundStyle(palette.textSecondary)
                }
                VStack(alignment: .leading, spacing: 3) {
                    Toggle("Exact tab scripting (iTerm2 & Terminal.app)", isOn: $m.allowTerminalTabScripting)
                    Text("Off by default (zero-TCC). Enable to focus the exact iTerm2/Terminal tab via macOS Automation permission; tmux, Kitty, WezTerm & IDEs always work without permissions.")
                        .font(.system(size: 11.5))
                        .foregroundStyle(palette.textSecondary)
                }
            }
            .padding(14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))

            // Phase 4A: Smart Awake Guard (Native IOPMAssertion)
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Toggle("Keep Mac Awake While Agents Run", isOn: $m.awakeGuardEnabled)
                        .font(.system(size: 13, weight: .semibold))
                    Spacer()
                    if model.awakeGuardActive {
                        HStack(spacing: 4) {
                            Image(systemName: "bolt.shield.fill")
                                .font(.system(size: 10, weight: .semibold))
                            Text("ACTIVE")
                                .font(.system(size: 10, weight: .bold, design: .monospaced))
                        }
                        .foregroundStyle(palette.running)
                        .padding(.horizontal, 7)
                        .padding(.vertical, 2)
                        .background(palette.running.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                    }
                }
                Text("Uses native macOS power assertions to prevent idle sleep while coding agents are active, releasing immediately when idle. Note: closing the MacBook lid still sleeps unless on AC power with an external display.")
                    .font(.system(size: 11.5))
                    .foregroundStyle(palette.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)

                if model.awakeGuardEnabled {
                    Toggle("Only while connected to AC power", isOn: $m.awakeGuardOnlyOnAC)
                    if !model.awakeGuardOnlyOnAC {
                        Picker("Release below battery", selection: $m.awakeGuardMinBatteryPct) {
                            Text("15%").tag(15)
                            Text("20%").tag(20)
                            Text("30%").tag(30)
                        }
                        .pickerStyle(.segmented)
                    }
                    Picker("Safety duration cap", selection: $m.awakeGuardMaxMinutes) {
                        Text("1 hour").tag(60)
                        Text("2 hours").tag(120)
                        Text("4 hours").tag(240)
                    }
                    .pickerStyle(.segmented)
                }
            }
            .padding(14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))

            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        HStack(spacing: 8) {
                            Text("Herdall v\(model.appVersion)")
                                .font(.system(size: 13.5, weight: .semibold))
                                .foregroundStyle(palette.textPrimary)
                            Text("100% Local · Zero Telemetry")
                                .font(.system(size: 11, weight: .semibold))
                                .foregroundStyle(palette.running)
                                .padding(.horizontal, 7)
                                .padding(.vertical, 2)
                                .background(palette.running.opacity(0.14), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                        }
                        updateStatusLabel(palette: palette)
                    }
                    Spacer()
                    if case let .available(_, url) = model.updateCheckState {
                        Button("Download") {
                            NSWorkspace.shared.open(url)
                        }
                        .buttonStyle(.borderedProminent)
                        .controlSize(.small)
                    } else {
                        Button(model.updateCheckState == .checking ? "Checking…" : "Check for Updates") {
                            Task { await model.checkForUpdates() }
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                        .disabled(model.updateCheckState == .checking)
                    }
                }
            }
            .padding(14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))

            HStack(spacing: 10) {
                Button("Run Setup Wizard") {
                    openWindow(id: "onboarding")
                    NSApp.activate(ignoringOtherApps: true)
                }
                .buttonStyle(.bordered)

                Button(model.isFloatingHudVisible ? "Hide Floating Mini HUD" : "Open Floating Mini HUD") {
                    model.toggleFloatingHud()
                }
                .buttonStyle(.bordered)

                Spacer()

                Button("Quit Herdall", role: .destructive) {
                    model.shutdown()
                    NSApp.terminate(nil)
                }
                .buttonStyle(.bordered)
            }
        }
    }

    @ViewBuilder
    private func updateStatusLabel(palette: MacPalette) -> some View {
        switch model.updateCheckState {
        case .idle:
            Text("Manual check only — Herdall never phones home in the background.")
                .font(.system(size: 11.5))
                .foregroundStyle(palette.textSecondary)
        case .checking:
            Text("Checking GitHub Releases…")
                .font(.system(size: 11.5))
                .foregroundStyle(palette.textSecondary)
        case .upToDate(let current):
            Text("You’re up to date (v\(current)).")
                .font(.system(size: 11.5))
                .foregroundStyle(palette.running)
        case .available(let latest, _):
            Text("Herdall v\(latest) is available.")
                .font(.system(size: 11.5, weight: .semibold))
                .foregroundStyle(palette.antigravity)
        case .failed(let message):
            Text(message)
                .font(.system(size: 11.5))
                .foregroundStyle(palette.waiting)
        }
    }

    private func infoRow(_ label: String, _ value: String, palette: MacPalette) -> some View {
        HStack {
            Text(label)
                .font(.system(size: 12))
                .foregroundStyle(palette.textSecondary)
            Spacer()
            Text(value)
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(palette.textPrimary)
                .textSelection(.enabled)
        }
    }

    private func healthRow(_ label: String, ok: Bool, palette: MacPalette) -> some View {
        HStack {
            Image(systemName: ok ? "checkmark.circle.fill" : "exclamationmark.circle")
                .foregroundStyle(ok ? palette.running : palette.waiting)
            Text(label)
                .font(.system(size: 12.5))
                .foregroundStyle(palette.textPrimary)
            Spacer()
            Text(ok ? "OK" : "Inactive")
                .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                .foregroundStyle(ok ? palette.running : palette.textMuted)
        }
    }

    private func settingsPairSheet(palette: MacPalette) -> some View {
        VStack(spacing: 16) {
            Text("Pair Mobile Device")
                .font(.system(size: 18, weight: .bold))
                .foregroundStyle(palette.textPrimary)

            if let paired = model.newlyPairedDevice {
                Image(systemName: "checkmark.circle.fill")
                    .font(.system(size: 52))
                    .foregroundStyle(palette.running)
                Text("\(paired.deviceName) Connected!")
                    .font(.system(size: 16, weight: .semibold))
                    .foregroundStyle(palette.textPrimary)
            } else if let pair = model.activePairing {
                NativeQRCodeView(payload: pair.pairingUri, size: 200)
                HStack(spacing: 10) {
                    Button("Copy Link") { model.copyPairingUri() }
                        .buttonStyle(.bordered)
                    Button("Refresh") { model.startPairingSession() }
                        .buttonStyle(.bordered)
                }
            } else if model.pairingBusy {
                ProgressView()
            } else if let err = model.pairingError {
                Text(err).foregroundStyle(palette.error).font(.caption)
            }

            Button("Done") { showPairSheet = false }
                .buttonStyle(.borderedProminent)
        }
        .padding(28)
        .frame(width: 340, height: 390)
        .background(palette.canvas)
    }
}

private extension String {
    var nilIfEmpty: String? { isEmpty ? nil : self }
}
