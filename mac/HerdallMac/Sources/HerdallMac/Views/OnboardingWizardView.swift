import AppKit
import HerdallMacCore
import SwiftUI

struct OnboardingWizardView: View {
    @Environment(MacAppModel.self) private var model
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openWindow) private var openWindow

    @State private var step: Int = 0
    @State private var selectedAgents: Set<AgentKind> = Set(AgentKind.allCases)
    @State private var enableBridge: Bool = true
    @State private var enableLoginItem: Bool = true
    @State private var initializedSelection = false
    @State private var copiedLink = false

    var body: some View {
        let palette = MacPalette.forScheme(colorScheme)

        ZStack {
            palette.canvas.ignoresSafeArea()

            VStack(spacing: 0) {
                // Instrument segmented 3-step bar
                HStack(spacing: 6) {
                    ForEach(0..<3, id: \.self) { idx in
                        RoundedRectangle(cornerRadius: 3, style: .continuous)
                            .fill(idx < step ? palette.running : (idx == step ? palette.textPrimary : palette.track))
                            .frame(height: 5)
                            .animation(.spring(duration: 0.3, bounce: 0), value: step)
                    }
                }
                .padding(.horizontal, 30)
                .padding(.top, 22)
                .padding(.bottom, 12)

                Rectangle().fill(palette.hairline).frame(height: 1)

                Group {
                    switch step {
                    case 0:
                        agentsStep(palette: palette)
                    case 1:
                        pairingStep(palette: palette)
                    default:
                        doneStep(palette: palette)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding(.horizontal, 30)
                .padding(.vertical, 20)
            }
        }
        .frame(width: 520, height: 590)
        .task {
            model.startIfNeeded()
            await model.refreshSetupAndDevices()
            if !initializedSelection, let agents = model.setupStatus?.agents {
                initializedSelection = true
                let detected = agents.filter { $0.detected || $0.hooksInstalled }.map(\.agent)
                if !detected.isEmpty {
                    selectedAgents = Set(detected)
                }
            }
        }
        .onDisappear {
            model.stopPairingPolling()
        }
    }

    // MARK: - Step 1: Auto-Detect & Enable Passive Monitoring

    private func agentsStep(palette: MacPalette) -> some View {
        let statuses = model.setupStatus?.agents ?? AgentKind.allCases.map {
            AgentSetupStatus(
                agent: $0,
                displayName: $0.displayName,
                detected: false,
                hooksInstalled: false,
                configPaths: [],
                detectionHint: nil,
                bundleIds: $0.defaultBundleIds
            )
        }

        return VStack(spacing: 18) {
            VStack(spacing: 6) {
                HStack(spacing: 6) {
                    Image(systemName: "waveform.path.ecg")
                        .font(.system(size: 11.5, weight: .semibold))
                    Text("STEP 1 OF 3 · LOCAL HOOKS")
                        .font(.system(size: 11.5, weight: .semibold))
                        .tracking(0.7)
                }
                .foregroundStyle(palette.running)
                .padding(.horizontal, 10)
                .padding(.vertical, 4)
                .background(palette.running.opacity(0.14), in: RoundedRectangle(cornerRadius: 6, style: .continuous))

                Text("Welcome to Herdall")
                    .font(.system(size: 25, weight: .bold))
                    .tracking(-0.5)
                    .foregroundStyle(palette.textPrimary)
                    .padding(.top, 6)

                Text("Watch your coding agents passively from your Mac Menu Bar and phone — zero prompt data leaves your network.")
                    .font(.system(size: 13))
                    .foregroundStyle(palette.textSecondary)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 12)
            }

            ScrollView {
                VStack(spacing: 8) {
                    ForEach(statuses.sorted { ($0.detected ? 0 : 1) < ($1.detected ? 0 : 1) }) { agentStatus in
                        let isOn = selectedAgents.contains(agentStatus.agent)
                        HStack(spacing: 12) {
                            MacAgentTileMark(
                                agent: agentStatus.agent,
                                harnessName: agentStatus.displayName,
                                tint: palette.agentColor(agentStatus.agent),
                                boxSize: 34,
                                iconSize: 18,
                                cornerRadius: 10
                            )

                            VStack(alignment: .leading, spacing: 2) {
                                HStack(spacing: 6) {
                                    Text(agentStatus.displayName)
                                        .font(.system(size: 13.5, weight: .semibold))
                                        .foregroundStyle(palette.textPrimary)
                                    if agentStatus.detected {
                                        Text("Detected")
                                            .font(.system(size: 11, weight: .semibold))
                                            .foregroundStyle(palette.running)
                                            .padding(.horizontal, 7)
                                            .padding(.vertical, 2)
                                            .background(palette.running.opacity(0.14), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                                    }
                                }
                                Text(agentStatus.detectionHint ?? "Hook config ready when you install it")
                                    .font(.system(size: 11.5))
                                    .foregroundStyle(palette.textSecondary)
                            }

                            Spacer()

                            Toggle("", isOn: Binding(
                                get: { isOn },
                                set: { next in
                                    if next { selectedAgents.insert(agentStatus.agent) }
                                    else { selectedAgents.remove(agentStatus.agent) }
                                }
                            ))
                            .toggleStyle(.switch)
                            .labelsHidden()
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 10)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))
                    }
                }
            }
            .frame(maxHeight: 220)

            VStack(spacing: 8) {
                Toggle(isOn: $enableBridge) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text("Enable Mobile Companion Bridge (TLS 1.3)")
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(palette.textPrimary)
                        Text("Stream directly to iPhone or Android over local Wi-Fi or Tailscale.")
                            .font(.system(size: 11))
                            .foregroundStyle(palette.textSecondary)
                    }
                }
                .toggleStyle(.switch)

                if model.daemon.isBundledApp {
                    Toggle(isOn: $enableLoginItem) {
                        Text("Launch Herdall at Login")
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(palette.textPrimary)
                    }
                    .toggleStyle(.switch)
                }
            }
            .padding(14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))

            if let msg = model.setupMessage {
                Text(msg)
                    .font(.system(size: 12))
                    .foregroundStyle(palette.error)
                    .multilineTextAlignment(.center)
            }

            Spacer(minLength: 4)

            VStack(spacing: 8) {
                Button {
                    Task {
                        let ok = await model.applyOnboardingSetup(
                            enabledAgents: Array(selectedAgents),
                            enableBridge: enableBridge,
                            enableLoginItem: enableLoginItem
                        )
                        if ok {
                            withAnimation(.spring(response: 0.4, dampingFraction: 0.85)) {
                                if enableBridge {
                                    step = 1
                                    model.startPairingSession()
                                } else {
                                    step = 2
                                }
                            }
                        }
                    }
                } label: {
                    HStack(spacing: 8) {
                        if model.setupBusy {
                            ProgressView().controlSize(.small)
                        }
                        Text(model.setupBusy ? "Configuring Herdall…" : "Enable Passive Monitoring")
                            .font(.system(size: 14, weight: .semibold))
                    }
                    .foregroundStyle(palette.canvas)
                    .frame(maxWidth: .infinity)
                    .frame(height: 44)
                    .background(palette.textPrimary, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                }
                .disabled(model.setupBusy)
                .buttonStyle(MacInstrumentPressStyle())

                Text("Tip: Restart already-open Claude or Cursor windows once so new hooks activate.")
                    .font(.system(size: 11))
                    .foregroundStyle(palette.textMuted)
            }
        }
    }

    // MARK: - Step 2: Pair Phone with Live Native QR & Instant Confirmation

    private func pairingStep(palette: MacPalette) -> some View {
        let hasTailscale = model.setupStatus?.bridge.hasTailscale ?? false

        return VStack(spacing: 16) {
            VStack(spacing: 6) {
                Text("Pair Your Phone")
                    .font(.system(size: 24, weight: .bold))
                    .foregroundStyle(palette.textPrimary)
                Text("Open Herdall on iPhone or Android and scan this code.")
                    .font(.system(size: 13))
                    .foregroundStyle(palette.textSecondary)
            }

            Spacer(minLength: 4)

            if let paired = model.newlyPairedDevice {
                VStack(spacing: 12) {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.system(size: 62))
                        .foregroundStyle(palette.running)
                        .transition(.scale.combined(with: .opacity))
                    Text("\(paired.deviceName) Connected!")
                        .font(.system(size: 20, weight: .bold))
                        .foregroundStyle(palette.textPrimary)
                    Text("Your phone is now pinned to this Mac over TLS 1.3.")
                        .font(.system(size: 13))
                        .foregroundStyle(palette.textSecondary)
                }
                .padding(.vertical, 32)
            } else if model.pairingBusy {
                VStack(spacing: 12) {
                    ProgressView().controlSize(.large).tint(palette.antigravity)
                    Text("Preparing TLS 1.3 pairing code…")
                        .font(.system(size: 13))
                        .foregroundStyle(palette.textSecondary)
                }
                .padding(.vertical, 40)
            } else if let pair = model.activePairing {
                NativeQRCodeView(payload: pair.pairingUri, size: 204)

                TimelineView(.periodic(from: .now, by: 1)) { ctx in
                    let nowMs = Int64(ctx.date.timeIntervalSince1970 * 1000)
                    Text("Expires in \(MacFormatting.countdown(untilMs: pair.expiresAtMs, nowMs: nowMs)) · Single-use code")
                        .font(.system(size: 12, design: .monospaced))
                        .foregroundStyle(palette.textSecondary)
                }

                HStack(spacing: 10) {
                    Button {
                        model.copyPairingUri()
                        copiedLink = true
                        DispatchQueue.main.asyncAfter(deadline: .now() + 2) { copiedLink = false }
                    } label: {
                        Label(copiedLink ? "Copied!" : "Copy Pairing Link", systemImage: copiedLink ? "checkmark" : "doc.on.doc")
                            .font(.system(size: 12.5, weight: .semibold))
                            .foregroundStyle(palette.textPrimary)
                            .padding(.horizontal, 14)
                            .frame(height: 34)
                            .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                            .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(palette.hairlineStrong, lineWidth: 1))
                    }
                    .buttonStyle(MacInstrumentPressStyle())

                    Button {
                        model.startPairingSession()
                    } label: {
                        Label("Refresh QR", systemImage: "arrow.clockwise")
                            .font(.system(size: 12.5, weight: .semibold))
                            .foregroundStyle(palette.textSecondary)
                            .padding(.horizontal, 14)
                            .frame(height: 34)
                            .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                            .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))
                    }
                    .buttonStyle(MacInstrumentPressStyle())
                }
            } else if let err = model.pairingError {
                VStack(spacing: 10) {
                    Image(systemName: "exclamationmark.triangle.fill")
                        .font(.system(size: 32))
                        .foregroundStyle(palette.error)
                    Text(err)
                        .font(.system(size: 12.5))
                        .foregroundStyle(palette.error)
                        .multilineTextAlignment(.center)
                    Button("Try Again") { model.startPairingSession() }
                        .buttonStyle(.borderedProminent)
                }
            }

            // Network readiness badge
            HStack(spacing: 8) {
                Image(systemName: hasTailscale ? "checkmark.shield.fill" : "wifi")
                    .foregroundStyle(hasTailscale ? palette.running : palette.antigravity)
                Text(hasTailscale
                    ? "LAN + Tailscale ready — works at home and away."
                    : "Same Wi-Fi ready · Install Tailscale for away-from-home access.")
                    .font(.system(size: 11.5))
                    .foregroundStyle(palette.textSecondary)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 8)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(palette.hairline, lineWidth: 1))

            Spacer(minLength: 4)

            HStack {
                Button("Back") {
                    model.stopPairingPolling()
                    withAnimation { step = 0 }
                }
                .buttonStyle(.plain)
                .foregroundStyle(palette.textSecondary)

                Spacer()

                Button {
                    model.stopPairingPolling()
                    withAnimation { step = 2 }
                } label: {
                    Text(model.newlyPairedDevice != nil ? "Continue" : "Skip for now")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundStyle(model.newlyPairedDevice != nil ? palette.canvas : palette.textPrimary)
                        .padding(.horizontal, 22)
                        .frame(height: 38)
                        .background(
                            model.newlyPairedDevice != nil ? palette.textPrimary : palette.surface,
                            in: RoundedRectangle(cornerRadius: 9, style: .continuous)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 9, style: .continuous)
                                .strokeBorder(model.newlyPairedDevice != nil ? Color.clear : palette.hairlineStrong, lineWidth: 1)
                        )
                }
                .buttonStyle(MacInstrumentPressStyle())
            }
        }
    }

    // MARK: - Step 3: Ready in Menu Bar

    private func doneStep(palette: MacPalette) -> some View {
        VStack(spacing: 18) {
            Spacer()

            Image(systemName: "menubar.arrow.up.rectangle")
                .font(.system(size: 38, weight: .medium))
                .foregroundStyle(palette.running)
                .frame(width: 76, height: 76)
                .background(palette.running.opacity(0.14), in: RoundedRectangle(cornerRadius: 16, style: .continuous))

            Text("Herdall is Ready")
                .font(.system(size: 26, weight: .bold))
                .tracking(-0.5)
                .foregroundStyle(palette.textPrimary)

            Text("Click the Herdall icon in your top Menu Bar anytime to view live telemetry, pair another phone, or pop out the floating Mini HUD.")
                .font(.system(size: 13.5))
                .foregroundStyle(palette.textSecondary)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 20)

            HStack(spacing: 12) {
                Button {
                    model.hasCompletedOnboarding = true
                    model.openFloatingHud()
                    dismiss()
                } label: {
                    Label("Open Floating HUD", systemImage: "pip.enter")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                        .padding(.horizontal, 18)
                        .frame(height: 40)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(palette.hairlineStrong, lineWidth: 1))
                }
                .buttonStyle(MacInstrumentPressStyle())

                Button {
                    model.hasCompletedOnboarding = true
                    dismiss()
                } label: {
                    Text("Done")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundStyle(palette.canvas)
                        .padding(.horizontal, 28)
                        .frame(height: 40)
                        .background(palette.textPrimary, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                }
                .buttonStyle(MacInstrumentPressStyle())
            }
            .padding(.top, 8)

            Spacer()
        }
    }
}
