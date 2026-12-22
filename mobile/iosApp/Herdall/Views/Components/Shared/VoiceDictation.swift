import AVFoundation
import Speech
import SwiftUI

// MARK: - Phase 4A: On-Device iOS Voice Dictation (Zero Cloud API)

@MainActor
final class IosVoiceDictator: ObservableObject {
    @Published var isListening = false
    @Published var errorMessage: String? = nil

    private let audioEngine = AVAudioEngine()
    private var recognitionRequest: SFSpeechAudioBufferRecognitionRequest?
    private var recognitionTask: SFSpeechRecognitionTask?
    private var hasInstalledTap = false

    func toggle(currentText: String = "", onTranscript: @escaping (String) -> Void) {
        if isListening {
            stop()
            return
        }
        errorMessage = nil
        let basePrefix = currentText.trimmingCharacters(in: .whitespacesAndNewlines)
        SFSpeechRecognizer.requestAuthorization { [weak self] status in
            Task { @MainActor [weak self] in
                guard let self else { return }
                guard status == .authorized else {
                    self.errorMessage = "Enable Speech Recognition in Settings to dictate."
                    return
                }
                let micGranted = await AVAudioApplication.requestRecordPermission()
                guard micGranted else {
                    self.errorMessage = "Enable Microphone access in Settings to dictate."
                    return
                }
                self.beginListening(basePrefix: basePrefix, onTranscript: onTranscript)
            }
        }
    }

    private func beginListening(basePrefix: String, onTranscript: @escaping (String) -> Void) {
        stop()
        guard let recognizer = SFSpeechRecognizer(), recognizer.isAvailable else {
            errorMessage = "On-device speech recognition is unavailable."
            return
        }
        guard recognizer.supportsOnDeviceRecognition else {
            errorMessage = "On-device dictation isn't installed for this language. Enable offline Dictation in iOS Settings → Keyboard, or type your note."
            return
        }
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(.record, mode: .measurement, options: .duckOthers)
            try session.setActive(true, options: .notifyOthersOnDeactivation)
        } catch {
            errorMessage = "Microphone unavailable."
            return
        }

        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = true
        request.requiresOnDeviceRecognition = true
        recognitionRequest = request

        let inputNode = audioEngine.inputNode
        let format = inputNode.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else {
            stop()
            errorMessage = "Audio input format unavailable."
            return
        }
        inputNode.removeTap(onBus: 0)
        inputNode.installTap(onBus: 0, bufferSize: 1024, format: format) { [weak request] buffer, _ in
            request?.append(buffer)
        }
        hasInstalledTap = true

        audioEngine.prepare()
        do {
            try audioEngine.start()
            isListening = true
        } catch {
            stop()
            errorMessage = "Could not start microphone."
            return
        }

        recognitionTask = recognizer.recognitionTask(with: request) { [weak self] result, error in
            Task { @MainActor [weak self] in
                if let text = result?.bestTranscription.formattedString, !text.isEmpty {
                    let combined = basePrefix.isEmpty ? text : "\(basePrefix) \(text)"
                    onTranscript(combined)
                }
                if error != nil || (result?.isFinal == true) {
                    self?.stop()
                }
            }
        }
    }

    func stop() {
        if audioEngine.isRunning {
            audioEngine.stop()
        }
        if hasInstalledTap {
            audioEngine.inputNode.removeTap(onBus: 0)
            hasInstalledTap = false
        }
        recognitionRequest?.endAudio()
        recognitionRequest = nil
        recognitionTask?.cancel()
        recognitionTask = nil
        if isListening {
            try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        }
        isListening = false
    }
}

/// Shared 44×44 pt on-device voice dictation toggle button used across Gate, Steer, and Screenshot Annotator.
struct VoiceDictationButton: View {
    @ObservedObject var voice: IosVoiceDictator
    let currentText: String
    let palette: HerdallPalette
    let onTranscript: (String) -> Void

    var body: some View {
        Button {
            HerdallHaptics.tick()
            voice.toggle(currentText: currentText, onTranscript: onTranscript)
        } label: {
            Image(systemName: voice.isListening ? "waveform.circle.fill" : "mic.fill")
                // fixed-size glyph: the mic icon is centred in a fixed 44 pt square button.
                .font(.system(size: 17, weight: .semibold))
                .foregroundStyle(voice.isListening ? palette.error : palette.antigravity)
                .frame(width: 44, height: 44)
                .background(
                    (voice.isListening ? palette.error : palette.antigravity).opacity(palette.pillTintOpacity),
                    in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                )
        }
        .accessibilityLabel(voice.isListening ? L10n.steerVoiceStop : L10n.steerVoiceStart)
    }
}

