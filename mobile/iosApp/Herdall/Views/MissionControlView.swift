import HerdallShared
import SwiftUI

private enum RootTab: Hashable {
    case inbox
    case sessions
    case activity
}

private struct PendingScreenshotDraft: Identifiable {
    let id = UUID()
    let rawData: Data
    let preferredSessionKey: String?
    let initialCaption: String
}

/// Phase 2 platform-native iOS navigation shell (C6):
/// Root `TabView` (`Inbox`, `Sessions`, `Activity`) with per-tab `NavigationStack` pushing the
/// shared `SessionWorkspaceView` (Decision Surface & state-adaptive Session Detail).
struct MissionControlView: View {
    @Environment(HerdallAppModel.self) private var model
    @Environment(\.colorScheme) private var colorScheme

    @State private var selectedTab: RootTab = .inbox
    @State private var inboxPath: [String] = []
    @State private var sessionsPath: [String] = []
    @State private var focusedGateIdBySession: [String: String] = [:]
    @State private var deepLinkNonce: Int = 0
    @State private var showFleetSheet = false
    @State private var pendingScreenshotDraft: PendingScreenshotDraft?
    @State private var prevStatuses: [String: SessionStatus] = [:]
    @State private var transitionsSeeded = false
    @State private var lastTransitionHapticAt: Date = .distantPast

