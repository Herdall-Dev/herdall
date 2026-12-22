import HerdallShared
import SwiftUI

struct HostFleetSheet: View {
    let hosts: [PairedHostConfig]
    let activeHostId: String?
    let connectionState: ConnectionState
    let palette: HerdallPalette
    let onSelectHost: (String) -> Void
    let onUnpairHost: (String) -> Void
    let onPairAnother: () -> Void
    let onOpenSettings: () -> Void

    @Environment(\.dismiss) private var dismiss
    @State private var hostPendingUnpair: PairedHostConfig? = nil
    /// The host icon column grows with its scaled glyph so host names stay aligned.
    @ScaledMetric(relativeTo: .body) private var hostIconColumn: CGFloat = 22

    var body: some View {
        NavigationStack {
            ZStack {
                palette.canvas.ignoresSafeArea()

                ScrollView {
                    VStack(alignment: .leading, spacing: 14) {
                        HStack {
                            Text("PAIRED HOSTS")
                                .herdallText(.label, weight: .bold, design: .monospaced)
                                .tracking(0.8)
                                .foregroundStyle(palette.textMuted)
                            Spacer()
                            Text("\(hosts.count) \(hosts.count == 1 ? "host" : "hosts")")
                                .herdallText(.label, weight: .semibold, design: .monospaced)
                                .foregroundStyle(palette.textSecondary)
                        }

                        VStack(spacing: 8) {
                            ForEach(hosts, id: \.hostId) { host in
                                let isActive = host.hostId == activeHostId
                                hostRow(host: host, isActive: isActive)
                            }
                        }

                        Rectangle()
                            .fill(palette.hairline)
                            .frame(height: 1)
                            .padding(.vertical, 4)

                        Button {
                            HerdallHaptics.tick()
                            dismiss()
                            onPairAnother()
                        } label: {
                            HStack(spacing: 8) {
                                Image(systemName: "plus")
                                    .herdallText(.body, weight: .semibold)
                                Text("Pair Another Host (Mac or VPS)")
                                    .herdallText(.subheadline, weight: .semibold)
                                    .multilineTextAlignment(.center)
                            }
                            .foregroundStyle(palette.canvas)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 10)
                            .frame(maxWidth: .infinity)
                            .frame(minHeight: 46)
                            .background(palette.textPrimary, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                        }
                        .buttonStyle(InstrumentPressStyle())

                        Button {
                            HerdallHaptics.tick()
                            dismiss()
                            onOpenSettings()
                        } label: {
                            HStack(spacing: 8) {
                                Image(systemName: "slider.horizontal.3")
                                    .herdallText(.body, weight: .medium)
                                Text("Host & App Settings")
                                    .herdallText(.subheadline, weight: .medium)
                                    .multilineTextAlignment(.center)
                            }
                            .foregroundStyle(palette.textPrimary)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 10)
                            .frame(maxWidth: .infinity)
                            .frame(minHeight: 46)
                            .background(palette.surface, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 12, style: .continuous)
                                    .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                            )
                        }
                        .buttonStyle(InstrumentPressStyle())
                    }
                    .padding(.horizontal, 20)
                    .padding(.vertical, 16)
                }
            }
            .navigationTitle("Switch Host")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Done") { dismiss() }
                }
            }
            .alert(
                "Unpair \(hostPendingUnpair?.hostName ?? "Host")?",
                isPresented: Binding(
                    get: { hostPendingUnpair != nil },
                    set: { if !$0 { hostPendingUnpair = nil } }
                )
            ) {
                Button("Unpair", role: .destructive) {
                    if let target = hostPendingUnpair {
                        hostPendingUnpair = nil
                        onUnpairHost(target.hostId)
                    }
                }
                Button("Cancel", role: .cancel) {
                    hostPendingUnpair = nil
                }
            } message: {
                Text("This device will stop receiving live updates and push alerts from \(hostPendingUnpair?.hostName ?? "this host").")
            }
        }
    }

    private func hostRow(host: PairedHostConfig, isActive: Bool) -> some View {
        let status = activeStatusBadge(host: host, isActive: isActive)
        return HStack(spacing: 0) {
            Button {
                HerdallHaptics.tick()
                onSelectHost(host.hostId)
                dismiss()
            } label: {
                HStack(spacing: 12) {
                    Image(systemName: host.isRelayOnly ? "server.rack" : "desktopcomputer")
                        .herdallText(.subheadline, weight: .medium)
                        .foregroundStyle(isActive ? palette.antigravity : palette.textSecondary)
                        .frame(width: hostIconColumn)

                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 6) {
                            Circle()
                                .fill(status.dot)
                                .frame(width: 7, height: 7)
                            Text(host.hostName)
                                .herdallText(.subheadline, weight: .semibold)
                                .foregroundStyle(palette.textPrimary)
                                .lineLimit(1)
                            Text(status.label)
                                .herdallText(.caption, weight: .semibold, design: .monospaced)
                                .foregroundStyle(isActive ? status.dot : palette.textMuted)
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(palette.canvas.opacity(0.75), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                        }

                        Text("\(host.endpointDisplay) · \(host.shortFingerprint)…")
                            .herdallText(.label, design: .monospaced)
                            .foregroundStyle(palette.textMuted)
                            .lineLimit(1)
                    }

                    Spacer(minLength: 4)

                    if isActive {
                        Image(systemName: "checkmark")
                            .herdallText(.body, weight: .bold)
                            .foregroundStyle(palette.antigravity)
                    }
                }
                .padding(.leading, 14)
                .padding(.trailing, 8)
                .padding(.vertical, 12)
                .frame(minHeight: 60)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Button {
                HerdallHaptics.tick()
                hostPendingUnpair = host
            } label: {
                Image(systemName: "trash")
                    // fixed-size glyph: the trash icon is centred in a fixed 44 pt square button.
                    .font(.system(size: 14, weight: .medium))
                    .foregroundStyle(palette.textMuted)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Unpair \(host.hostName)")
        }
        .background(
            isActive ? palette.surfaceElevated : palette.surface,
            in: RoundedRectangle(cornerRadius: 14, style: .continuous)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .strokeBorder(isActive ? palette.antigravity.opacity(0.45) : palette.hairline, lineWidth: 1)
        )
    }

    private func activeStatusBadge(host: PairedHostConfig, isActive: Bool) -> (label: String, dot: Color) {
        if !isActive {
            return (host.hasRelay ? "STANDBY · RELAY" : "STANDBY · LAN", palette.textMuted)
        }
        switch onEnum(of: connectionState) {
        case .connected(let c):
            return (c.transport.label.uppercased(), palette.running)
        case .hostOffline:
            return ("OFFLINE", palette.textMuted)
        case .connecting:
            return ("CONNECTING", palette.waiting)
        case .reconnecting:
            return ("RETRY", palette.waiting)
        case .revoked:
            return ("REVOKED", palette.error)
        case .unpaired:
            return ("STANDBY", palette.textMuted)
        }
    }
}

