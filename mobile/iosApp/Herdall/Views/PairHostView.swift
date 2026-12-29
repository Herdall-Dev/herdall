import AVFoundation
import HerdallShared
import SwiftUI
import UIKit

/// Pairs a computer or adds the user's cloud sessions: scan the code, or paste the link. A link that opened the app is only filled in;
/// pairing always takes a scan or a tap.
struct PairHostView: View {
    @Environment(HerdallAppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    @Environment(\.scenePhase) private var scenePhase

    @State private var camera = Camera.current
    @State private var link = ""
    @State private var cameFromLink = false
    @State private var isNotALink = false
    @State private var hasScanned = false

    private enum Camera {
        case asking, ready, off, none

        static var current: Camera {
            guard AVCaptureDevice.default(for: .video) != nil else { return .none }
            return switch AVCaptureDevice.authorizationStatus(for: .video) {
            case .authorized: .ready
            case .notDetermined: .asking
            default: .off
            }
        }
    }

    private var isCloudLink: Bool {
        HerdallAppModel.isCloudLink(link.trimmingCharacters(in: .whitespacesAndNewlines))
    }

    var body: some View {
        NavigationStack {
            Form {
                if let error = model.pairingError, !error.isEmpty { problem(error) }
                if !cameFromLink { scanner }
                linkSection
            }
            .navigationTitle(isCloudLink ? L10n.cloudAdd : L10n.settingsPair)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CloseButton { dismiss() } }
            }
        }
        .presentationDetents([.large])
        .interactiveDismissDisabled(model.pairingBusy)
        // Also while the sheet is already open: the link in a message is the way out without a camera.
        .onChange(of: model.pendingDeepLinkUri, initial: true) { _, pending in
            model.pairingError = nil
            guard let pending, !pending.isEmpty else { return }
            link = pending
            cameFromLink = true
            model.pendingDeepLinkUri = nil
        }
        .task {
            guard camera == .asking, !cameFromLink else { return }
            camera = await AVCaptureDevice.requestAccess(for: .video) ? .ready : .off
        }
        .onChange(of: scenePhase) { _, phase in
            // Back from Settings, where the camera may have been allowed.
            if phase == .active, camera == .off { camera = .current }
        }
        .onChange(of: model.pairingError) { _, error in
            guard let error, !error.isEmpty else { return }
            hasScanned = false
            HerdallHaptics.error()
            AccessibilityNotification.Announcement(HerdallModelsKt.diagnosePairingError(rawMessage: error).title).post()
        }
    }

    // MARK: - Sections

    private var scanner: some View {
        Section {
            Text(L10n.pairText)
            switch camera {
            case .asking, .ready:
                Group {
                    if camera == .ready {
                        QrScannerView(isPaused: model.pairingBusy || hasScanned) { code in
                            guard !hasScanned else { return }
                            hasScanned = true
                            HerdallHaptics.confirm()
                            pair(code)
                        }
                    } else {
                        Color.black
                    }
                }
                .frame(height: 280)
                .overlay {
                    if model.pairingBusy {
                        ProgressView(L10n.pairBusy).tint(.white).foregroundStyle(.white)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                            .background(.black.opacity(0.6))
                    }
                }
                .listRowInsets(EdgeInsets())
                .accessibilityElement(children: .combine)
                .accessibilityLabel(L10n.pairCamera)
            case .off:
                VStack(alignment: .leading, spacing: 4) {
                    Text(L10n.pairCameraOff).fontWeight(.semibold)
                    Text(L10n.pairCameraOffText).font(.subheadline).foregroundStyle(Color.quietText)
                }
                settingsButton
            case .none:
                VStack(alignment: .leading, spacing: 4) {
                    Text(L10n.pairCameraNone).fontWeight(.semibold)
                    Text(L10n.pairCameraNoneText).font(.subheadline).foregroundStyle(Color.quietText)
                }
            }
        } footer: {
            if let name = model.discoveredLanHost, !name.isEmpty {
                Text(L10n.agentsUnpairedFound(name)).foregroundStyle(Color.quietText)
            }
        }
    }

    private var linkSection: some View {
        Section {
            TextField(L10n.pairLink, text: $link, prompt: .placeholder("herdall://pair?\u{2026}"), axis: .vertical)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .keyboardType(.URL)
                .lineLimit(1...4)
                .onChange(of: link) { _, _ in isNotALink = false }
            PasteButton(payloadType: String.self) { strings in
                let text = strings.first?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
                Task { @MainActor in
                    link = text
                    // After the change above has cleared the old message.
                    await Task.yield()
                    isNotALink = !HerdallAppModel.isPairingLink(text)
                }
            }
            .buttonBorderShape(.capsule)
            Button {
                pair(link)
            } label: {
                HStack {
                    Text(model.pairingBusy ? L10n.pairBusy : L10n.pairConnect).fontWeight(.semibold)
                    if model.pairingBusy {
                        Spacer()
                        ProgressView()
                    }
                }
            }
            .disabled(model.pairingBusy || link.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        } header: {
            ListTitle(cameFromLink ? L10n.pairLink : L10n.pairLinkInstead)
        } footer: {
            VStack(alignment: .leading, spacing: 8) {
                if isNotALink { Text(L10n.pairNotALink).foregroundStyle(Color.stateFailed) }
                Text(isCloudLink ? L10n.cloudAddFooter : L10n.pairConnectionFooter).foregroundStyle(Color.quietText)
            }
        }
    }

    private func problem(_ error: String) -> some View {
        let advice = HerdallModelsKt.diagnosePairingError(rawMessage: error)
        return Section {
            SymbolRow(symbol: "exclamationmark.triangle.fill", color: .stateFailed) {
                Text(advice.title).fontWeight(.semibold)
                // The shared text marks commands with backticks.
                Text(advice.guidance.replacingOccurrences(of: "`", with: ""))
                    .font(.subheadline)
                    .foregroundStyle(Color.quietText)
            }
            if advice.suggestOpenSettings { settingsButton }
        }
    }

    private var settingsButton: some View {
        Button(L10n.pairOpenSettings) {
            if let url = URL(string: UIApplication.openSettingsURLString) { openURL(url) }
        }
    }

    private func pair(_ uri: String) {
        model.pairWithUri(uri) { dismiss() }
    }
}

// MARK: - Camera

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
    private var isConfigured = false
    private var paused = false
    private var isStopped = false

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        setupSession()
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
              HerdallAppModel.isPairingLink(value)
        else { return }
        callback(value)
    }
}
