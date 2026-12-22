import AVFoundation
import HerdallShared
import SwiftUI
import UIKit

struct PairHostView: View {
    @Environment(HerdallAppModel.self) private var model
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.dismiss) private var dismiss

    @State private var manualUri: String = ""
    @State private var scannedOnce: Bool = false
    @State private var copiedPairingUri: String? = nil
    @State private var showUnpairConfirm: Bool = false

    var body: some View {
        let palette = HerdallPalette.forScheme(colorScheme)

        NavigationStack {
            ZStack {
                palette.canvas.ignoresSafeArea()

                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        if let host = model.pairedHost {
                            pairedHostSection(host: host, palette: palette)
                            hairline(palette)
                        }

                        if model.pairedHost != nil || model.isDemoMode {
                            featuresSection(palette: palette)
                            hairline(palette)
                        }

                        scannerSection(palette: palette)
                        hairline(palette)
                        manualUriSection(palette: palette)

                        if let err = model.pairingError, !err.isEmpty {
                            let advice = HerdallModelsKt.diagnosePairingError(rawMessage: err)
                            VStack(alignment: .leading, spacing: 6) {
                                HStack(spacing: 7) {
                                    Image(systemName: "exclamationmark.triangle.fill")
                                        .herdallText(.bodySmall, weight: .semibold)
                                        .foregroundStyle(palette.error)
                                    Text(advice.title)
                                        .herdallText(.body, weight: .semibold)
                                        .foregroundStyle(palette.error)
                                }
                                Text(advice.guidance)
                                    .herdallText(.bodySmall)
                                    .foregroundStyle(palette.textSecondary)
                                    .lineSpacing(3)
                                if advice.suggestOpenSettings, let url = URL(string: UIApplication.openSettingsURLString) {
                                    Button("Open Settings") {
                                        UIApplication.shared.open(url)
                                    }
                                    .herdallText(.bodySmall, weight: .semibold)
                                    .foregroundStyle(palette.antigravity)
                                    .padding(.top, 2)
                                }
                            }
                            .padding(14)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(palette.error.opacity(0.09), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 12, style: .continuous)
                                    .strokeBorder(palette.error.opacity(0.32), lineWidth: 1)
                            )
                            .padding(.horizontal, 16)
                            .padding(.top, 14)
                        }
                    }
                    .padding(.bottom, 28)
                }
            }
            .navigationTitle((model.pairedHost != nil || model.isDemoMode) ? L10n.pairTitlePaired : L10n.pairTitleUnpaired)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.commonClose) { dismiss() }
                }
            }
            .onAppear {
                if let pending = model.pendingDeepLinkUri, !pending.isEmpty {
                    manualUri = pending
                } else if UIPasteboard.general.hasStrings,
                          let raw = UIPasteboard.general.string?.trimmingCharacters(in: .whitespacesAndNewlines),
                          raw.hasPrefix("herdall://pair?")
                {
                    copiedPairingUri = raw
                }
            }
            .onChange(of: model.pairingError) { _, nextErr in
                if nextErr != nil {
                    scannedOnce = false
                }
            }
        }
    }

    private func hairline(_ palette: HerdallPalette) -> some View {
        Rectangle()
            .fill(palette.hairline)
            .frame(height: 1)
    }

    private func pairedHostSection(host: PairedHostConfig, palette: HerdallPalette) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                HStack(spacing: 6) {
                    Image(systemName: "checkmark.shield.fill")
                        .herdallText(.label, weight: .semibold)
                    Text("PAIRED HOST")
                        .herdallText(.label, weight: .bold, design: .monospaced)
                        .tracking(0.6)
                }
                .foregroundStyle(palette.running)
                .padding(.horizontal, 8)
                .padding(.vertical, 4)
                .background(palette.running.opacity(0.13), in: RoundedRectangle(cornerRadius: 6, style: .continuous))

                Spacer()

                Text(host.isRelayOnly ? "VPS · E2EE RELAY" : (host.hasRelay ? "E2EE RELAY · TLS 1.3" : "TLS 1.3 PINNED"))
                    .herdallText(.label, weight: .semibold, design: .monospaced)
                    .foregroundStyle(palette.textMuted)
            }

            Text(host.hostName)
                .herdallText(.headline, weight: .bold)
                .tracking(-0.4)
                .foregroundStyle(palette.textPrimary)

            VStack(alignment: .leading, spacing: 5) {
                Text("ENDPOINTS  \(host.endpointDisplay)")
                    .herdallText(.counter, design: .monospaced)
                    .foregroundStyle(palette.textSecondary)
                Text("SHA-256    \(host.shortFingerprint)…")
                    .herdallText(.counter, design: .monospaced)
                    .foregroundStyle(palette.textMuted)
                Text("DEVICE ID  \(host.deviceId)")
                    .herdallText(.counter, design: .monospaced)
                    .foregroundStyle(palette.textMuted)
            }

            Button {
                showUnpairConfirm = true
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "trash")
                        .herdallText(.bodySmall, weight: .semibold)
                    Text(model.pairedHosts.count > 1 ? "Unpair \(host.hostName)" : "Unpair This Device")
                        .herdallText(.bodySmall, weight: .semibold)
                }
                .multilineTextAlignment(.center)
                .foregroundStyle(palette.error)
                .padding(.horizontal, 12)
                .padding(.vertical, 10)
                .frame(maxWidth: .infinity)
                .frame(minHeight: 44)
                .background(palette.error.opacity(0.11), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .strokeBorder(palette.error.opacity(0.34), lineWidth: 1)
                )
            }
            .buttonStyle(InstrumentPressStyle())
            .alert("Unpair \(host.hostName)?", isPresented: $showUnpairConfirm) {
                Button("Unpair Device", role: .destructive) {
                    model.unpair()
                    dismiss()
                }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("This device will stop receiving live session updates and push alerts from \(host.hostName) until you pair again.")
            }
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 18)
    }

    private func featuresSection(palette: HerdallPalette) -> some View {
        @Bindable var m = model
        let caps = model.hostCapabilities
        let approvalStatusText: String = {
            if model.isDemoMode { return L10n.pairApprovalDemo }
            if caps.canApprove { return L10n.pairApprovalAuthorized }
            if caps.gateEnabled { return L10n.pairApprovalEnableOnComputer }
            return L10n.pairApprovalOff
        }()
        let approvalStatusColor: Color = (model.isDemoMode || caps.canApprove) ? palette.running : palette.waiting

        return VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(L10n.settingsSectionTitle)
                    .herdallText(.label, weight: .semibold)
                    .tracking(0.8)
                    .foregroundStyle(palette.textMuted)
                Spacer()
                Button {
                    HerdallHaptics.tick()
                    model.showFlightLog = true
                    dismiss()
                } label: {
                    HStack(spacing: 4) {
                        Image(systemName: "chart.bar.xaxis")
                            .herdallText(.label, weight: .semibold)
                        Text(L10n.settingsViewActivity)
                            .herdallText(.bodySmall, weight: .semibold)
                    }
                    .foregroundStyle(palette.antigravity)
                }
            }

            VStack(spacing: 12) {
                Toggle(isOn: $m.showRunway) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(L10n.settingsUsageLimitsTitle)
                            .herdallText(.subheadline, weight: .semibold)
                            .foregroundStyle(palette.textPrimary)
                        Text(L10n.settingsUsageLimitsSubtitle)
                            .herdallText(.bodySmall)
                            .foregroundStyle(palette.textSecondary)
                    }
                }
                .tint(palette.running)

                Divider().overlay(palette.hairline)

                Toggle(isOn: $m.showIdleFlightLog) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(L10n.settingsDailyActivityTitle)
                            .herdallText(.subheadline, weight: .semibold)
                            .foregroundStyle(palette.textPrimary)
                        Text(L10n.settingsDailyActivitySubtitle)
                            .herdallText(.bodySmall)
                            .foregroundStyle(palette.textSecondary)
                    }
                }
                .tint(palette.running)

                Divider().overlay(palette.hairline)

                Toggle(isOn: $m.showHandoffPrompts) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(L10n.settingsHandoffTitle)
                            .herdallText(.subheadline, weight: .semibold)
                            .foregroundStyle(palette.textPrimary)
                        Text(L10n.settingsHandoffSubtitle)
                            .herdallText(.bodySmall)
                            .foregroundStyle(palette.textSecondary)
                    }
                }
                .tint(palette.running)

                Divider().overlay(palette.hairline)

                VStack(alignment: .leading, spacing: 6) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(L10n.settingsRemoteApprovalsTitle)
                            .herdallText(.subheadline, weight: .semibold)
                            .foregroundStyle(palette.textPrimary)
                        Text(L10n.settingsRemoteApprovalsSubtitle)
                            .herdallText(.bodySmall)
                            .foregroundStyle(palette.textSecondary)
                    }

                    HStack(spacing: 6) {
                        Circle()
                            .fill(approvalStatusColor)
                            .frame(width: 6.5, height: 6.5)
                        Text(approvalStatusText)
                            .herdallText(.label, weight: .semibold, design: .monospaced)
                            .foregroundStyle(approvalStatusColor)
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 3)
                    .background(approvalStatusColor.opacity(0.13), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                }
            }
            .padding(14)
            .background(palette.surface, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .strokeBorder(palette.hairline, lineWidth: 1)
            )
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 18)
    }

    private func scannerSection(palette: HerdallPalette) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("QR CODE SCANNER")
                .herdallText(.label)
                .tracking(0.8)
                .foregroundStyle(palette.textMuted)

            Text(L10n.pairScannerHint)
                .herdallText(.bodySmall)
                .foregroundStyle(palette.textSecondary)
                .lineSpacing(3)
                .fixedSize(horizontal: false, vertical: true)

            if AVCaptureDevice.default(for: .video) != nil {
                QrScannerView(isPaused: model.pairingBusy || scannedOnce) { code in
                    guard !scannedOnce else { return }
                    scannedOnce = true
                    manualUri = code
                    model.pairWithUri(code) {
                        dismiss()
                    }
                }
                .frame(height: 224)
                .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                        .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                )
            } else {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 8) {
                        Image(systemName: "camera.viewfinder")
                            .herdallText(.headline)
                            .foregroundStyle(palette.textMuted)
                        Text("Camera unavailable")
                            .herdallText(.body, weight: .semibold)
                            .foregroundStyle(palette.textPrimary)
                    }
                    Text(L10n.pairCameraUnavailableHint)
                        .herdallText(.bodySmall)
                        .foregroundStyle(palette.textSecondary)
                        .lineSpacing(3)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(14)
                .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .strokeBorder(palette.hairline, lineWidth: 1)
                )
            }
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 18)
    }

    private func manualUriSection(palette: HerdallPalette) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("MANUAL PAIRING URI")
                    .herdallText(.label, weight: .semibold)
                    .tracking(0.8)
                    .foregroundStyle(palette.textMuted)
                Spacer()
                Button("Paste") {
                    if let text = UIPasteboard.general.string {
                        manualUri = text.trimmingCharacters(in: .whitespacesAndNewlines)
                    }
                }
                .herdallText(.bodySmall, weight: .semibold)
                .foregroundStyle(palette.antigravity)
                .frame(minHeight: 36)
            }

            if let copied = copiedPairingUri, copied != manualUri.trimmingCharacters(in: .whitespacesAndNewlines) {
                Button {
                    manualUri = copied
                    copiedPairingUri = nil
                    model.pairWithUri(copied) {
                        dismiss()
                    }
                } label: {
                    Label(L10n.pairUseCopiedLink, systemImage: "doc.on.clipboard")
                        .herdallText(.bodySmall, weight: .semibold)
                        .foregroundStyle(palette.antigravity)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        .frame(minHeight: 38)
                        .background(palette.antigravity.opacity(0.13), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 9, style: .continuous)
                                .strokeBorder(palette.antigravity.opacity(0.36), lineWidth: 1)
                        )
                }
                .buttonStyle(InstrumentPressStyle())
            }

            TextField("herdall://pair?v=1&h=…", text: $manualUri, axis: .vertical)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .herdallText(.code, design: .monospaced)
                .lineLimit(3...5)
                .padding(12)
                .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                )

            Button {
                scannedOnce = false
                model.pairWithUri(manualUri) {
                    dismiss()
                }
            } label: {
                HStack(spacing: 8) {
                    if model.pairingBusy {
                        ProgressView().tint(palette.canvas)
                    }
                    Text(model.pairingBusy ? "Exchanging Keys & Pairing…" : "Connect Securely")
                        .herdallText(.subheadline, weight: .semibold)
                }
                .multilineTextAlignment(.center)
                .foregroundStyle(palette.canvas)
                .padding(.horizontal, 12)
                .padding(.vertical, 12)
                .frame(maxWidth: .infinity)
                .frame(minHeight: 48)
                .background(palette.textPrimary, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            }
            .disabled(model.pairingBusy || manualUri.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            .opacity(model.pairingBusy || manualUri.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? 0.45 : 1.0)
            .buttonStyle(InstrumentPressStyle())
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 18)
    }
}

