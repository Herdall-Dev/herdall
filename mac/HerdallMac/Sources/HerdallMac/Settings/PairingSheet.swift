import HerdallMacCore
import SwiftUI

struct PairingSheet: View {
    @Environment(MacAppModel.self) private var model
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 16) {
            PairingView()
            HStack {
                Spacer()
                Button(model.newlyPairedDevice == nil ? "Cancel" : "Done") { dismiss() }
                    .keyboardShortcut(model.newlyPairedDevice == nil ? .cancelAction : .defaultAction)
            }
        }
        .padding(20)
        .frame(width: 380)
        .onAppear { model.startPairingSession() }
    }
}

/// The code, its countdown and the result. Also a step of the setup window.
struct PairingView: View {
    @Environment(MacAppModel.self) private var model

    var body: some View {
        VStack(spacing: 14) {
            if let phone = model.newlyPairedDevice {
                Text("\(phone.deviceName) is paired.").font(.headline)
                Text("It can watch. Choose what else it can do in Settings, Phones.")
                    .foregroundStyle(Theme.quiet)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                Text("Scan this with Herdall on your phone").font(.headline)
                if let pairing = model.activePairing {
                    TimelineView(.periodic(from: .now, by: 1)) { context in
                        let isOver = pairing.expiresAtMs <= context.date.ms
                        VStack(spacing: 10) {
                            QRCodeView(payload: pairing.pairingUri).opacity(isOver ? 0.08 : 1)
                            Text(isOver
                                ? "This code is no longer valid."
                                : "Works once, for \(countdownLabel(untilMs: pairing.expiresAtMs, nowMs: context.date.ms))")
                                .foregroundStyle(Theme.quiet)
                                .monospacedDigit()
                        }
                    }
                    HStack {
                        Button("Copy link") { model.copyPairingUri() }
                        Button("New code") { model.startPairingSession() }
                    }
                } else if let problem = model.pairingError {
                    Text(problem).foregroundStyle(Theme.failedText).fixedSize(horizontal: false, vertical: true)
                    Button("Try again") { model.startPairingSession() }
                } else {
                    ProgressView().controlSize(.small).frame(width: 220, height: 220)
                }
            }
        }
        .frame(maxWidth: .infinity)
    }
}
