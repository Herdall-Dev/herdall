import HerdallMacCore
import SwiftUI

private enum MacInspectorTab: String, CaseIterable, Identifiable {
    case trail = "Trail"
    case events = "Events"
    case files = "Files"

    var id: String { rawValue }
}

struct MenuBarPopoverView: View {
    @Environment(MacAppModel.self) private var model
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.openWindow) private var openWindow

    @State private var showAlertsOverlay = false
    @State private var showQuickPairOverlay = false
    @State private var showFlightBoard = false
    @State private var showFlightLog = false
    @State private var showPostItDrawer = false
    @State private var inspectorTab: MacInspectorTab = .trail
    @State private var hasInitializedInspectorTab = false
    @State private var errorsOnly = false
    @State private var showClearErrorsConfirm = false

    var body: some View {
        let palette = MacPalette.forScheme(colorScheme)
        let stageSessions = model.missionState.stageSessions
        let alertSessions = model.missionState.alertSessions
        let focused = stageSessions.first(where: { $0.sessionKey == model.selectedSessionKey }) ?? stageSessions.first
        let activeRunCount = stageSessions.filter { $0.status.isActive }.count

        ZStack {
            palette.canvas

            VStack(spacing: 0) {
                topBar(
                    palette: palette,
                    showBoardToggle: stageSessions.count >= 2,
                    alertCount: alertSessions.count,
                    hasWaitingAlert: model.missionState.hasUnmutedWaitingAlert
                )

                if let digest = model.catchUpDigest {
                    MacCatchUpDigestBanner(
                        digest: digest,
                        palette: palette,
                        onDismiss: { model.dismissCatchUpDigest() }
                    )
                }

                if showFlightLog {
                    MacIdleFlightLogView(
                        flightLog: model.missionState.flightLog,
                        quotas: model.missionState.quotas,
                        activeRunCount: activeRunCount,
                        palette: palette,
                        onBackToActiveRuns: stageSessions.isEmpty ? nil : {
                            withAnimation(.spring(duration: 0.25, bounce: 0)) {
                                showFlightLog = false
                            }
                        }
                    )
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if showFlightBoard && stageSessions.count >= 2 {
                    MacInstrumentQuotaStrip(
                        quotas: model.missionState.quotas,
                        palette: palette
                    )

                    macFlightBoard(sessions: stageSessions, selectedKey: focused?.sessionKey, palette: palette)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if let focused {
                    MacInstrumentStageView(
                        session: focused,
                        quotas: model.missionState.quotas,
                        installedAgents: model.setupStatus?.agents ?? [],
                        activeRunCount: activeRunCount,
                        palette: palette,
                        showRunwayPref: model.showRunway,
                        handoffNudgeEnabled: model.handoffNudgeEnabled,
                        handoffThresholdPct: model.handoffThresholdPct,
                        allowLocalGate: model.gateConfig.allowLocalMac,
                        gateBusyIds: model.gateBusyIds,
                        gateError: model.actionError,
                        hostName: model.missionState.host.name,
                        gateExtendBusyIds: model.gateExtendBusyIds,
                        onOpenDetails: {
                            openInspector(for: focused.sessionKey)
                        },
                        onRequestHandoff: { target in
                            withAnimation(.spring(duration: 0.25, bounce: 0)) {
                                model.openHandoff(for: focused.sessionKey, target: target)
                            }
                        },
                        onDecideGate: { gate, decision, reason, answers, rememberForSession in
                            model.decideGate(
                                gate,
                                decision: decision,
                                reason: reason,
                                answers: answers,
                                rememberForSession: rememberForSession
                            )
                        },
                        onExtendGate: { gate in
                            model.extendGate(gate)
                        },
                        onSelectRelatedSession: { siblingKey in
                            withAnimation(.spring(duration: 0.22, bounce: 0)) {
                                model.selectedSessionKey = siblingKey
                            }
                        },
                        onRequestBrake: model.steeringConfig.allowLocalMac ? {
                            model.requestSafeBrake(sessionKey: focused.sessionKey)
                        } : nil
                    )
                    .id(focused.sessionKey)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)

                    if showPostItDrawer {
                        MacSteeringPostItDrawer(
                            session: focused,
                            steeringEnabled: model.steeringConfig.enabled && model.steeringConfig.allowLocalMac,
                            isBusy: model.steeringBusy,
                            palette: palette,
                            onSendNote: { mode, text in
                                model.enqueueSteering(sessionKey: focused.sessionKey, mode: mode, text: text)
                            },
                            onCancelQueued: {
                                model.cancelSteering(sessionKey: focused.sessionKey)
                            },
                            onRequestBrake: { reason in
                                model.requestSafeBrake(sessionKey: focused.sessionKey, reason: reason)
                            },
                            onClose: {
                                withAnimation(.easeOut(duration: 0.16)) { showPostItDrawer = false }
                            }
                        )
                    }

                    MacInstrumentActionStrip(
                        session: focused,
                        palette: palette,
                        onFocusApp: { model.focusAgentApp(for: focused) },
                        onPin: { model.pinSession(focused.sessionKey, pinned: !focused.pinned) },
                        onMute: { model.muteSession(focused.sessionKey, muted: !focused.muted) },
                        onWatchToggle: { model.watchTurn(focused.sessionKey, watched: !focused.watched) },
                        onTogglePostIt: {
                            withAnimation(.easeOut(duration: 0.16)) { showPostItDrawer.toggle() }
                        },
                        postItOpen: showPostItDrawer,
                        onDismiss: { model.dismissSession(focused.sessionKey) },
                        onRequestHandoff: focused.agent == .custom ? nil : {
                            withAnimation(.spring(duration: 0.25, bounce: 0)) {
                                model.openHandoff(for: focused.sessionKey, target: nil)
                            }
                        },
                        onOpenDetails: { openInspector(for: focused.sessionKey) }
                    )

                    if stageSessions.count >= 2 {
                        MacInstrumentSessionSwitcher(
                            sessions: stageSessions,
                            selectedKey: focused.sessionKey,
                            palette: palette,
                            onSelect: { key in
                                withAnimation(.spring(duration: 0.25, bounce: 0)) {
                                    model.selectedSessionKey = key
                                }
                            }
                        )
                    }
                } else {
                    emptyStage(palette: palette)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }

            // Full-bleed Instrument Inspect Log Overlay (1:1 parity with mobile SessionDetailView)
            if let detailKey = model.activeDetailSessionKey {
                let activeDetail = model.detailState?.session.sessionKey == detailKey ? model.detailState : nil
                let session = activeDetail?.session ?? model.missionState.sessions[detailKey]
                detailOverlay(session: session, detail: activeDetail, palette: palette)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }

            // Instrument Alerts Overlay
            if showAlertsOverlay {
                alertsOverlay(alerts: alertSessions, palette: palette)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }

            // Instrument Quick QR Pair Overlay
            if showQuickPairOverlay {
                quickPairOverlay(palette: palette)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }

            // Phase 2: Baton Pass Handoff Overlay (Loopback Read-Only)
            if model.activeHandoffSessionKey != nil {
                handoffOverlay(palette: palette)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .frame(width: 392, height: 616)
        .onAppear {
            model.startIfNeeded()
            model.onPopoverOpened()
        }
        .onChange(of: model.detailState?.milestones.count ?? 0) { _, newCount in
            syncDefaultInspectorTab(
                milestonesCount: newCount,
                eventsCount: model.detailState?.events.count ?? 0,
                hasSubagents: !(model.detailState?.session.activeSubagents.isEmpty ?? true)
            )
        }
        .onChange(of: model.detailState?.events.count ?? 0) { _, newCount in
            syncDefaultInspectorTab(
                milestonesCount: model.detailState?.milestones.count ?? 0,
                eventsCount: newCount,
                hasSubagents: !(model.detailState?.session.activeSubagents.isEmpty ?? true)
            )
        }
        .onChange(of: model.detailState?.session.activeSubagents.count ?? 0) { _, newCount in
            syncDefaultInspectorTab(
                milestonesCount: model.detailState?.milestones.count ?? 0,
                eventsCount: model.detailState?.events.count ?? 0,
                hasSubagents: newCount > 0
            )
        }
    }

    private func openInspector(for sessionKey: String) {
        hasInitializedInspectorTab = false
        inspectorTab = .trail
        errorsOnly = false
        withAnimation(.spring(duration: 0.26, bounce: 0)) {
            model.openSessionDetail(sessionKey)
        }
    }

    private func syncDefaultInspectorTab(milestonesCount: Int, eventsCount: Int, hasSubagents: Bool) {
        guard !hasInitializedInspectorTab else { return }
        if milestonesCount > 0 || hasSubagents {
            inspectorTab = .trail
            hasInitializedInspectorTab = true
        } else if eventsCount > 0 {
            inspectorTab = .events
            hasInitializedInspectorTab = true
        }
    }

    // MARK: - Top Bar

    private func topBar(
        palette: MacPalette,
        showBoardToggle: Bool,
        alertCount: Int,
        hasWaitingAlert: Bool
    ) -> some View {
        let (dotColor, pulsing, title, tag): (Color, Bool, String, String?) = {
            switch model.connectionState {
            case .connected:
                let host = model.missionState.host.name
                return (palette.running, true, host.isEmpty ? "This Mac" : host, "LOCAL")
            case .starting:
                return (palette.antigravity, true, "Starting…", nil)
            case .reconnecting:
                return (palette.waiting, true, "Reconnecting…", "RETRY")
            case .offline:
                return (palette.error, false, "Daemon Offline", "OFF")
            }
        }()

        return VStack(spacing: 0) {
            HStack(spacing: 8) {
                HStack(spacing: 7) {
                    MacPulsingDot(color: dotColor, active: pulsing, size: 7.5)
                    Text(title)
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                        .lineLimit(1)
                    if let tag {
                        Text(tag)
                            .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                            .foregroundStyle(palette.textMuted)
                            .padding(.horizontal, 5)
                            .padding(.vertical, 2)
                            .background(palette.surfaceElevated, in: RoundedRectangle(cornerRadius: 4, style: .continuous))
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)

                HStack(spacing: 5) {
                    if model.awakeGuardActive {
                        Image(systemName: "bolt.shield.fill")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(palette.running)
                            .frame(width: 24, height: 28)
                            .background(palette.running.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 7, style: .continuous))
                            .help("Smart Awake Guard active — Mac staying awake while agents run")
                            .accessibilityLabel("Smart Awake Guard active")
                    }

                    if alertCount > 0 {
                        let tint = hasWaitingAlert ? palette.waiting : palette.error
                        Button {
                            withAnimation(.spring(duration: 0.25, bounce: 0)) {
                                showAlertsOverlay = true
                            }
                        } label: {
                            HStack(spacing: 4) {
                                Image(systemName: hasWaitingAlert ? "hand.raised.fill" : "exclamationmark.triangle.fill")
                                    .font(.system(size: 11, weight: .semibold))
                                Text("\(alertCount)")
                                    .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                                    .monospacedDigit()
                            }
                            .foregroundStyle(tint)
                            .padding(.horizontal, 8)
                            .frame(height: 28)
                            .background(tint.opacity(0.14), in: RoundedRectangle(cornerRadius: 7, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 7, style: .continuous)
                                    .strokeBorder(tint.opacity(0.36), lineWidth: 1)
                            )
                        }
                        .buttonStyle(MacInstrumentPressStyle())
                        .help("\(alertCount) alerts requiring attention")
                    }

                    if showBoardToggle {
                        topIconButton(
                            showFlightBoard ? "gauge.with.needle" : "list.bullet.below.rectangle",
                            active: showFlightBoard,
                            help: showFlightBoard ? "Instrument Focus View" : "All Active Runs",
                            palette: palette
                        ) {
                            withAnimation(.spring(duration: 0.25, bounce: 0)) {
                                showFlightLog = false
                                showFlightBoard.toggle()
                            }
                        }
                    }

                    topIconButton(
                        "chart.bar.xaxis",
                        active: showFlightLog,
                        help: showFlightLog ? "Back to Live Stage" : "Daily Flight Log & Quotas",
                        palette: palette
                    ) {
                        withAnimation(.spring(duration: 0.25, bounce: 0)) {
                            showFlightBoard = false
                            showFlightLog.toggle()
                        }
                    }

                    topIconButton("qrcode", active: false, help: "Pair Mobile Device", palette: palette) {
                        model.startPairingSession()
                        withAnimation(.spring(duration: 0.25, bounce: 0)) {
                            showQuickPairOverlay = true
                        }
                    }

                    topIconButton(
                        model.isFloatingHudVisible ? "pip.exit" : "pip.enter",
                        active: model.isFloatingHudVisible,
                        help: model.isFloatingHudVisible ? "Hide Floating Mini HUD" : "Pop Out Non-Activating Mini HUD",
                        palette: palette
                    ) {
                        model.toggleFloatingHud()
                    }

                    topIconButton("gearshape", active: false, help: "Settings & Setup", palette: palette) {
                        openWindow(id: "settings")
                        NSApp.activate(ignoringOtherApps: true)
                    }
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 10)

            hairline(palette)
        }
    }

    private func topIconButton(
        _ icon: String,
        active: Bool,
        help: String,
        palette: MacPalette,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: 12.5, weight: .medium))
                .foregroundStyle(active ? palette.antigravity : palette.textSecondary)
                .frame(width: 28, height: 28)
                .background(
                    active ? palette.antigravity.opacity(0.14) : palette.surface,
                    in: RoundedRectangle(cornerRadius: 7, style: .continuous)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .strokeBorder(active ? palette.antigravity.opacity(0.40) : palette.hairline, lineWidth: 1)
                )
        }
        .buttonStyle(MacInstrumentPressStyle())
        .help(help)
        .accessibilityLabel(help)
    }

    // MARK: - Hairline Flight Board (All Runs)

    private func macFlightBoard(sessions: [SessionSnapshot], selectedKey: String?, palette: MacPalette) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    Text("ACTIVE RUNS")
                        .font(.system(size: 11, weight: .semibold))
                        .tracking(0.8)
                        .foregroundStyle(palette.textMuted)
                    Spacer()
                    Text("\(sessions.count) total")
                        .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                        .monospacedDigit()
                        .foregroundStyle(palette.textMuted)
                }
                .padding(.horizontal, 18)
                .padding(.vertical, 10)

                hairline(palette)

                if let groups = repositorySectionsIfNeeded(sessions) {
                    ForEach(groups) { group in
                        repositorySectionHeader(group, palette: palette)
                        hairline(palette)
                        ForEach(group.sessions, id: \.sessionKey) { sess in
                            flightBoardRow(sess, selectedKey: selectedKey, palette: palette)
                            hairline(palette)
                        }
                    }
                } else {
                    ForEach(sessions, id: \.sessionKey) { sess in
                        flightBoardRow(sess, selectedKey: selectedKey, palette: palette)
                        hairline(palette)
                    }
                }
            }
            .padding(.bottom, 12)
        }
    }

    /// Repository section header, shown only when the board spans two or more repositories.
    private func repositorySectionHeader(_ group: SessionRepositoryGroup, palette: MacPalette) -> some View {
        let countLabel = group.sessions.count == 1 ? "1 run" : "\(group.sessions.count) runs"
        return HStack(spacing: 6) {
            Image(systemName: "folder")
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundStyle(palette.textMuted)
                .accessibilityHidden(true)
            Text(group.title)
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(palette.textSecondary)
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer(minLength: 6)
            Text(countLabel)
                .font(.system(size: 11, weight: .medium, design: .monospaced))
                .monospacedDigit()
                .foregroundStyle(palette.textMuted)
        }
        .padding(.horizontal, 18)
        .padding(.top, 10)
        .padding(.bottom, 6)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(palette.inset)
        .help(group.key)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(group.title), \(countLabel)")
        .accessibilityAddTraits(.isHeader)
    }

    private func flightBoardRow(_ sess: SessionSnapshot, selectedKey: String?, palette: MacPalette) -> some View {
        let isSelected = sess.sessionKey == selectedKey
        let statusTone = sess.isCompletedState ? palette.running : palette.statusColor(sess.status)
        let progress = max(0.06, min(1.0, sess.stageRingProgress))

        return Button {
            withAnimation(.spring(duration: 0.25, bounce: 0)) {
                model.selectedSessionKey = sess.sessionKey
                showFlightBoard = false
            }
        } label: {
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 8) {
                    MacInstrumentStatusIcon(
                        status: sess.status,
                        isCompleted: sess.isCompletedState,
                        color: statusTone,
                        size: 10.5
                    )
                    MacAgentTileMark(
                        agent: sess.agent,
                        surface: sess.surface,
                        harnessName: sess.harnessDisplayName,
                        fallbackTag: sess.harnessBadge,
                        tint: palette.sessionAccent(sess),
                        boxSize: 22,
                        iconSize: 13,
                        cornerRadius: 6
                    )

                    Text(sess.displayTitle)
                        .font(.system(size: 14.5, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                        .lineLimit(1)

                    if sess.pinned {
                        Image(systemName: "pin.fill")
                            .font(.system(size: 10))
                            .foregroundStyle(palette.antigravity)
                    }

                    if let subPill = sess.subagentFlightPill {
                        Text(subPill)
                            .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                            .monospacedDigit()
                            .foregroundStyle(palette.antigravity)
                            .padding(.horizontal, 5)
                            .padding(.vertical, 1.5)
                            .background(palette.antigravity.opacity(0.14), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
                            .fixedSize(horizontal: true, vertical: false)
                            .layoutPriority(1)
                    }

                    if let postureBadge = sess.approvalPostureBadge {
                        MacApprovalPostureBadge(
                            label: postureBadge,
                            posture: sess.approvalPosture?.posture,
                            palette: palette
                        )
                        .layoutPriority(1)
                    }

                    Spacer(minLength: 4)

                    if let hero = sess.dialHeroValue {
                        Text(hero)
                            .font(.system(size: 13, weight: .bold, design: .monospaced))
                            .monospacedDigit()
                            .foregroundStyle(palette.textPrimary)
                    } else if sess.isCompletedState {
                        Text("DONE")
                            .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                            .foregroundStyle(palette.running)
                    } else {
                        MacLiveClockText(sinceMs: sess.timerAnchorMs)
                            .font(.system(size: 12.5, weight: .semibold, design: .monospaced))
                            .foregroundStyle(palette.textPrimary)
                    }
                }

                if let meta = sess.flightBoardMetaLine {
                    HStack(spacing: 5) {
                        Image(systemName: "arrow.triangle.branch")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundStyle(palette.textMuted)
                            .accessibilityHidden(true)
                        Text(meta)
                            .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                            .monospacedDigit()
                            .foregroundStyle(palette.textSecondary)
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(sess.flightBoardMetaAccessibilityLabel ?? meta)
                }

                Text(sess.stageCaptionLine)
                    .font(.system(size: 12.5))
                    .foregroundStyle(sess.status.isAttentionRequired ? statusTone : palette.textSecondary)
                    .lineLimit(2)

                GeometryReader { geo in
                    ZStack(alignment: .leading) {
                        RoundedRectangle(cornerRadius: 2, style: .continuous)
                            .fill(palette.track)
                        RoundedRectangle(cornerRadius: 2, style: .continuous)
                            .fill(statusTone)
                            .frame(width: max(8, geo.size.width * progress))
                    }
                }
                .frame(height: 4)
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 12)
            .background(isSelected ? palette.surface : Color.clear)
            .contentShape(Rectangle())
        }
        .buttonStyle(MacInstrumentPressStyle())
        .contextMenu {
            Button("Inspect Log") { openInspector(for: sess.sessionKey) }
        }
    }

    // MARK: - Frameless Instrument Empty Stage / Daily Flight Log

    @ViewBuilder
    private func emptyStage(palette: MacPalette) -> some View {
        let needsSetup = !(model.setupStatus?.agents.contains(where: \.hooksInstalled) ?? true)
        if !needsSetup && model.showIdleFlightLog {
            MacIdleFlightLogView(
                flightLog: model.missionState.flightLog,
                quotas: model.missionState.quotas,
                activeRunCount: 0,
                palette: palette
            )
        } else {
            firstRunEmptyStage(needsSetup: needsSetup, palette: palette)
        }
    }

    private func firstRunEmptyStage(needsSetup: Bool, palette: MacPalette) -> some View {
        let accent = needsSetup ? palette.antigravity : palette.running

        return ScrollView(.vertical, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 6) {
                    Image(systemName: needsSetup ? "wand.and.stars" : "checkmark")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(accent)
                    Text(needsSetup ? "SETUP REQUIRED" : "CONNECTED")
                        .font(.system(size: 11.5, weight: .semibold))
                        .tracking(0.7)
                        .foregroundStyle(accent)
                }
                .padding(.horizontal, 9)
                .padding(.vertical, 4)
                .background(accent.opacity(0.14), in: RoundedRectangle(cornerRadius: 6, style: .continuous))

                Text(needsSetup ? "Finish quick setup" : "All quiet on this Mac")
                    .font(.system(size: 24, weight: .bold))
                    .tracking(-0.5)
                    .foregroundStyle(palette.textPrimary)
                    .padding(.top, 16)

                Text(needsSetup
                    ? "Connect Antigravity, Claude, or Cursor in one click to watch live agents from your Menu Bar and phone."
                    : "Start an agent in Antigravity or Claude, or report a long-running loop from any script or webhook.")
                    .font(.system(size: 13.5))
                    .foregroundStyle(palette.textSecondary)
                    .lineSpacing(3.5)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.top, 8)

                if needsSetup {
                    Button {
                        openWindow(id: "onboarding")
                        NSApp.activate(ignoringOtherApps: true)
                    } label: {
                        Text("Open Setup Wizard")
                            .font(.system(size: 13.5, weight: .semibold))
                            .foregroundStyle(palette.canvas)
                            .frame(maxWidth: .infinity)
                            .frame(height: 40)
                            .background(palette.textPrimary, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    }
                    .buttonStyle(MacInstrumentPressStyle())
                    .padding(.top, 20)
                } else {
                    VStack(alignment: .leading, spacing: 6) {
                        Text("REPORT ANY LOOP OR SCRIPT")
                            .font(.system(size: 11, weight: .semibold))
                            .tracking(0.7)
                            .foregroundStyle(palette.textMuted)
                        Text("herdall run start nightly --total 20")
                            .font(.system(size: 12.5, weight: .medium, design: .monospaced))
                            .foregroundStyle(palette.textPrimary)
                            .textSelection(.enabled)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 10)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(palette.surface, in: RoundedRectangle(cornerRadius: 9, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 9, style: .continuous)
                                    .strokeBorder(palette.hairline, lineWidth: 1)
                            )
                    }
                    .padding(.top, 18)
                }
            }
            .padding(.horizontal, 20)
            .padding(.top, 28)
            .padding(.bottom, 24)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    // MARK: - Inline Instrument Inspect Log Drawer (Trail · Events · Files)

    private func detailOverlay(session: SessionSnapshot?, detail: SessionDetailState?, palette: MacPalette) -> some View {
        let milestones = detail?.milestones ?? []
        let events = detail?.events ?? []

        return VStack(spacing: 0) {
            if let session {
                let statusTone = session.isCompletedState ? palette.running : palette.statusColor(session.status)

                // Pinned compact header
                HStack(alignment: .center, spacing: 10) {
                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 6) {
                            Text(session.displayTitle)
                                .font(.system(size: 16, weight: .bold))
                                .tracking(-0.3)
                                .foregroundStyle(palette.textPrimary)
                                .lineLimit(1)

                            HStack(spacing: 4) {
                                MacInstrumentStatusIcon(
                                    status: session.status,
                                    isCompleted: session.isCompletedState,
                                    color: statusTone,
                                    size: 9.5
                                )
                                Text(session.stagePhaseLabel)
                                    .font(.system(size: 10.5, weight: .bold))
                                    .tracking(0.6)
                                    .foregroundStyle(statusTone)
                            }
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2.5)
                            .background(statusTone.opacity(0.14), in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                        }

                        HStack(spacing: 5) {
                            MacStageSubtitleRow(
                                session: session,
                                palette: palette,
                                glyphSize: 12,
                                fontSize: 12
                            )

                            if let hero = session.dialHeroValue {
                                Text("·").foregroundStyle(palette.textMuted).accessibilityHidden(true)
                                Text(hero)
                                    .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                                    .monospacedDigit()
                                    .foregroundStyle(palette.textSecondary)
                            } else if session.status.isActive {
                                Text("·").foregroundStyle(palette.textMuted).accessibilityHidden(true)
                                MacLiveClockText(sinceMs: session.timerAnchorMs)
                                    .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                                    .foregroundStyle(palette.textSecondary)
                                    .fixedSize(horizontal: true, vertical: false)
                                    .layoutPriority(1)
                            }

                            if let usage = session.usage {
                                if let ctxBadge = usage.compactHeaderBadge {
                                    let ctxTone = usage.contextUsedPct.map { palette.contextTone(usedPct: $0) } ?? palette.textSecondary
                                    Text("·").foregroundStyle(palette.textMuted).accessibilityHidden(true)
                                    Text(ctxBadge)
                                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                        .monospacedDigit()
                                        .foregroundStyle(ctxTone)
                                        .fixedSize(horizontal: true, vertical: false)
                                        .layoutPriority(1)
                                }
                                if let cost = usage.formattedCost {
                                    Text("·").foregroundStyle(palette.textMuted).accessibilityHidden(true)
                                    Text(cost)
                                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                                        .monospacedDigit()
                                        .foregroundStyle(palette.textMuted)
                                        .fixedSize(horizontal: true, vertical: false)
                                        .layoutPriority(1)
                                }
                            }
                            if let lines = session.lineTotals {
                                Text("·").foregroundStyle(palette.textMuted).accessibilityHidden(true)
                                Text(lines.displayText)
                                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                                    .monospacedDigit()
                                    .foregroundStyle(palette.textMuted)
                                    .fixedSize(horizontal: true, vertical: false)
                                    .layoutPriority(1)
                                    .accessibilityLabel(lines.accessibilityLabel)
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)

                    if !session.isCustomRun {
                        Button {
                            withAnimation(.spring(duration: 0.25, bounce: 0)) {
                                model.openHandoff(for: session.sessionKey)
                            }
                        } label: {
                            HStack(spacing: 4) {
                                Image(systemName: "arrow.triangle.swap")
                                    .font(.system(size: 11, weight: .semibold))
                                Text("Hand off")
                                    .font(.system(size: 12, weight: .semibold))
                            }
                            .foregroundStyle(palette.antigravity)
                            .padding(.horizontal, 9)
                            .frame(height: 30)
                            .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 8, style: .continuous)
                                    .strokeBorder(palette.antigravity.opacity(0.32), lineWidth: 1)
                            )
                        }
                        .buttonStyle(MacInstrumentPressStyle())
                        .help("Hand off task to another installed agent")
                    }

                    Button {
                        withAnimation(.spring(duration: 0.25, bounce: 0)) {
                            model.closeSessionDetail()
                        }
                    } label: {
                        Text("Done")
                            .font(.system(size: 12.5, weight: .semibold))
                            .foregroundStyle(palette.textPrimary)
                            .padding(.horizontal, 11)
                            .frame(height: 30)
                            .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 8, style: .continuous)
                                    .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                            )
                    }
                    .buttonStyle(MacInstrumentPressStyle())
                }
                .padding(.horizontal, 18)
                .padding(.vertical, 12)

                hairline(palette)

                // Pinned segmented tabs: Trail | Events | Files
                HStack(spacing: 6) {
                    inspectorTabPill(.trail, title: "Trail", count: milestones.count, palette: palette)
                    inspectorTabPill(.events, title: "Events", count: events.count, palette: palette)
                    inspectorTabPill(.files, title: "Files", count: session.filesTouched.count, palette: palette)
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 7)
                .background(palette.inset)

                hairline(palette)

                // Scrollable active tab body
                ScrollView(.vertical, showsIndicators: false) {
                    VStack(alignment: .leading, spacing: 0) {
                        switch inspectorTab {
                        case .trail:
                            inspectorTrailBody(
                                session: session,
                                milestones: milestones,
                                eventsCount: events.count,
                                palette: palette
                            )
                        case .events:
                            inspectorEventsBody(events: events, palette: palette)
                        case .files:
                            inspectorFilesBody(
                                files: session.filesTouched,
                                fileDeltas: session.fileDeltas,
                                projectRoot: session.projectRoot,
                                cwd: session.cwd,
                                palette: palette
                            )
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }

                // Pinned bottom action bar
                hairline(palette)
                HStack(spacing: 8) {
                    inspectorFooterButton(
                        title: session.pinned ? "Pinned" : "Pin",
                        icon: session.pinned ? "pin.fill" : "pin",
                        tint: session.pinned ? palette.antigravity : palette.textSecondary,
                        highlighted: session.pinned,
                        palette: palette
                    ) {
                        model.pinSession(session.sessionKey, pinned: !session.pinned)
                    }

                    inspectorFooterButton(
                        title: session.muted ? "Muted" : "Mute",
                        icon: session.muted ? "bell.slash.fill" : "bell.slash",
                        tint: session.muted ? palette.waiting : palette.textSecondary,
                        highlighted: session.muted,
                        palette: palette
                    ) {
                        model.muteSession(session.sessionKey, muted: !session.muted)
                    }

                    if !session.isCustomRun {
                        inspectorFooterButton(
                            title: "Focus",
                            icon: "arrow.up.forward.app",
                            tint: palette.textSecondary,
                            highlighted: false,
                            palette: palette
                        ) {
                            model.focusAgentApp(for: session)
                        }
                    }

                    if session.canDismiss {
                        inspectorFooterButton(
                            title: "Clear",
                            icon: "xmark",
                            tint: palette.error,
                            highlighted: true,
                            palette: palette
                        ) {
                            model.dismissSession(session.sessionKey)
                            model.closeSessionDetail()
                        }
                    }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 9)
                .background(palette.inset)
            } else {
                VStack(spacing: 10) {
                    ProgressView().tint(palette.antigravity)
                    Text("Loading telemetry…")
                        .font(.system(size: 13))
                        .foregroundStyle(palette.textSecondary)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(palette.canvas)
    }

    private func inspectorTabPill(
        _ tab: MacInspectorTab,
        title: String,
        count: Int,
        palette: MacPalette
    ) -> some View {
        let isSelected = inspectorTab == tab
        return Button {
            withAnimation(.spring(duration: 0.22, bounce: 0)) {
                inspectorTab = tab
            }
        } label: {
            HStack(spacing: 4) {
                Text(title)
                    .font(.system(size: 12.5, weight: isSelected ? .semibold : .medium))
                    .foregroundStyle(isSelected ? palette.textPrimary : palette.textSecondary)
                if count > 0 {
                    Text("\(count)")
                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                        .monospacedDigit()
                        .foregroundStyle(isSelected ? palette.textSecondary : palette.textMuted)
                }
            }
            .frame(maxWidth: .infinity)
            .frame(height: 30)
            .background(
                isSelected ? palette.surface : Color.clear,
                in: RoundedRectangle(cornerRadius: 7, style: .continuous)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .strokeBorder(isSelected ? palette.hairlineStrong : Color.clear, lineWidth: 1)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(MacInstrumentPressStyle())
    }

    private func inspectorTrailBody(
        session: SessionSnapshot,
        milestones: [Milestone],
        eventsCount: Int,
        palette: MacPalette
    ) -> some View {
        let digest = session.digest
        return VStack(alignment: .leading, spacing: 0) {
            if let waiting = session.waiting {
                attentionStrip(
                    icon: "hand.raised.fill",
                    tag: "WAITING FOR \(waiting.reason.rawValue.uppercased())",
                    headline: digest?.headline ?? waiting.messagePreview ?? "Action required on this Mac",
                    detail: waiting.messagePreview != digest?.headline ? waiting.messagePreview : waiting.targetSummary,
                    sinceMs: waiting.sinceMs,
                    tint: palette.waiting,
                    palette: palette
                )
                hairline(palette)
            } else if session.status == .error {
                attentionStrip(
                    icon: "exclamationmark.triangle.fill",
                    tag: "EXECUTION ERROR",
                    headline: session.lastError ?? digest?.headline ?? "Blocked by error",
                    detail: session.lastToolSummary,
                    sinceMs: session.timerAnchorMs,
                    tint: palette.error,
                    palette: palette
                )
                hairline(palette)
            }

            if !session.activeSubagents.isEmpty {
                MacInstrumentSubagentsBlock(
                    subagents: session.activeSubagents,
                    palette: palette,
                    maxVisible: nil,
                    onTapOverflow: nil
                )
                hairline(palette)
            }

            let rhythm = session.effectiveRhythm
            let goalText = session.sessionGoalText
            let planPath = session.activePlanPath?.trimmingCharacters(in: .whitespacesAndNewlines)
            let hasPlan = planPath.map { !$0.isEmpty } ?? false
            let planName = session.activePlanDisplayName
            let latestRequest = session.distinctLatestRequest

            if goalText != nil || hasPlan || session.pullRequest != nil {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 8) {
                        Text("SESSION GOAL")
                            .font(.system(size: 11, weight: .semibold))
                            .tracking(0.8)
                            .foregroundStyle(palette.textMuted)
                        Spacer()
                        if !rhythm.isEmpty {
                            MacRhythmSparkBar(
                                rhythm: rhythm,
                                lastBeatMs: session.lastEventAtMs,
                                palette: palette,
                                showAge: !session.isCompletedState
                            )
                        }
                    }

                    if let goal = goalText {
                        Text(goal)
                            .font(.system(size: 13))
                            .foregroundStyle(palette.textPrimary)
                            .lineSpacing(3)
                            .lineLimit(4)
                            .fixedSize(horizontal: false, vertical: true)
                    }

                    if let planPath, !planPath.isEmpty, let planName {
                        let planURL = resolveLocalFileURL(
                            rawPath: planPath,
                            projectRoot: session.projectRoot,
                            cwd: session.cwd
                        )
                        let planExists = planURL.map { FileManager.default.fileExists(atPath: $0.path) } ?? false

                        Button {
                            if let planURL, planExists {
                                NSWorkspace.shared.open(planURL)
                            }
                        } label: {
                            HStack(spacing: 5) {
                                Image(systemName: "doc.text.fill")
                                    .font(.system(size: 10.5, weight: .semibold))
                                    .foregroundStyle(palette.grok)
                                    .accessibilityHidden(true)
                                Text("PLAN")
                                    .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                                    .tracking(0.5)
                                    .foregroundStyle(palette.grok)
                                Text("·")
                                    .font(.system(size: 10.5, weight: .semibold))
                                    .foregroundStyle(palette.textMuted)
                                    .accessibilityHidden(true)
                                Text(planName)
                                    .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                                    .foregroundStyle(palette.textPrimary)
                                    .lineLimit(1)
                                    .truncationMode(.middle)
                                if planExists {
                                    Image(systemName: "arrow.up.forward")
                                        .font(.system(size: 9.5, weight: .semibold))
                                        .foregroundStyle(palette.textMuted)
                                        .accessibilityHidden(true)
                                }
                            }
                            .padding(.horizontal, 8.5)
                            .padding(.vertical, 4.5)
                            .background(
                                palette.grok.opacity(palette.pillTintOpacity),
                                in: RoundedRectangle(cornerRadius: 7, style: .continuous)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: 7, style: .continuous)
                                    .strokeBorder(palette.grok.opacity(0.28), lineWidth: 1)
                            )
                        }
                        .buttonStyle(.plain)
                        .disabled(!planExists)
                        .opacity(planExists ? 1.0 : 0.65)
                        .help(planExists ? "Open \(planName)" : "\(planName) is not available locally")
                    }

                    if let pullRequest = session.pullRequest {
                        MacPullRequestChip(pullRequest: pullRequest, palette: palette)
                    }

                    if let latest = latestRequest {
                        Rectangle()
                            .fill(palette.hairline)
                            .frame(height: 1)
                            .padding(.top, 2)
                        HStack(alignment: .firstTextBaseline, spacing: 7) {
                            Text("LATEST")
                                .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                                .tracking(0.6)
                                .foregroundStyle(palette.textMuted)
                            Text(latest)
                                .font(.system(size: 12))
                                .foregroundStyle(palette.textSecondary)
                                .lineLimit(2)
                                .truncationMode(.tail)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                        .padding(.top, 2)
                    }
                }
                .padding(.horizontal, 18)
                .padding(.vertical, 12)

                hairline(palette)
            } else if !rhythm.isEmpty {
                HStack {
                    Text("HEARTBEAT")
                        .font(.system(size: 11, weight: .semibold))
                        .tracking(0.8)
                        .foregroundStyle(palette.textMuted)
                    Spacer()
                    MacRhythmSparkBar(
                        rhythm: rhythm,
                        lastBeatMs: session.lastEventAtMs,
                        palette: palette,
                        showAge: !session.isCompletedState
                    )
                }
                .padding(.horizontal, 18)
                .padding(.vertical, 11)

                hairline(palette)
            }

            if milestones.isEmpty {
                inspectorEmptyMessage(
                    title: "No milestones yet",
                    subtitle: eventsCount > 0
                        ? "Switch to Events to inspect all \(eventsCount) raw activity records."
                        : "Milestones appear here as \(session.harnessDisplayName) completes steps.",
                    palette: palette
                )
            } else {
                HStack {
                    Text("PROGRESS TRAIL")
                        .font(.system(size: 11, weight: .semibold))
                        .tracking(0.8)
                        .foregroundStyle(palette.textMuted)
                    Spacer()
                    Text("\(milestones.count) steps")
                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                        .monospacedDigit()
                        .foregroundStyle(palette.textMuted)
                }
                .padding(.horizontal, 18)
                .padding(.top, 12)
                .padding(.bottom, 8)

                ForEach(Array(milestones.enumerated()), id: \.element.id) { idx, m in
                    let isLast = idx == milestones.count - 1
                    let tint = milestoneTint(m, palette: palette)

                    HStack(alignment: .top, spacing: 11) {
                        VStack(spacing: 0) {
                            milestoneGlyph(m, tint: tint)
                                .frame(width: 15, height: 15)
                                .padding(.top, 2)
                            if !isLast {
                                Rectangle()
                                    .fill(palette.hairline)
                                    .frame(width: 1)
                                    .frame(maxHeight: .infinity)
                                    .padding(.top, 3)
                            }
                        }
                        .frame(width: 15)

                        VStack(alignment: .leading, spacing: 2.5) {
                            HStack(alignment: .firstTextBaseline, spacing: 6) {
                                Text(m.title)
                                    .font(.system(size: 13.5, weight: .semibold))
                                    .foregroundStyle(palette.textPrimary)
                                    .lineLimit(2)
                                Spacer(minLength: 4)
                                MacRelativeAgeText(timestampMs: m.endedAtMs)
                                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                                    .foregroundStyle(palette.textMuted)
                            }
                            if let det = m.detail, !det.isEmpty {
                                Text(det)
                                    .font(.system(size: 12.5))
                                    .foregroundStyle(palette.textSecondary)
                                    .lineLimit(3)
                            }
                        }
                        .padding(.bottom, isLast ? 4 : 13)
                    }
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 18)
                }

                if eventsCount > 0 {
                    hairline(palette)
                        .padding(.top, 10)

                    Button {
                        withAnimation(.spring(duration: 0.22, bounce: 0)) {
                            inspectorTab = .events
                        }
                    } label: {
                        HStack {
                            Text("View \(eventsCount) raw events")
                                .font(.system(size: 13, weight: .semibold))
                                .foregroundStyle(palette.textPrimary)
                            Spacer()
                            Image(systemName: "chevron.right")
                                .font(.system(size: 11, weight: .semibold))
                                .foregroundStyle(palette.textMuted)
                        }
                        .padding(.horizontal, 18)
                        .frame(height: 42)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(MacInstrumentPressStyle())
                }
            }
        }
        .padding(.bottom, 12)
    }

    private func inspectorEventsBody(events: [CanonicalEvent], palette: MacPalette) -> some View {
        let errorCount = events.filter(\.isError).count
        let filtered = errorsOnly ? events.filter(\.isError) : events

        return VStack(alignment: .leading, spacing: 0) {
            if events.isEmpty {
                inspectorEmptyMessage(
                    title: "No events recorded",
                    subtitle: "Live tool calls, turns, and status transitions stream here as they occur.",
                    palette: palette
                )
            } else {
                if errorCount > 0 {
                    HStack(spacing: 8) {
                        filterChip("All (\(events.count))", active: !errorsOnly, tint: palette.textPrimary, palette: palette) {
                            errorsOnly = false
                        }
                        filterChip("Errors (\(errorCount))", active: errorsOnly, tint: palette.error, palette: palette) {
                            errorsOnly = true
                        }
                        Spacer()
                    }
                    .padding(.horizontal, 18)
                    .padding(.vertical, 8)

                    hairline(palette)
                }

                ForEach(filtered, id: \.stableId) { ev in
                    let tagInfo = eventTagInfo(ev, palette: palette)

                    VStack(alignment: .leading, spacing: 5) {
                        HStack(spacing: 8) {
                            Text(MacFormatting.clockTime(timestampMs: ev.timestampMs))
                                .font(.system(size: 11, weight: .medium, design: .monospaced))
                                .monospacedDigit()
                                .foregroundStyle(palette.textMuted)

                            Text(tagInfo.label)
                                .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                                .foregroundStyle(tagInfo.tint)
                                .padding(.horizontal, 5)
                                .padding(.vertical, 2)
                                .background(tagInfo.tint.opacity(0.13), in: RoundedRectangle(cornerRadius: 4, style: .continuous))

                            Spacer(minLength: 4)

                            if let dur = ev.durationMs {
                                Text(MacFormatting.durationMs(dur))
                                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                                    .monospacedDigit()
                                    .foregroundStyle(palette.textSecondary)
                            }
                        }

                        Text(ev.summaryLine)
                            .font(.system(size: 12.5, design: .monospaced))
                            .foregroundStyle(ev.isError ? palette.error : palette.textPrimary)
                            .lineSpacing(2.5)
                            .lineLimit(4)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                    }
                    .padding(.horizontal, 18)
                    .padding(.vertical, 10)

                    hairline(palette)
                }
            }
        }
        .padding(.bottom, 12)
    }

    private func resolveLocalFileURL(rawPath: String, projectRoot: String?, cwd: String?) -> URL? {
        let trimmed = rawPath.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, !trimmed.contains("…") else { return nil }
        let expanded = (trimmed as NSString).expandingTildeInPath
        if expanded.hasPrefix("/") {
            return URL(fileURLWithPath: expanded)
        }
        guard let baseRaw = [projectRoot, cwd]
            .compactMap({ $0?.trimmingCharacters(in: .whitespacesAndNewlines) })
            .first(where: { !$0.isEmpty })
        else {
            return nil
        }
        let baseExpanded = (baseRaw as NSString).expandingTildeInPath
        return URL(fileURLWithPath: baseExpanded).appendingPathComponent(expanded)
    }

    private func inspectorFilesBody(
        files: [String],
        fileDeltas: [String: FileLineDelta],
        projectRoot: String?,
        cwd: String?,
        palette: MacPalette
    ) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            if files.isEmpty {
                inspectorEmptyMessage(
                    title: "No files modified yet",
                    subtitle: "Edited or created files touched by this run appear here.",
                    palette: palette
                )
            } else {
                ForEach(Array(files.enumerated()), id: \.offset) { _, rawPath in
                    let classified = classifyTouchedPath(rawPath)
                    let delta = fileDeltas[rawPath]
                    let fileType = macFileTypeVisual(fileName: classified.fileName, palette: palette)
                    let fileURL = resolveLocalFileURL(rawPath: rawPath, projectRoot: projectRoot, cwd: cwd)
                    let fileExists = fileURL.map { FileManager.default.fileExists(atPath: $0.path) } ?? false

                    Button {
                        if let fileURL, fileExists {
                            NSWorkspace.shared.open(fileURL)
                        }
                    } label: {
                        HStack(alignment: .center, spacing: 10) {
                            ZStack {
                                Image(systemName: fileType.icon)
                                    .font(.system(size: 12.5, weight: .semibold))
                                    .foregroundStyle(fileType.tint)
                            }
                            .frame(width: 28, height: 28)
                            .background(
                                fileType.isNeutral ? palette.surfaceElevated : fileType.tint.opacity(palette.pillTintOpacity),
                                in: RoundedRectangle(cornerRadius: 7, style: .continuous)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: 7, style: .continuous)
                                    .strokeBorder(
                                        fileType.isNeutral ? palette.hairlineStrong : fileType.tint.opacity(0.28),
                                        lineWidth: 1
                                    )
                            )
                            .accessibilityHidden(true)

                            VStack(alignment: .leading, spacing: 3) {
                                Text(classified.fileName)
                                    .font(.system(size: 13, weight: .semibold, design: .monospaced))
                                    .foregroundStyle(palette.textPrimary)
                                    .lineLimit(1)
                                    .truncationMode(.middle)

                                if let badge = classified.badgeLabel {
                                    fileClassBadge(fileClass: classified.fileClass, label: badge, palette: palette)
                                } else if let dir = classified.directory, !dir.isEmpty {
                                    Text(dir)
                                        .font(.system(size: 11.5, design: .monospaced))
                                        .foregroundStyle(palette.textMuted)
                                        .lineLimit(1)
                                        .truncationMode(.head)
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)

                            if let delta, (delta.added > 0 || delta.removed > 0) {
                                let pillBg: Color = {
                                    if delta.added > 0 && delta.removed == 0 {
                                        return palette.running.opacity(palette.pillTintOpacity)
                                    }
                                    if delta.removed > 0 && delta.added == 0 {
                                        return palette.error.opacity(palette.pillTintOpacity)
                                    }
                                    return palette.textMuted.opacity(palette.pillTintOpacity)
                                }()
                                HStack(spacing: 4) {
                                    if delta.added > 0 {
                                        Text("+\(delta.added)")
                                            .foregroundStyle(palette.running)
                                    }
                                    if delta.removed > 0 {
                                        Text("-\(delta.removed)")
                                            .foregroundStyle(palette.error)
                                    }
                                }
                                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                .monospacedDigit()
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(pillBg, in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                            }
                        }
                        .padding(.horizontal, 18)
                        .padding(.vertical, 10)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .contextMenu {
                        Button("Open") {
                            if let fileURL, fileExists {
                                NSWorkspace.shared.open(fileURL)
                            }
                        }
                        .disabled(!fileExists)

                        Button("Reveal in Finder") {
                            if let fileURL, fileExists {
                                NSWorkspace.shared.activateFileViewerSelecting([fileURL])
                            }
                        }
                        .disabled(!fileExists)

                        Button("Copy Path") {
                            NSPasteboard.general.clearContents()
                            NSPasteboard.general.setString(fileURL?.path ?? rawPath, forType: .string)
                        }
                    }

                    hairline(palette)
                }
            }
        }
        .padding(.bottom, 12)
    }

    @ViewBuilder
    private func fileClassBadge(fileClass: TouchedFileClass, label: String, palette: MacPalette) -> some View {
        switch fileClass {
        case .artifact:
            Text(label)
                .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                .tracking(0.4)
                .foregroundStyle(palette.antigravity)
                .padding(.horizontal, 5.5)
                .padding(.vertical, 1.5)
                .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
        case .plan:
            Text(label)
                .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                .tracking(0.4)
                .foregroundStyle(palette.grok)
                .padding(.horizontal, 5.5)
                .padding(.vertical, 1.5)
                .background(palette.grok.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
        case .memory:
            Text(label)
                .font(.system(size: 9.5, weight: .bold, design: .monospaced))
                .tracking(0.4)
                .foregroundStyle(palette.textSecondary)
                .padding(.horizontal, 5.5)
                .padding(.vertical, 1.5)
                .background(palette.surfaceElevated, in: RoundedRectangle(cornerRadius: 4, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 4, style: .continuous)
                        .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                )
        case .repo:
            EmptyView()
        }
    }

    private func macFileTypeVisual(
        fileName: String,
        palette: MacPalette
    ) -> (icon: String, tint: Color, isNeutral: Bool) {
        let ext = (fileName as NSString).pathExtension.lowercased()
        switch ext {
        case "md", "markdown", "mdx":
            return ("doc.richtext", palette.antigravity, false)
        case "html", "htm":
            return ("globe", palette.grok, false)
        case "json", "yaml", "yml", "toml":
            return ("curlybraces", palette.textSecondary, true)
        case "rs", "swift", "kt", "kts", "ts", "tsx", "js", "jsx", "py", "go", "java",
             "c", "h", "cpp", "cc", "cs", "rb", "php", "sh", "zsh", "bash", "sql",
             "css", "scss", "xml", "gradle":
            return ("chevron.left.forwardslash.chevron.right", palette.textSecondary, true)
        default:
            return ("doc.text", palette.textMuted, true)
        }
    }

    // MARK: - Inline Instrument Alerts Overlay

    private func alertsOverlay(alerts: [SessionSnapshot], palette: MacPalette) -> some View {
        let waiting = alerts.filter { $0.status == .waitingInput }
        let errors = alerts.filter { $0.status == .error }

        return VStack(spacing: 0) {
            HStack {
                Text("Alerts (\(alerts.count))")
                    .font(.system(size: 15, weight: .bold))
                    .foregroundStyle(palette.textPrimary)
                Spacer()
                if !model.missionState.dismissibleErrorSessions.isEmpty {
                    Button("Clear Errors") {
                        showClearErrorsConfirm = true
                    }
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(palette.error)
                    .buttonStyle(MacInstrumentPressStyle())
                    .padding(.trailing, 8)
                    .alert(
                        "Clear \(errors.count) error \(errors.count == 1 ? "session" : "sessions")?",
                        isPresented: $showClearErrorsConfirm
                    ) {
                        Button("Clear Errors", role: .destructive) {
                            model.dismissAllErrors()
                        }
                        Button("Cancel", role: .cancel) {}
                    } message: {
                        Text("Dismissed error sessions are removed from Mission Control.")
                    }
                }
                Button {
                    withAnimation(.spring(duration: 0.25, bounce: 0)) {
                        showAlertsOverlay = false
                    }
                } label: {
                    Text("Done")
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                        .padding(.horizontal, 11)
                        .frame(height: 30)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                        )
                }
                .buttonStyle(MacInstrumentPressStyle())
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 12)

            hairline(palette)

            if alerts.isEmpty {
                VStack(spacing: 8) {
                    Image(systemName: "checkmark")
                        .font(.system(size: 18, weight: .bold))
                        .foregroundStyle(palette.running)
                        .frame(width: 40, height: 40)
                        .background(palette.running.opacity(0.14), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                    Text("All clear")
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                    Text("No waiting approvals or errors.")
                        .font(.system(size: 12.5))
                        .foregroundStyle(palette.textSecondary)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        if !waiting.isEmpty {
                            Text("NEEDS APPROVAL")
                                .font(.system(size: 11, weight: .semibold))
                                .tracking(0.8)
                                .foregroundStyle(palette.waiting)
                            ForEach(waiting, id: \.sessionKey) { sess in
                                alertRow(sess, allowDismiss: false, palette: palette)
                            }
                        }

                        if !errors.isEmpty {
                            Text("ERRORS")
                                .font(.system(size: 11, weight: .semibold))
                                .tracking(0.8)
                                .foregroundStyle(palette.error)
                                .padding(.top, waiting.isEmpty ? 0 : 6)
                            ForEach(errors, id: \.sessionKey) { sess in
                                alertRow(sess, allowDismiss: sess.canDismiss, palette: palette)
                            }
                        }
                    }
                    .padding(18)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(palette.canvas)
    }

    private func alertRow(_ sess: SessionSnapshot, allowDismiss: Bool, palette: MacPalette) -> some View {
        let accent = palette.statusColor(sess.status)
        return HStack(spacing: 10) {
            Button {
                showAlertsOverlay = false
                model.selectedSessionKey = sess.sessionKey
                openInspector(for: sess.sessionKey)
            } label: {
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 6) {
                        MacInstrumentStatusIcon(status: sess.status, isCompleted: false, color: accent, size: 10.5)
                        Text(sess.displayTitle)
                            .font(.system(size: 13.5, weight: .semibold))
                            .foregroundStyle(palette.textPrimary)
                            .lineLimit(1)
                        MacRelativeAgeText(timestampMs: sess.timerAnchorMs)
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(accent)
                    }
                    Text(sess.stageCaptionLine)
                        .font(.system(size: 12.5))
                        .foregroundStyle(palette.textSecondary)
                        .lineLimit(2)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            if allowDismiss {
                Button("Clear") {
                    model.dismissSession(sess.sessionKey)
                }
                .font(.system(size: 11.5, weight: .semibold))
                .foregroundStyle(palette.textSecondary)
                .padding(.horizontal, 10)
                .frame(height: 28)
                .background(palette.surface, in: RoundedRectangle(cornerRadius: 7, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                )
                .buttonStyle(MacInstrumentPressStyle())
            } else {
                Image(systemName: "chevron.right")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(palette.textMuted)
            }
        }
        .padding(12)
        .background(palette.surface, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .strokeBorder(accent.opacity(0.32), lineWidth: 1)
        )
    }

    // MARK: - Inline Quick QR Pair Overlay

    private func quickPairOverlay(palette: MacPalette) -> some View {
        VStack(spacing: 0) {
            HStack {
                Text("Pair Mobile Device")
                    .font(.system(size: 15, weight: .bold))
                    .foregroundStyle(palette.textPrimary)
                Spacer()
                Button {
                    model.stopPairingPolling()
                    withAnimation(.spring(duration: 0.25, bounce: 0)) {
                        showQuickPairOverlay = false
                    }
                } label: {
                    Text("Close")
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                        .padding(.horizontal, 11)
                        .frame(height: 30)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                        )
                }
                .buttonStyle(MacInstrumentPressStyle())
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 12)

            hairline(palette)

            VStack(spacing: 14) {
                Spacer(minLength: 8)

                if let paired = model.newlyPairedDevice {
                    VStack(spacing: 10) {
                        Image(systemName: "checkmark")
                            .font(.system(size: 24, weight: .bold))
                            .foregroundStyle(palette.running)
                            .frame(width: 52, height: 52)
                            .background(palette.running.opacity(0.14), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                        Text("\(paired.deviceName) Connected")
                            .font(.system(size: 17, weight: .bold))
                            .foregroundStyle(palette.textPrimary)
                        Text("Live telemetry is now streaming over pinned TLS 1.3.")
                            .font(.system(size: 13))
                            .foregroundStyle(palette.textSecondary)
                            .multilineTextAlignment(.center)
                    }
                } else if model.pairingBusy {
                    ProgressView().tint(palette.antigravity)
                    Text("Generating secure pairing code…")
                        .font(.system(size: 13))
                        .foregroundStyle(palette.textSecondary)
                } else if let pair = model.activePairing {
                    NativeQRCodeView(payload: pair.pairingUri, size: 192)
                    TimelineView(.periodic(from: .now, by: 1)) { ctx in
                        let nowMs = Int64(ctx.date.timeIntervalSince1970 * 1000)
                        Text("Expires in \(MacFormatting.countdown(untilMs: pair.expiresAtMs, nowMs: nowMs)) · Single-use")
                            .font(.system(size: 11.5, design: .monospaced))
                            .monospacedDigit()
                            .foregroundStyle(palette.textSecondary)
                    }
                    HStack(spacing: 8) {
                        Button("Copy Link") { model.copyPairingUri() }
                            .buttonStyle(.bordered)
                        Button("Refresh") { model.startPairingSession() }
                            .buttonStyle(.bordered)
                    }
                } else if let err = model.pairingError {
                    Text(err)
                        .font(.system(size: 12.5))
                        .foregroundStyle(palette.error)
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 20)
                    Button("Retry") { model.startPairingSession() }
                        .buttonStyle(.borderedProminent)
                }

                Spacer(minLength: 12)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .padding(.horizontal, 20)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(palette.canvas)
    }

    // MARK: - Helpers

    private func attentionStrip(
        icon: String,
        tag: String,
        headline: String,
        detail: String?,
        sinceMs: Int64,
        tint: Color,
        palette: MacPalette
    ) -> some View {
        HStack(spacing: 0) {
            Rectangle().fill(tint).frame(width: 3)
            VStack(alignment: .leading, spacing: 5) {
                HStack(spacing: 6) {
                    Image(systemName: icon)
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(tint)
                    Text(tag)
                        .font(.system(size: 11, weight: .bold))
                        .tracking(0.7)
                        .foregroundStyle(tint)
                    Spacer()
                    if sinceMs > 0 {
                        MacRelativeAgeText(timestampMs: sinceMs)
                            .font(.system(size: 11, weight: .semibold, design: .monospaced))
                            .foregroundStyle(tint)
                    }
                }
                Text(headline)
                    .font(.system(size: 13.5, weight: .semibold))
                    .foregroundStyle(palette.textPrimary)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
                if let detail, !detail.isEmpty, detail != headline {
                    Text(detail)
                        .font(.system(size: 12, design: .monospaced))
                        .foregroundStyle(palette.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                        .textSelection(.enabled)
                }
            }
            .padding(.horizontal, 15)
            .padding(.vertical, 11)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .background(tint.opacity(0.09))
        .fixedSize(horizontal: false, vertical: true)
    }

    private func inspectorFooterButton(
        title: String,
        icon: String,
        tint: Color,
        highlighted: Bool,
        palette: MacPalette,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 5) {
                Image(systemName: icon)
                    .font(.system(size: 11.5, weight: .semibold))
                Text(title)
                    .font(.system(size: 12.5, weight: .semibold))
            }
            .foregroundStyle(tint)
            .frame(maxWidth: .infinity)
            .frame(height: 32)
            .background(
                highlighted ? tint.opacity(0.14) : palette.surface,
                in: RoundedRectangle(cornerRadius: 8, style: .continuous)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .strokeBorder(highlighted ? tint.opacity(0.40) : palette.hairlineStrong, lineWidth: 1)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(MacInstrumentPressStyle())
    }

    private func filterChip(
        _ title: String,
        active: Bool,
        tint: Color,
        palette: MacPalette,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                .monospacedDigit()
                .foregroundStyle(active ? tint : palette.textMuted)
                .padding(.horizontal, 9)
                .frame(height: 26)
                .background(
                    active ? tint.opacity(0.14) : palette.surface,
                    in: RoundedRectangle(cornerRadius: 6, style: .continuous)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 6, style: .continuous)
                        .strokeBorder(active ? tint.opacity(0.38) : palette.hairline, lineWidth: 1)
                )
        }
        .buttonStyle(MacInstrumentPressStyle())
    }

    private func inspectorEmptyMessage(title: String, subtitle: String, palette: MacPalette) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(title)
                .font(.system(size: 14, weight: .semibold))
                .foregroundStyle(palette.textPrimary)
            Text(subtitle)
                .font(.system(size: 13))
                .foregroundStyle(palette.textSecondary)
                .lineSpacing(3)
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 20)
    }

    private func hairline(_ palette: MacPalette) -> some View {
        Rectangle().fill(palette.hairline).frame(height: 1)
    }

    @ViewBuilder
    private func milestoneGlyph(_ m: Milestone, tint: Color) -> some View {
        if !m.ok || m.phase == .error {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.system(size: 10.5, weight: .bold))
                .foregroundStyle(tint)
        } else if m.phase == .waitingApproval || m.phase == .waitingAnswer {
            Image(systemName: "hand.raised.fill")
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundStyle(tint)
        } else {
            Image(systemName: "checkmark")
                .font(.system(size: 9.5, weight: .bold))
                .foregroundStyle(tint)
        }
    }

    private func milestoneTint(_ m: Milestone, palette: MacPalette) -> Color {
        if !m.ok || m.phase == .error { return palette.error }
        switch m.phase {
        case .waitingApproval, .waitingAnswer: return palette.waiting
        case .buildingTesting, .editing: return palette.running
        case .planning, .delegating: return palette.antigravity
        default: return palette.textSecondary
        }
    }

    private func eventTagInfo(_ ev: CanonicalEvent, palette: MacPalette) -> (label: String, tint: Color) {
        if ev.isError { return ("ERR", palette.error) }
        switch ev.kindType {
        case "tool_started": return ("TOOL", palette.antigravity)
        case "tool_finished": return ("DONE", palette.running)
        case "waiting_for_input": return ("WAIT", palette.waiting)
        case "subagent_started", "subagent_finished": return ("SUB", palette.grok)
        case "turn_started", "turn_finished": return ("TURN", palette.textSecondary)
        case "session_started": return ("INIT", palette.running)
        case "session_ended": return ("END", palette.textMuted)
        default: return (String(ev.kindType.prefix(5)).uppercased(), palette.textSecondary)
        }
    }

    // MARK: - Phase 2: Inline Baton Pass Handoff Overlay (Loopback Read-Only)

    private func handoffOverlay(palette: MacPalette) -> some View {
        let resp = model.handoffResponse
        let selectedAgent = model.handoffSelectedTarget ?? resp?.recommendedTarget ?? resp?.candidates.first?.agent
        let selectedCand = resp?.candidates.first(where: { $0.agent == selectedAgent })
        let sourceSession = model.activeHandoffSessionKey.flatMap { model.missionState.sessions[$0] }
        let nowMs = Int64(Date().timeIntervalSince1970 * 1000)

        return VStack(spacing: 0) {
            // Header
            HStack(alignment: .center, spacing: 10) {
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 6) {
                        HStack(spacing: 4) {
                            Image(systemName: "arrow.triangle.swap")
                                .font(.system(size: 10, weight: .bold))
                            Text("HAND OFF")
                                .font(.system(size: 10.5, weight: .bold))
                                .tracking(0.6)
                        }
                        .foregroundStyle(palette.antigravity)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2.5)
                        .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 5, style: .continuous))

                        Text(sourceSession?.displayTitle ?? "Session")
                            .font(.system(size: 15, weight: .bold))
                            .tracking(-0.3)
                            .foregroundStyle(palette.textPrimary)
                            .lineLimit(1)
                    }

                    if let src = sourceSession {
                        Text("From \(src.harnessDisplayName)\(src.gitBranch.map { " · \($0)" } ?? "")")
                            .font(.system(size: 11.5, weight: .medium))
                            .foregroundStyle(palette.textMuted)
                            .lineLimit(1)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)

                Button {
                    withAnimation(.spring(duration: 0.25, bounce: 0)) {
                        model.closeHandoff()
                    }
                } label: {
                    Text("Done")
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundStyle(palette.textPrimary)
                        .padding(.horizontal, 11)
                        .frame(height: 30)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                        )
                }
                .buttonStyle(MacInstrumentPressStyle())
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 12)

            hairline(palette)

            if let err = model.handoffError {
                VStack(alignment: .leading, spacing: 8) {
                    HStack(spacing: 6) {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .foregroundStyle(palette.error)
                        Text("Could not prepare handoff")
                            .font(.system(size: 13.5, weight: .semibold))
                            .foregroundStyle(palette.textPrimary)
                    }
                    Text(err)
                        .font(.system(size: 12.5))
                        .foregroundStyle(palette.textSecondary)
                }
                .padding(18)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            } else if let resp {
                ScrollView(.vertical, showsIndicators: false) {
                    VStack(alignment: .leading, spacing: 12) {
                        // Guardrail when source agent is still running
                        if resp.sourceStillRunning {
                            HStack(alignment: .top, spacing: 8) {
                                Image(systemName: "exclamationmark.triangle.fill")
                                    .font(.system(size: 11.5, weight: .semibold))
                                    .foregroundStyle(palette.waiting)
                                    .padding(.top, 1)
                                Text("\(resp.sourceAgent.displayName) is still active — pause it before letting \(selectedCand?.displayName ?? "another agent") edit the same workspace.")
                                    .font(.system(size: 12, weight: .medium))
                                    .foregroundStyle(palette.waiting)
                                    .lineSpacing(2.5)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 8)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(palette.waiting.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 8, style: .continuous)
                                    .strokeBorder(palette.waiting.opacity(0.32), lineWidth: 1)
                            )
                        }

                        // Target agent picker
                        if !resp.candidates.isEmpty {
                            VStack(alignment: .leading, spacing: 6) {
                                Text("BACKUP AGENT ON THIS MAC")
                                    .font(.system(size: 10.5, weight: .semibold))
                                    .tracking(0.7)
                                    .foregroundStyle(palette.textMuted)

                                VStack(spacing: 5) {
                                    ForEach(resp.candidates) { cand in
                                        let isSelected = cand.agent == selectedAgent
                                        let pctTone: Color = {
                                            if cand.exhausted { return palette.error }
                                            if let pct = cand.bindingRemainingPct {
                                                let stale = cand.quotaUpdatedAtMs.map { nowMs - $0 > AgentQuota.staleThresholdMs } ?? false
                                                return stale ? palette.textSecondary : palette.quotaTone(remainingPct: pct)
                                            }
                                            return palette.textMuted
                                        }()

                                        Button {
                                            model.selectHandoffTarget(cand.agent)
                                        } label: {
                                            HStack(spacing: 8) {
                                                if let glyph = AgentBrandGlyph.resolve(agentRaw: cand.agent.rawValue) {
                                                    AgentBrandIconView(glyph: glyph, tint: palette.agentColor(cand.agent), size: 13)
                                                        .accessibilityHidden(true)
                                                }
                                                Text(cand.displayName)
                                                    .font(.system(size: 12.5, weight: isSelected ? .semibold : .medium))
                                                    .foregroundStyle(cand.exhausted ? palette.textMuted : palette.textPrimary)
                                                    .lineLimit(1)

                                                Spacer(minLength: 6)

                                                if cand.exhausted {
                                                    Text("0% · Exhausted")
                                                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                                        .monospacedDigit()
                                                        .foregroundStyle(palette.error)
                                                } else if let pct = cand.bindingRemainingPct, let win = cand.bindingWindowLabel {
                                                    Text("\(win) \(pct)% left")
                                                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                                        .monospacedDigit()
                                                        .foregroundStyle(pctTone)
                                                } else {
                                                    Text("Installed")
                                                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                                                        .foregroundStyle(palette.textMuted)
                                                }

                                                Image(systemName: isSelected ? "checkmark.circle.fill" : "circle")
                                                    .font(.system(size: 13, weight: .semibold))
                                                    .foregroundStyle(isSelected ? palette.antigravity : palette.hairlineStrong)
                                            }
                                            .padding(.horizontal, 10)
                                            .frame(minHeight: 36)
                                            .background(isSelected ? palette.surface : palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                                            .overlay(
                                                RoundedRectangle(cornerRadius: 8, style: .continuous)
                                                    .strokeBorder(isSelected ? palette.antigravity.opacity(0.45) : palette.hairline, lineWidth: 1)
                                            )
                                            .contentShape(Rectangle())
                                        }
                                        .buttonStyle(.plain)
                                        .accessibilityAddTraits(isSelected ? .isSelected : [])
                                    }
                                }
                            }
                        }

                        // Transparent Brief Preview
                        VStack(alignment: .leading, spacing: 6) {
                            HStack {
                                Text("HANDOFF BRIEF PREVIEW")
                                    .font(.system(size: 10.5, weight: .semibold))
                                    .tracking(0.7)
                                    .foregroundStyle(palette.textMuted)
                                Spacer()
                                Text("Secrets redacted")
                                    .font(.system(size: 10, weight: .medium, design: .monospaced))
                                    .foregroundStyle(palette.running)
                            }

                            Text(resp.briefMarkdown)
                                .font(.system(size: 11, weight: .regular, design: .monospaced))
                                .foregroundStyle(palette.textSecondary)
                                .lineSpacing(3)
                                .textSelection(.enabled)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(10)
                                .background(palette.inset, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                                .overlay(
                                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                                        .strokeBorder(palette.hairline, lineWidth: 1)
                                )
                        }
                    }
                    .padding(.horizontal, 18)
                    .padding(.vertical, 14)
                }

                hairline(palette)

                // Footer actions
                VStack(spacing: 6) {
                    if let notice = model.handoffCopiedNotice {
                        HStack(spacing: 5) {
                            Image(systemName: "checkmark.circle.fill")
                                .font(.system(size: 11))
                                .foregroundStyle(palette.running)
                            Text(notice)
                                .font(.system(size: 11.5, weight: .medium))
                                .foregroundStyle(palette.running)
                                .lineLimit(1)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }

                    let isPlanCapableCli = selectedCand.map { [.claude, .codex, .gemini].contains($0.agent) } ?? false

                    VStack(spacing: 8) {
                        HStack(spacing: 8) {
                            if let cand = selectedCand, cand.supportsGuiFocus {
                                Button {
                                    model.copyHandoffBrief(andFocusTarget: true)
                                } label: {
                                    HStack(spacing: 6) {
                                        Image(systemName: "doc.on.clipboard")
                                            .font(.system(size: 12, weight: .semibold))
                                        Text("Copy Brief & Open \(cand.displayName)")
                                            .font(.system(size: 12.5, weight: .semibold))
                                            .lineLimit(1)
                                    }
                                    .foregroundStyle(palette.canvas)
                                    .frame(maxWidth: .infinity)
                                    .frame(height: 36)
                                    .background(palette.textPrimary, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                                }
                                .buttonStyle(MacInstrumentPressStyle())

                                Button {
                                    model.copyHandoffBrief(andFocusTarget: false)
                                } label: {
                                    Text("Copy")
                                        .font(.system(size: 12.5, weight: .semibold))
                                        .foregroundStyle(palette.textPrimary)
                                        .padding(.horizontal, 12)
                                        .frame(height: 36)
                                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                                        .overlay(
                                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                                        )
                                }
                                .buttonStyle(MacInstrumentPressStyle())
                            } else {
                                Button {
                                    model.copyHandoffBrief(andFocusTarget: true)
                                } label: {
                                    HStack(spacing: 6) {
                                        Image(systemName: "terminal")
                                            .font(.system(size: 12, weight: .semibold))
                                        Text(selectedCand != nil ? "Open in \(selectedCand!.displayName)" : "Copy Brief")
                                            .font(.system(size: 12.5, weight: .semibold))
                                            .lineLimit(1)
                                    }
                                    .foregroundStyle(palette.canvas)
                                    .frame(maxWidth: .infinity)
                                    .frame(height: 36)
                                    .background(palette.textPrimary, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                                }
                                .buttonStyle(MacInstrumentPressStyle())
                            }
                        }

                        if isPlanCapableCli, let cand = selectedCand {
                            Button {
                                model.launchPlanModeHandoff()
                            } label: {
                                HStack(spacing: 6) {
                                    Image(systemName: "play.rectangle.fill")
                                        .font(.system(size: 11.5, weight: .semibold))
                                    Text("Launch \(cand.displayName) in Read-Only Plan Mode")
                                        .font(.system(size: 12, weight: .semibold))
                                        .lineLimit(1)
                                }
                                .foregroundStyle(palette.antigravity)
                                .frame(maxWidth: .infinity)
                                .frame(height: 34)
                                .background(palette.antigravity.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                                .overlay(
                                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                                        .strokeBorder(palette.antigravity.opacity(0.36), lineWidth: 1)
                                )
                            }
                            .buttonStyle(MacInstrumentPressStyle())
                            .disabled(model.handoffBusy)
                            .help("Launch target CLI in Read-Only Plan Mode")
                        }
                    }
                }
                .padding(.horizontal, 18)
                .padding(.vertical, 10)
                .background(palette.canvas)
            } else {
                VStack(spacing: 10) {
                    ProgressView()
                    Text("Preparing handoff brief…")
                        .font(.system(size: 12.5))
                        .foregroundStyle(palette.textSecondary)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .background(palette.canvas)
    }
}
