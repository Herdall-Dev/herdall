import HerdallShared
import PhotosUI
import SwiftUI

enum SteerSheetMode: String, Identifiable, Hashable {
    case replyIdle
    case noteNow
    case afterStep
    case pause
    case handoff

    var id: String { rawValue }
}

/// Phase 3 Unified `Steer` (`Yönlendir`) composer (F06):
/// Consolidates mid-flight redirect (`Now`), queued follow-up (`After step`), Safe Brake (`Pause`),
/// and Guided 4-step `Hand off` into one sheet with explicit mode tabs and shared on-device dictation.
struct UnifiedSteerSheet: View {
    let session: SessionSnapshot
    let initialMode: SteerSheetMode
    let canSteer: Bool
    let isBusy: Bool
    let inboxEnabled: Bool
    let inboxBusy: Bool
    let showHandoff: Bool
    let handoffResponse: HandoffResponse?
    let handoffBusy: Bool
    let handoffError: String?
    let remoteHandoffEnabled: Bool
    let remoteIdleReplyEnabled: Bool
    let palette: HerdallPalette
    let onSendNote: (SteeringMode, String) -> Void
    let onReplyIdleSession: (String) -> Void
    let onCancelQueued: () -> Void
    let onRequestBrake: (String?) -> Void
    let onUploadImageData: (Data, String?) -> Void
    let onRequestHandoff: (AgentKind?) -> Void
    let onLaunchPlanMode: (AgentKind) -> Void
    let onClose: () -> Void

    @State private var activeMode: SteerSheetMode
    @State private var noteText = ""
    @State private var pauseReason = ""
    @State private var pickedPhoto: PhotosPickerItem?
    @StateObject private var voice = IosVoiceDictator()

    init(
        session: SessionSnapshot,
        initialMode: SteerSheetMode,
        canSteer: Bool,
        isBusy: Bool,
        inboxEnabled: Bool,
        inboxBusy: Bool,
        showHandoff: Bool,
        handoffResponse: HandoffResponse?,
        handoffBusy: Bool,
        handoffError: String?,
        remoteHandoffEnabled: Bool,
        remoteIdleReplyEnabled: Bool = false,
        palette: HerdallPalette,
        onSendNote: @escaping (SteeringMode, String) -> Void,
        onReplyIdleSession: @escaping (String) -> Void = { _ in },
        onCancelQueued: @escaping () -> Void,
        onRequestBrake: @escaping (String?) -> Void,
        onUploadImageData: @escaping (Data, String?) -> Void,
        onRequestHandoff: @escaping (AgentKind?) -> Void,
        onLaunchPlanMode: @escaping (AgentKind) -> Void,
        onClose: @escaping () -> Void
    ) {
        self.session = session
        self.initialMode = initialMode
        self.canSteer = canSteer
        self.isBusy = isBusy
        self.inboxEnabled = inboxEnabled
        self.inboxBusy = inboxBusy
        self.showHandoff = showHandoff
        self.handoffResponse = handoffResponse
        self.handoffBusy = handoffBusy
        self.handoffError = handoffError
        self.remoteHandoffEnabled = remoteHandoffEnabled
        self.remoteIdleReplyEnabled = remoteIdleReplyEnabled
        self.palette = palette
        self.onSendNote = onSendNote
        self.onReplyIdleSession = onReplyIdleSession
        self.onCancelQueued = onCancelQueued
        self.onRequestBrake = onRequestBrake
        self.onUploadImageData = onUploadImageData
        self.onRequestHandoff = onRequestHandoff
        self.onLaunchPlanMode = onLaunchPlanMode
        self.onClose = onClose
        _activeMode = State(initialValue: initialMode)
    }

    private var availableModes: [SteerSheetMode] {
        var modes: [SteerSheetMode] = []
        if (session.isCompletedState || session.status == .idle) && session.supportsIdleCliResume {
            modes.append(.replyIdle)
        }
        if session.status == .running || session.status == .waitingInput {
            modes.append(.noteNow)
        }
        modes.append(.afterStep)
        if session.status == .running {
            modes.append(.pause)
        }
        if showHandoff && !session.isCustomRun {
            modes.append(.handoff)
        }
        return modes
    }