    var body: some View {
        let palette = HerdallPalette.forScheme(colorScheme)
        let mission = model.missionState
        let hostTitle = model.pairedHost?.hostName ?? mission.host.name
        let approvalHostName = HerdallModelsKt.hostDisplayName(
            pairedHostName: model.pairedHost?.hostName,
            missionHostName: mission.host.name
        )
        let nowMs = Int64(Date().timeIntervalSince1970 * 1000)
        let inboxBadgeCount = mission.inboxItems(seenOutcomes: model.seenOutcomesKotlinMap, nowMs: nowMs).count
        let hasAnySessions = !mission.orderedSessions.isEmpty

        ZStack(alignment: .bottom) {
            palette.canvas.ignoresSafeArea()

            if !isConnectedAreaVisible {
                VStack(spacing: 0) {
                    cleanTopBar(hostTitle: hostTitle, palette: palette)
                    disconnectedStage(palette: palette)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            } else if !model.isDemoMode,
                      case .hostOffline(let off) = onEnum(of: model.connectionState),
                      !hasAnySessions
            {
                VStack(spacing: 0) {
                    cleanTopBar(hostTitle: hostTitle, palette: palette)
                    InstrumentEmptyStage(
                        icon: "moon.zzz.fill",
                        accent: palette.textMuted,
                        phaseTag: L10n.emptyOfflinePhase,
                        title: L10n.emptyOfflineTitle(off.hostName),
                        subtitle: L10n.emptyOfflineSubtitle,
                        showSpinner: false,
                        primaryButtonTitle: L10n.emptyOfflineRetry,
                        onPrimaryAction: { model.retryNow() },
                        secondaryButtonTitle: nil,
                        onSecondaryAction: nil,
                        palette: palette
                    )
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            } else if !hasAnySessions && !mission.isInitialLoaded {
                VStack(spacing: 0) {
                    cleanTopBar(hostTitle: hostTitle, palette: palette)
                    InstrumentEmptyStage(
                        icon: "arrow.triangle.2.circlepath",
                        accent: palette.antigravity,
                        phaseTag: L10n.emptySyncingPhase,
                        title: L10n.emptySyncingTitle,
                        subtitle: L10n.emptySyncingSubtitle(approvalHostName),
                        codeHint: nil,
                        showSpinner: true,
                        primaryButtonTitle: nil,
                        onPrimaryAction: nil,
                        secondaryButtonTitle: nil,
                        onSecondaryAction: nil,
                        palette: palette
                    )
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            } else {
                TabView(selection: $selectedTab) {
                    NavigationStack(path: $inboxPath) {
                        VStack(spacing: 0) {
                            cleanTopBar(hostTitle: hostTitle, palette: palette)
                            if hasAnySessions {
                                DecisionInboxView(
                                    onSelectSession: { key in
                                        inboxPath.append(key)
                                    },
                                    onSwitchToSessions: {
                                        selectedTab = .sessions
                                    }
                                )
                            } else {
                                quietConnectedStage(palette: palette)
                            }
                        }
                        .background(palette.canvas.ignoresSafeArea())
                        .toolbar(.hidden, for: .navigationBar)
                        .navigationDestination(for: String.self) { key in
                            workspaceDestination(sessionKey: key, path: $inboxPath)
                        }
                    }
                    .tabItem {
                        Label(L10n.tabInbox, systemImage: "tray.fill")
                    }
                    .badge(inboxBadgeCount)
                    .tag(RootTab.inbox)

                    NavigationStack(path: $sessionsPath) {
                        VStack(spacing: 0) {
                            cleanTopBar(hostTitle: hostTitle, palette: palette)
                            if hasAnySessions {
                                SessionsTabView(
                                    onSelectSession: { key in
                                        sessionsPath.append(key)
                                    }
                                )
                            } else {
                                quietConnectedStage(palette: palette)
                            }
                        }
                        .background(palette.canvas.ignoresSafeArea())
                        .toolbar(.hidden, for: .navigationBar)
                        .navigationDestination(for: String.self) { key in
                            workspaceDestination(sessionKey: key, path: $sessionsPath)
                        }
                    }
                    .tabItem {
                        Label(L10n.tabSessions, systemImage: "square.stack.3d.up.fill")
                    }
                    .tag(RootTab.sessions)

                    NavigationStack {
                        VStack(spacing: 0) {
                            cleanTopBar(hostTitle: hostTitle, palette: palette)
                            ActivityTabView()
                        }
                        .background(palette.canvas.ignoresSafeArea())
                        .toolbar(.hidden, for: .navigationBar)
                    }
                    .tabItem {
                        Label(L10n.tabActivity, systemImage: "chart.bar.xaxis")
                    }
                    .tag(RootTab.activity)
                }
                .tint(palette.antigravity)
            }

            // Layout-attached status/error toast overlay
            toastOverlay(palette: palette)
        }
        .onChange(of: model.inboxNotice) { _, nextText in
            if let nextText, !nextText.isEmpty {
                AccessibilityNotification.Announcement(nextText).post()
            }
        }
        .onChange(of: model.actionError) { _, nextText in
            if let nextText, !nextText.isEmpty {
                AccessibilityNotification.Announcement(nextText).post()
            }
        }
        .onChange(of: model.showFlightLog) { _, show in
            if show {
                selectedTab = .activity
                model.showFlightLog = false
            }
        }
        .onAppear {
            consumePendingSessionDeepLink(isInitialLoaded: mission.isInitialLoaded)
        }
        .onChange(of: model.pendingSessionDeepLinkKey) { _, _ in
            consumePendingSessionDeepLink(isInitialLoaded: mission.isInitialLoaded)
        }
        .onChange(of: mission.isInitialLoaded) { _, loaded in
            consumePendingSessionDeepLink(isInitialLoaded: loaded)
        }
        .onChange(of: statusTransitionSignature(mission)) { _, _ in
            handleForegroundTransitionHaptics(mission)
        }
        .sheet(isPresented: Binding(
            get: { model.showPairSheet },
            set: { model.showPairSheet = $0 }
        )) {
            PairHostView()
        }
        .sheet(isPresented: Binding(
            get: { model.showHandoffSheet },
            set: { next in
                if !next { model.clearHandoff() }
                else { model.showHandoffSheet = true }
            }
        )) {
            let activeSessionKey = model.handoffState?.sessionKey ?? inboxPath.last ?? sessionsPath.last ?? mission.orderedSessions.first?.sessionKey
            let liveHandoffSession = activeSessionKey.flatMap { mission.sessions[$0] }
            GuidedHandoffSheet(
                response: model.handoffState,
                liveSession: liveHandoffSession,
                isBusy: model.handoffBusy,
                errorMessage: model.handoffError,
                canSteer: model.hostCapabilities.steeringEnabled && model.hostCapabilities.canSteer,
                steeringBusy: model.steeringBusy,
                remoteHandoffEnabled: model.hostCapabilities.remoteHandoffEnabled,
                palette: palette,
                onSelectTarget: { target in
                    model.openHandoff(sessionKey: activeSessionKey, targetAgent: target)
                },
                onRequestBrake: activeSessionKey.map { sk in
                    { model.requestSafeBrake(sessionKey: sk, reason: nil) }
                },
                onLaunchPlanMode: { target in
                    if let sk = activeSessionKey, !sk.isEmpty {
                        model.launchRemotePlanHandoff(sessionKey: sk, targetAgent: target)
                    }
                },
                onRetry: {
                    model.openHandoff(
                        sessionKey: activeSessionKey,
                        targetAgent: model.handoffState?.recommendedTarget
                    )
                },
                onClose: {
                    model.clearHandoff()
                }
            )
            .presentationDetents([.medium, .large])
            .presentationDragIndicator(.visible)
            .presentationCornerRadius(24)
        }
        .fullScreenCover(item: $pendingScreenshotDraft) { draft in
            AirDropScreenshotAnnotatorSheet(
                draftId: draft.id,
                rawData: draft.rawData,
                availableSessions: mission.orderedSessions,
                preferredSessionKey: draft.preferredSessionKey,
                initialCaption: draft.initialCaption,
                isBusy: model.inboxBusy,
                palette: palette,
                onCancel: {
                    pendingScreenshotDraft = nil
                },
                onSend: { targetKey, strokes, caption in
                    let dataToSend = draft.rawData
                    pendingScreenshotDraft = nil
                    model.uploadInboxImageData(
                        dataToSend,
                        sessionKey: targetKey,
                        caption: caption,
                        strokes: strokes
                    )
                }
            )
        }
        .sheet(isPresented: $showFleetSheet) {
            HostFleetSheet(
                hosts: model.pairedHosts,
                activeHostId: model.activeHostId,
                connectionState: model.connectionState,
                palette: palette,
                onSelectHost: { hostId in
                    inboxPath.removeAll()
                    sessionsPath.removeAll()
                    model.switchHost(hostId)
                },
                onUnpairHost: { hostId in
                    model.unpairHost(hostId)
                },
                onPairAnother: {
                    model.showPairSheet = true
                },
                onOpenSettings: {
                    model.showPairSheet = true
                }
            )
            .presentationDetents([.medium, .large])
            .presentationDragIndicator(.visible)
        }
    }

    // MARK: - Subviews

    private func cleanTopBar(hostTitle: String, palette: HerdallPalette) -> some View {
        InstrumentTopBar(
            hostName: hostTitle,
            connectionState: model.connectionState,
            paired: model.pairedHost != nil,
            hostCount: model.pairedHosts.count,
            isDemoMode: model.isDemoMode,
            showBoardToggle: false,
            isBoardMode: false,
            showFlightLogToggle: false,
            isFlightLogMode: false,
            alertCount: 0,
            hasWaitingAlert: false,
            palette: palette,
            onToggleBoard: {},
            onToggleFlightLog: {},
            onOpenAlerts: {},
            onOpenPair: { model.showPairSheet = true },
            onOpenFleetSwitcher: { showFleetSheet = true },
            onExitDemoAndPair: {
                model.exitDemoMode()
                model.showPairSheet = true
            },
            onRetry: { model.retryNow() }
        )
    }

    private func workspaceDestination(sessionKey: String, path: Binding<[String]>) -> some View {
        SessionWorkspaceView(
            sessionKey: sessionKey,
            focusGateId: focusedGateIdBySession[sessionKey],
            deepLinkNonce: deepLinkNonce,
            onNavigateToSession: { nextKey in
                path.wrappedValue = [nextKey]
            },
            onAttachScreenshot: { data, key, caption in
                pendingScreenshotDraft = PendingScreenshotDraft(
                    rawData: data,
                    preferredSessionKey: key,
                    initialCaption: caption ?? ""
                )
            },
            onSessionCleared: {
                if !path.wrappedValue.isEmpty {
                    path.wrappedValue.removeLast()
                }
            }
        )
    }

    @ViewBuilder
    private func disconnectedStage(palette: HerdallPalette) -> some View {
        if case .revoked = onEnum(of: model.connectionState) {
            InstrumentEmptyStage(
                icon: "lock.slash.fill",
                accent: palette.error,
                phaseTag: L10n.emptyRevokedPhase,
                title: L10n.emptyRevokedTitle,
                subtitle: L10n.emptyRevokedSubtitle,
                showSpinner: false,
                primaryButtonTitle: L10n.emptyRevokedPairAgain,
                onPrimaryAction: { model.showPairSheet = true },
                secondaryButtonTitle: L10n.emptyRevokedForget,
                onSecondaryAction: { model.unpair() },
                palette: palette
            )
        } else {
            InstrumentEmptyStage(
                icon: "antenna.radiowaves.left.and.right",
                accent: palette.antigravity,
                phaseTag: L10n.emptyUnpairedPhase,
                title: L10n.emptyUnpairedTitle,
                subtitle: L10n.emptyUnpairedSubtitle,
                onboardingSteps: L10n.emptyUnpairedSteps,
                statusPillText: model.discoveredLanHost.map { L10n.emptyUnpairedFoundWifi($0) },
                onStatusPillTap: { model.showPairSheet = true },
                showSpinner: false,
                primaryButtonTitle: L10n.emptyUnpairedScanQr,
                onPrimaryAction: { model.showPairSheet = true },
                secondaryButtonTitle: L10n.emptyUnpairedPreviewDemo,
                onSecondaryAction: {
                    model.enterDemoMode()
                },
                palette: palette
            )
        }
    }

    private func quietConnectedStage(palette: HerdallPalette) -> some View {
        InstrumentEmptyStage(
            icon: "checkmark",
            accent: palette.running,
            phaseTag: L10n.emptyConnectedPhase,
            title: L10n.emptyConnectedTitle,
            subtitle: L10n.emptyConnectedSubtitle,
            codeHint: "herdall run start nightly --total 20",
            showSpinner: false,
            primaryButtonTitle: nil,
            onPrimaryAction: nil,
            secondaryButtonTitle: nil,
            onSecondaryAction: nil,
            palette: palette
        )
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    @ViewBuilder
    private func toastOverlay(palette: HerdallPalette) -> some View {
        if let noticeText = model.inboxNotice, !noticeText.isEmpty {
            HStack(spacing: 10) {
                Image(systemName: "checkmark.circle.fill")
                    .foregroundStyle(palette.running)
                    .accessibilityHidden(true)
                Text(noticeText)
                    .herdallText(.bodySmall, weight: .medium)
                    .foregroundStyle(palette.textPrimary)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineLimit(4)
                Spacer(minLength: 8)
                Button(L10n.commonDismiss) {
                    model.clearInboxNotice()
                }
                .herdallText(.bodySmall, weight: .semibold)
                .foregroundStyle(palette.antigravity)
                .frame(minHeight: 44)
                .contentShape(Rectangle())
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 8)
            .background(palette.surfaceElevated, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .strokeBorder(palette.running.opacity(0.45), lineWidth: 1)
            )
            .padding(.horizontal, 16)
            .padding(.bottom, 64)
        } else if let errorText = model.actionError, !errorText.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                HStack(alignment: .top, spacing: 10) {
                    Image(systemName: "exclamationmark.triangle.fill")
                        .foregroundStyle(palette.error)
                        .accessibilityHidden(true)
                    Text(errorText)
                        .herdallText(.bodySmall, weight: .medium)
                        .foregroundStyle(palette.textPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                        .lineLimit(4)
                    Spacer(minLength: 0)
                }
                HStack(spacing: 12) {
                    Spacer(minLength: 0)
                    if model.canRetryActionError {
                        Button(L10n.commonRetry) {
                            HerdallHaptics.tick()
                            model.retryActionError()
                        }
                        .herdallText(.bodySmall, weight: .semibold)
                        .foregroundStyle(palette.antigravity)
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                    }
                    Button(L10n.commonDismiss) {
                        model.clearActionError()
                    }
                    .herdallText(.bodySmall, weight: .semibold)
                    .foregroundStyle(palette.textSecondary)
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            .background(palette.surfaceElevated, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .strokeBorder(palette.error.opacity(0.45), lineWidth: 1)
            )
            .padding(.horizontal, 16)
            .padding(.bottom, 64)
        }
    }

    // MARK: - Helpers

    private var isConnectedAreaVisible: Bool {
        if model.isDemoMode { return true }
        switch onEnum(of: model.connectionState) {
        case .unpaired, .revoked:
            return false
        default:
            return true
        }
    }

    private func statusTransitionSignature(_ mission: MissionControlUiState) -> String {
        guard mission.isInitialLoaded else { return "" }
        return mission.orderedSessions
            .map { "\($0.sessionKey):\($0.status.name):\($0.isCompletedState):\($0.muted)" }
            .joined(separator: "|")
    }

    private func handleForegroundTransitionHaptics(_ mission: MissionControlUiState) {
        guard mission.isInitialLoaded else { return }
        var nextStatuses: [String: SessionStatus] = [:]
        for sess in mission.orderedSessions {
            nextStatuses[sess.sessionKey] = sess.status
        }
        if !transitionsSeeded {
            transitionsSeeded = true
            prevStatuses = nextStatuses
            return
        }
        var pending: Int = 0
        for sess in mission.orderedSessions where !sess.muted {
            guard prevStatuses[sess.sessionKey] == .running else { continue }
            if sess.status == .waitingInput {
                pending = max(pending, 3)
            } else if sess.status == .error {
                pending = max(pending, 2)
            } else if sess.isCompletedState {
                pending = max(pending, 1)
            }
        }
        prevStatuses = nextStatuses

        guard pending > 0 else { return }
        let now = Date()
        guard now.timeIntervalSince(lastTransitionHapticAt) >= 2.0 else { return }
        lastTransitionHapticAt = now
        switch pending {
        case 3: HerdallHaptics.warning()
        case 2: HerdallHaptics.error()
        default: HerdallHaptics.success()
        }
    }

    private func consumePendingSessionDeepLink(isInitialLoaded: Bool) {
        guard let key = model.pendingSessionDeepLinkKey, !key.isEmpty else { return }
        guard isInitialLoaded || model.missionState.sessions[key] != nil else { return }
        if let gid = model.pendingSessionDeepLinkGateId, !gid.isEmpty {
            focusedGateIdBySession[key] = gid
        } else {
            focusedGateIdBySession.removeValue(forKey: key)
        }
        deepLinkNonce += 1
        selectedTab = .inbox
        inboxPath = [key]
        model.consumeSessionDeepLink()
    }
}
