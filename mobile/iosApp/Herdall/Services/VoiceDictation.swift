import AVFoundation
import Speech
import SwiftUI

/// Dictation on the device only. When offline recognition is missing it says so and never falls back
/// to a speech service.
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
                    self.errorMessage = L10n.voiceNoSpeech
                    return
                }
                let micGranted = await AVAudioApplication.requestRecordPermission()
                guard micGranted else {
                    self.errorMessage = L10n.voiceNoMicrophone
                    return
                }
                self.beginListening(basePrefix: basePrefix, onTranscript: onTranscript)
            }
        }
    }

    private func beginListening(basePrefix: String, onTranscript: @escaping (String) -> Void) {
        stop()
        guard let recognizer = SFSpeechRecognizer(), recognizer.isAvailable else {
            errorMessage = L10n.voiceUnavailable
            return
        }
        guard recognizer.supportsOnDeviceRecognition else {
            errorMessage = L10n.voiceNotInstalled
            return
        }
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(.record, mode: .measurement, options: .duckOthers)
            try session.setActive(true, options: .notifyOthersOnDeactivation)
        } catch {
            errorMessage = L10n.voiceBusy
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
            errorMessage = L10n.voiceBusy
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
            errorMessage = L10n.voiceBusy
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