    private func label(for mode: SteerSheetMode) -> String {
        switch mode {
        case .replyIdle: return L10n.steerModeReplyIdle
        case .noteNow: return L10n.steerModeNow
        case .afterStep: return L10n.steerModeAfterStep
        case .pause: return L10n.steerModePause
        case .handoff: return L10n.steerModeHandoff
        }
    }

    var body: some View {
        NavigationStack {
            ScrollView(.vertical, showsIndicators: false) {
                VStack(alignment: .leading, spacing: 14) {
                    // Explicit mode selector pills
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            ForEach(availableModes) { mode in
                                let isSelected = activeMode == mode
                                Button {
                                    HerdallHaptics.tick()
                                    voice.stop()
                                    activeMode = mode
                                } label: {
                                    Text(label(for: mode))
                                        .herdallText(.bodySmall, weight: isSelected ? .bold : .semibold)
                                        .foregroundStyle(isSelected ? palette.antigravity : palette.textSecondary)
                                        .padding(.horizontal, 14)
                                        .frame(minHeight: 44)
                                        .background(
                                            isSelected ? palette.antigravity.opacity(palette.pillTintOpacity) : palette.surface,
                                            in: RoundedRectangle(cornerRadius: 10, style: .continuous)
                                        )
                                        .overlay(
                                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                                .strokeBorder(
                                                    isSelected ? palette.antigravity.opacity(0.45) : palette.hairlineStrong,
                                                    lineWidth: 1
                                                )
                                        )
                                }
                                .buttonStyle(.plain)
                                .accessibilityAddTraits(isSelected ? [.isSelected] : [])
                            }
                        }
                    }

                    if activeMode == .handoff {
                        GuidedHandoffContent(
                            response: handoffResponse?.sessionKey == session.sessionKey ? handoffResponse : nil,
                            liveSession: session,
                            isBusy: handoffBusy,
                            errorMessage: handoffError,
                            canSteer: canSteer,
                            steeringBusy: isBusy,
                            remoteHandoffEnabled: remoteHandoffEnabled,
                            palette: palette,
                            onSelectTarget: { target in
                                onRequestHandoff(target)
                            },
                            onRequestBrake: {
                                onRequestBrake(nil)
                            },
                            onLaunchPlanMode: onLaunchPlanMode,
                            onRetry: {
                                onRequestHandoff(handoffResponse?.recommendedTarget)
                            }
                        )
                    } else if activeMode == .replyIdle {
                        replyIdleBody
                    } else if !canSteer {
                        steeringDisabledCard
                    } else if activeMode == .pause {
                        pauseModeBody
                    } else {
                        noteModeBody
                    }

                    if canSteer && (session.pendingSteeringCount > 0 || session.brakePending) && activeMode != .handoff {
                        queuedStatusBanner
                    }
                }
                .padding(20)
            }
            .background(palette.canvas.ignoresSafeArea())
            .navigationTitle(L10n.steerTitle)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.commonDone) {
                        voice.stop()
                        onClose()
                    }
                }
            }
            .onAppear {
                if !availableModes.contains(activeMode), let first = availableModes.first {
                    activeMode = first
                }
                if activeMode == .handoff {
                    ensureHandoffLoaded()
                }
            }
            .onChange(of: activeMode) { _, nextMode in
                if nextMode == .handoff {
                    ensureHandoffLoaded()
                }
            }
            .onDisappear {
                voice.stop()
            }
            .onChange(of: pickedPhoto) { _, item in
                guard let item else { return }
                let caption = noteText.trimmingCharacters(in: .whitespacesAndNewlines)
                Task {
                    if let data = try? await item.loadTransferable(type: Data.self) {
                        HerdallHaptics.confirm()
                        onUploadImageData(data, caption.isEmpty ? nil : caption)
                    }
                    pickedPhoto = nil
                }
            }
        }
    }

    private func ensureHandoffLoaded() {
        if handoffResponse?.sessionKey != session.sessionKey && !handoffBusy {
            onRequestHandoff(nil)
        }
    }

    private var replyIdleBody: some View {
        VStack(alignment: .leading, spacing: 12) {
            if !remoteIdleReplyEnabled {
                Text(L10n.steerReplyIdleOffNotice)
                    .herdallText(.bodySmall)
                    .foregroundStyle(palette.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(14)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            } else {
                Text(L10n.steerReplyIdleExplain(session.agent.displayName))
                    .herdallText(.bodySmall)
                    .foregroundStyle(palette.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))

                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(L10n.steerQuickChips, id: \.self) { chip in
                            Button(chip) {
                                HerdallHaptics.tick()
                                noteText = chip
                            }
                            .herdallText(.label, weight: .medium)
                            .foregroundStyle(palette.textSecondary)
                            .padding(.horizontal, 10)
                            .frame(minHeight: 36)
                            .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 8, style: .continuous)
                                    .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                            )
                        }
                    }
                }

                HStack(spacing: 8) {
                    TextField(L10n.steerPlaceholderReplyIdle, text: $noteText)
                        .herdallText(.body)
                        .padding(.horizontal, 12)
                        .frame(minHeight: 44)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                        )

                    VoiceDictationButton(voice: voice, currentText: noteText, palette: palette) { transcript in
                        noteText = transcript
                    }
                }

                if let voiceErr = voice.errorMessage {
                    Text(voiceErr)
                        .herdallText(.label)
                        .foregroundStyle(palette.waiting)
                        .fixedSize(horizontal: false, vertical: true)
                }

                Button {
                    voice.stop()
                    let clean = noteText.trimmingCharacters(in: .whitespacesAndNewlines)
                    guard !clean.isEmpty else { return }
                    HerdallHaptics.confirm()
                    onReplyIdleSession(clean)
                    noteText = ""
                } label: {
                    Text(L10n.steerSendReply)
                        .herdallText(.body, weight: .semibold)
                        .foregroundStyle(palette.onAccent)
                        .frame(maxWidth: .infinity, minHeight: 46)
                        .background(palette.antigravity, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
                }
                .disabled(isBusy || noteText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                .opacity((isBusy || noteText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty) ? 0.45 : 1.0)
                .buttonStyle(InstrumentPressStyle())
            }
        }
    }

    private var steeringDisabledCard: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(L10n.steeringOffNotice)
                .herdallText(.bodySmall)
                .foregroundStyle(palette.textSecondary)
                .fixedSize(horizontal: false, vertical: true)

            if inboxEnabled {
                PhotosPicker(selection: $pickedPhoto, matching: .images) {
                    HStack(spacing: 8) {
                        if inboxBusy {
                            ProgressView().scaleEffect(0.75)
                        } else {
                            Image(systemName: "photo.badge.arrow.down")
                                .foregroundStyle(palette.antigravity)
                        }
                        Text(inboxBusy ? L10n.screenshotSendingToComputer : L10n.screenshotSendToComputer)
                            .herdallText(.bodySmall, weight: .semibold)
                            .foregroundStyle(palette.textPrimary)
                    }
                    .frame(maxWidth: .infinity, minHeight: 44)
                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                    )
                }
                .disabled(inboxBusy)
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(palette.surface, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }

    private var noteModeBody: some View {
        let isWhisper = activeMode == .noteNow
        let wireMode: SteeringMode = isWhisper ? .whisper : .turnEnd

        return VStack(alignment: .leading, spacing: 12) {
            if session.isCompletedState || session.status == .idle {
                Text(L10n.steerIdleNoteHint)
                    .herdallText(.bodySmall)
                    .foregroundStyle(palette.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            }

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(L10n.steerQuickChips, id: \.self) { chip in
                        Button(chip) {
                            HerdallHaptics.tick()
                            noteText = chip
                        }
                        .herdallText(.label, weight: .medium)
                        .foregroundStyle(palette.textSecondary)
                        .padding(.horizontal, 10)
                        .frame(minHeight: 36)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                        )
                    }
                }
            }

            HStack(spacing: 8) {
                TextField(
                    isWhisper ? L10n.steerPlaceholderNow : L10n.steerPlaceholderAfterStep,
                    text: $noteText
                )
                .herdallText(.body)
                .padding(.horizontal, 12)
                .frame(minHeight: 44)
                .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                )

                VoiceDictationButton(voice: voice, currentText: noteText, palette: palette) { transcript in
                    noteText = transcript
                }

                if inboxEnabled {
                    PhotosPicker(selection: $pickedPhoto, matching: .images) {
                        Group {
                            if inboxBusy {
                                ProgressView().scaleEffect(0.75)
                            } else {
                                Image(systemName: "photo.badge.arrow.down")
                                    // fixed-size glyph: centred in 44 pt square button.
                                    .font(.system(size: 16, weight: .semibold))
                                    .foregroundStyle(palette.textSecondary)
                            }
                        }
                        .frame(width: 44, height: 44)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                        )
                    }
                    .disabled(inboxBusy)
                    .accessibilityLabel(L10n.screenshotSendToAgent)
                }
            }

            if let voiceErr = voice.errorMessage {
                Text(voiceErr)
                    .herdallText(.label)
                    .foregroundStyle(palette.waiting)
                    .fixedSize(horizontal: false, vertical: true)
            }

            Button {
                voice.stop()
                let clean = noteText.trimmingCharacters(in: .whitespacesAndNewlines)
                guard !clean.isEmpty else { return }
                HerdallHaptics.confirm()
                onSendNote(wireMode, clean)
                noteText = ""
            } label: {
                Text(isWhisper ? L10n.steerSendNow : L10n.steerQueueAfterStep)
                    .herdallText(.body, weight: .semibold)
                    .foregroundStyle(palette.onAccent)
                    .frame(maxWidth: .infinity, minHeight: 46)
                    .background(palette.antigravity, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
            }
            .disabled(isBusy || noteText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            .opacity((isBusy || noteText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty) ? 0.45 : 1.0)
            .buttonStyle(InstrumentPressStyle())
        }
    }

    private var pauseModeBody: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(L10n.steerPauseExplain)
                .herdallText(.bodySmall)
                .foregroundStyle(palette.textSecondary)
                .fixedSize(horizontal: false, vertical: true)

            HStack(spacing: 8) {
                TextField(L10n.steerPlaceholderPauseReason, text: $pauseReason)
                    .herdallText(.body)
                    .padding(.horizontal, 12)
                    .frame(minHeight: 44)
                    .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                    )

                VoiceDictationButton(voice: voice, currentText: pauseReason, palette: palette) { transcript in
                    pauseReason = transcript
                }
            }

            if let voiceErr = voice.errorMessage {
                Text(voiceErr)
                    .herdallText(.label)
                    .foregroundStyle(palette.waiting)
                    .fixedSize(horizontal: false, vertical: true)
            }

            Button {
                voice.stop()
                HerdallHaptics.warning()
                let clean = pauseReason.trimmingCharacters(in: .whitespacesAndNewlines)
                onRequestBrake(clean.isEmpty ? nil : clean)
                pauseReason = ""
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "pause.circle.fill")
                        .accessibilityHidden(true)
                    Text(L10n.steerPauseTurn)
                        .herdallText(.body, weight: .semibold)
                }
                .foregroundStyle(palette.onError)
                .frame(maxWidth: .infinity, minHeight: 46)
                .background(palette.error, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
            }
            .disabled(isBusy || session.brakePending)
            .opacity((isBusy || session.brakePending) ? 0.45 : 1.0)
            .buttonStyle(InstrumentPressStyle())
        }
    }

    private var queuedStatusBanner: some View {
        HStack {
            Text(
                session.brakePending
                    ? L10n.steerPausePendingBanner
                    : L10n.steerQueuedNotesCount(Int(session.pendingSteeringCount))
            )
            .herdallText(.label, design: .monospaced)
            .foregroundStyle(palette.waiting)
            Spacer()
            Button(L10n.steerClearQueued) {
                HerdallHaptics.tick()
                onCancelQueued()
            }
            .herdallText(.bodySmall, weight: .semibold)
            .foregroundStyle(palette.error)
            .frame(minHeight: 44)
        }
        .padding(.horizontal, 12)
        .background(palette.waiting.opacity(0.09), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
    }
}