private struct QrScannerView: UIViewControllerRepresentable {
    let isPaused: Bool
    let onCodeScanned: (String) -> Void

    func makeUIViewController(context: Context) -> QrScannerViewController {
        let vc = QrScannerViewController()
        vc.onCodeScanned = onCodeScanned
        return vc
    }

    func updateUIViewController(_ uiViewController: QrScannerViewController, context: Context) {
        uiViewController.onCodeScanned = onCodeScanned
        uiViewController.setPaused(isPaused)
    }

    static func dismantleUIViewController(_ uiViewController: QrScannerViewController, coordinator: ()) {
        uiViewController.stopSession()
    }
}

private final class QrScannerViewController: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    var onCodeScanned: ((String) -> Void)?

    private let session = AVCaptureSession()
    private let sessionQueue = DispatchQueue(label: "dev.herdall.ios.qr-camera")
    private var previewLayer: AVCaptureVideoPreviewLayer?
    private var metadataOutput: AVCaptureMetadataOutput?
    private var statusLabel: UILabel?
    private var isConfigured = false
    private var paused = false
    private var isStopped = false

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        configureCaptureIfAuthorized()
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        previewLayer?.frame = view.bounds
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        stopSession()
    }

    func setPaused(_ paused: Bool) {
        sessionQueue.async { [weak self] in
            guard let self else { return }
            self.paused = paused
            guard self.isConfigured, !self.isStopped else { return }
            if paused, self.session.isRunning {
                self.session.stopRunning()
            } else if !paused, !self.session.isRunning {
                self.session.startRunning()
            }
        }
    }

    func stopSession() {
        onCodeScanned = nil
        sessionQueue.async { [weak self] in
            guard let self else { return }
            self.isStopped = true
            self.metadataOutput?.setMetadataObjectsDelegate(nil, queue: nil)
            if self.session.isRunning {
                self.session.stopRunning()
            }
        }
    }

    private func configureCaptureIfAuthorized() {
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized:
            setupSession()
        case .notDetermined:
            AVCaptureDevice.requestAccess(for: .video) { [weak self] granted in
                DispatchQueue.main.async {
                    if granted {
                        self?.setupSession()
                    } else {
                        self?.showFallbackLabel("Camera permission denied.\nEnable Camera access in Settings or paste the URI below.")
                    }
                }
            }
        default:
            showFallbackLabel("Camera permission denied.\nEnable Camera access in Settings or paste the URI below.")
        }
    }

    private func showFallbackLabel(_ text: String) {
        guard statusLabel == nil else { return }
        let label = UILabel()
        label.text = text
        label.textColor = .secondaryLabel
        label.font = UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .systemFont(ofSize: 13, weight: .medium))
        label.adjustsFontForContentSizeCategory = true
        label.textAlignment = .center
        label.numberOfLines = 0
        label.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(label)
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
            label.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
            label.centerYAnchor.constraint(equalTo: view.centerYAnchor),
        ])
        statusLabel = label
    }

    private func setupSession() {
        sessionQueue.async { [weak self] in
            guard let self, !self.isConfigured, !self.isStopped else { return }
            guard let device = AVCaptureDevice.default(for: .video),
                  let input = try? AVCaptureDeviceInput(device: device),
                  self.session.canAddInput(input)
            else { return }

            let output = AVCaptureMetadataOutput()
            guard self.session.canAddOutput(output) else { return }

            self.session.beginConfiguration()
            self.session.addInput(input)
            self.session.addOutput(output)
            output.setMetadataObjectsDelegate(self, queue: DispatchQueue.main)
            output.metadataObjectTypes = [.qr]
            self.session.commitConfiguration()
            self.metadataOutput = output
            self.isConfigured = true

            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                let layer = AVCaptureVideoPreviewLayer(session: self.session)
                layer.videoGravity = .resizeAspectFill
                layer.frame = self.view.bounds
                self.view.layer.addSublayer(layer)
                self.previewLayer = layer
            }

            if !self.paused && !self.isStopped {
                self.session.startRunning()
            }
        }
    }

    func metadataOutput(
        _ output: AVCaptureMetadataOutput,
        didOutput metadataObjects: [AVMetadataObject],
        from connection: AVCaptureConnection
    ) {
        guard let callback = onCodeScanned,
              let obj = metadataObjects.first as? AVMetadataMachineReadableCodeObject,
              obj.type == .qr,
              let value = obj.stringValue,
              value.hasPrefix("herdall://pair?")
        else { return }
        callback(value)
    }
}
