import HerdallShared
import SwiftUI

/// The home screen: every session once, grouped by what it needs from you.
struct AgentListView: View {
    @Binding var path: [Route]

    @Environment(HerdallAppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var query = ""
    @State private var minute = 0

    /// Below this a search field only takes room.
    private static let searchFrom = 13

    var body: some View {
        // Reading the counter re-evaluates the time labels while nothing else changes.
        let _ = minute
        let nowMs = currentTimeMs()
        let limits = model.isUsable ? model.missionState.limitSummaries(nowMs: nowMs) : []
        let searches = model.missionState.sessions.count >= Self.searchFrom && model.isUsable
        let showsRow = typeSize.isAccessibilitySize && !limits.isEmpty

        content(nowMs: nowMs, limits: showsRow ? limits : [])
            .navigationTitle(L10n.agentsTitle)
            .toolbar {
                if model.pairedHosts.count > 1 {
                    ToolbarItem(placement: .topBarLeading) { ComputerMenu(path: $path) }
                }
                // Cloud sessions have no history: the relay only keeps their last state.
                if model.isUsable, !model.isCloud {
                    ToolbarItem(placement: .topBarTrailing) {
                        Button(L10n.historyTitle, systemImage: "clock.arrow.circlepath") {
                            path = [.history]
                        }
                    }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button(L10n.agentsSettings, systemImage: "slider.horizontal.3") {
                        path = [.settings]
                    }
                }
            }
            .agentSearch(isOn: searches, query: $query, limits: showsRow ? [] : limits) {
                path = [.limits]
            }
            .floatingBar(legacyBackground: .clear) {
                VStack(spacing: 8) {
                    ToastArea()
                    if !limits.isEmpty, !showsRow, !(searches && Self.searchSharesBottomBar) {
                        LimitsCapsule(limits: limits) { path = [.limits] }
                    }
                }
                .padding(.vertical, 8)
            }
            .task {
                while !Task.isCancelled {
                    try? await Task.sleep(for: .seconds(20))
                    minute += 1
                }
            }
    }

    private static var searchSharesBottomBar: Bool {
        if #available(iOS 26.0, *) { true } else { false }
    }

    // MARK: - States

    @ViewBuilder
    private func content(nowMs: Int64, limits: [LimitSummary]) -> some View {
        let sessions = model.missionState.sessions
        if !model.isDemoMode, case .revoked = onEnum(of: model.connectionState) {
            RevokedState()
        } else if !model.isUsable {
            UnpairedState()
        } else if !sessions.isEmpty {
            list(nowMs: nowMs, limits: limits)
        } else if model.isOffline {
            OfflineState(hostName: model.hostName, lastSeen: model.lastSeenLabel)
        } else if !model.missionState.isInitialLoaded {
            ContentUnavailableView {
                ProgressView().controlSize(.large)
            } description: {
                Text(L10n.agentsConnecting(model.hostName)).foregroundStyle(Color.quietText)
            }
            .background(Color(.systemGroupedBackground))
        } else {
            quiet(nowMs: nowMs)
        }
    }

    private func list(nowMs: Int64, limits: [LimitSummary]) -> some View {
        let groups = visibleGroups(nowMs: nowMs)
        return List {
            StatusSection(path: $path, needsYou: Int(model.missionState.needsYouCount) > 0)
            ForEach(groups, id: \.group.section) { item in
                Section {
                    ForEach(item.rows, id: \.sessionKey) { row in
                        SessionRowButton(row: row, isDimmed: model.isOffline, path: $path)
                    }
                } header: {
                    header(item.group)
                }
            }
            if !limits.isEmpty {
                Section {
                    Button { path = [.limits] } label: {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(L10n.limitsTitle).font(.headline)
                            ForEach(limits, id: \.agent.name) { limit in
                                Text(limit.barLine).font(.subheadline)
                                    .foregroundStyle(limit.isLow ? Color.limitLow : Color.quietText)
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .foregroundStyle(.primary)
                }
            }
        }
        .listStyle(.insetGrouped)
        .listSectionSpacing(.compact)
        .refreshable { await refresh() }
        .overlay {
            if groups.isEmpty, !query.isEmpty { ContentUnavailableView.search(text: query) }
        }
    }

    private func quiet(nowMs: Int64) -> some View {
        List {
            StatusSection(path: $path, needsYou: false, isQuiet: true)
            ContentUnavailableView {
                Label(L10n.agentsEmptyTitle, systemImage: "moon.zzz")
            } description: {
                Text(model.isCloud ? L10n.cloudEmptyText : L10n.agentsEmptyText(model.hostName))
                    .foregroundStyle(Color.quietText)
            }
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, minHeight: 440)
            .listRowBackground(Color.clear)
        }
        .listStyle(.insetGrouped)
        .refreshable { await refresh() }
    }

    @ViewBuilder
    private func header(_ group: InboxGroup) -> some View {
        if group.section == .failed, model.missionState.dismissibleErrorSessions.count > 1, !model.isOffline {
            HStack {
                ListTitle(group.title)
                Spacer()
                Button(L10n.agentsClearFailed) {
                    HerdallHaptics.tick()
                    model.dismissAllErrors()
                }
                .font(.subheadline)
                .textCase(nil)
            }
        } else {
            ListTitle(group.title)
        }
    }

    private struct VisibleGroup {
        let group: InboxGroup
        let rows: [InboxRow]
    }

    private func visibleGroups(nowMs: Int64) -> [VisibleGroup] {
        let groups = model.missionState.inboxSections(
            seenOutcomes: model.seenOutcomesKotlinMap,
            nowMs: nowMs,
            hostName: nil
        )
        let words = query.split(separator: " ").map(String.init)
        return groups.compactMap { group in
            let rows = group.rows.filter { row in
                let text = [row.title, row.line, row.repoName, row.agentName, row.session.gitBranch ?? ""]
                    .joined(separator: " ")
                return words.allSatisfy { text.localizedStandardContains($0) }
            }
            return rows.isEmpty ? nil : VisibleGroup(group: group, rows: rows)
        }
    }

    private func refresh() async {
        guard !model.isDemoMode else { return }
        model.retryNow()
        // The connection reports back on its own; keep the spinner long enough to be seen.
        try? await Task.sleep(for: .seconds(1))
    }
}

// MARK: - Line under the title

/// One or two quiet lines above the sections: sample data, connection, what happened while away.
private struct StatusSection: View {
    @Binding var path: [Route]
    let needsYou: Bool
    var isQuiet = false
    @Environment(HerdallAppModel.self) private var model

    var body: some View {
        Section {
            if model.isDemoMode {
                ActionLine(text: L10n.agentsDemoLine, action: L10n.agentsDemoPair) {
                    model.exitDemoMode()
                    model.showPairSheet = true
                }
                .plainRow()
            }
            if model.isOffline {
                ActionLine(text: model.offlineText, action: L10n.commonRetry) { model.retryNow() }.plainRow()
            } else if !model.isDemoMode, model.isConnecting {
                line(L10n.agentsConnecting(model.hostName))
            }
            if let error = model.actionError, !error.isEmpty {
                ProblemLine(
                    message: error,
                    retry: model.canRetryActionError ? { model.retryActionError() } : nil,
                    dismiss: { model.clearActionError() }
                )
                .plainRow()
            }
            if let digest = digestText {
                HStack(alignment: .firstTextBaseline) {
                    Text(digest).frame(maxWidth: .infinity, alignment: .leading)
                    Button(L10n.commonDismiss, systemImage: "xmark") { model.dismissCatchUpDigest() }
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderless)
                        .frame(minWidth: 44, minHeight: 44)
                }
                .font(.subheadline)
                .foregroundStyle(Color.quietText)
                .plainRow()
            } else if !needsYou, !isQuiet, !model.isOffline {
                line(L10n.agentsNothingNeedsYou)
            }
            if !model.isDemoMode, !model.isOffline, onBattery {
                line(L10n.agentsOnBattery(model.hostName))
            }
        }
        .listSectionSeparator(.hidden)
    }

    private func line(_ text: String) -> some View {
        Text(text).font(.subheadline).foregroundStyle(Color.quietText).plainRow()
    }

    private var onBattery: Bool {
        guard let power = model.missionState.host.power else { return false }
        let isWorking = model.missionState.sessions.values.contains { $0.status == .running }
        return isWorking && !power.onAc && !power.awakeGuardActive
    }

    private var digestText: String? {
        guard let digest = model.catchUpDigest, digest.hasNoteworthyActivity else { return nil }
        var parts: [String] = []
        if digest.completedTurns > 0 { parts.append(L10n.agentsAwayDone(Int(digest.completedTurns))) }
        if digest.errorCount > 0 { parts.append(L10n.agentsAwayFailed(Int(digest.errorCount))) }
        if digest.waitingCount > 0 { parts.append(L10n.agentsAwayWaiting(Int(digest.waitingCount))) }
        if parts.isEmpty { parts.append(L10n.agentsAwayFiles(Int(digest.filesTouchedCount))) }
        return L10n.agentsAwayLine(parts.joined(separator: ", "))
    }
}

private extension View {
    /// Text on the list background instead of in a card.
    func plainRow() -> some View {
        frame(maxWidth: .infinity, alignment: .leading)
            .listRowInsets(EdgeInsets(top: 2, leading: 4, bottom: 2, trailing: 4))
            .listRowBackground(Color.clear)
            .listRowSeparator(.hidden)
    }

    /// iOS 26: the field shares the bottom bar with the limits. Before: under the title.
    @ViewBuilder
    func agentSearch(
        isOn: Bool,
        query: Binding<String>,
        limits: [LimitSummary],
        openLimits: @escaping () -> Void
    ) -> some View {
        if !isOn {
            self
        } else if #available(iOS 26.0, *) {
            searchable(text: query, prompt: L10n.agentsSearch)
                .searchToolbarBehavior(.minimize)
                .toolbar {
                    if !limits.isEmpty {
                        ToolbarItem(placement: .bottomBar) {
                            Button(action: openLimits) { LimitsLine(limits: limits).padding(.horizontal, 6) }
                        }
                    }
                    ToolbarSpacer(.flexible, placement: .bottomBar)
                    DefaultToolbarItem(kind: .search, placement: .bottomBar)
                }
        } else {
            searchable(text: query, prompt: L10n.agentsSearch)
        }
    }
}

// MARK: - Rows

struct SessionRowButton: View {
    let row: InboxRow
    let isDimmed: Bool
    @Binding var path: [Route]
    @Environment(HerdallAppModel.self) private var model

    private var key: String { row.sessionKey }

    var body: some View {
        Button { path = [.session(key)] } label: { AgentRow(row: row, isDimmed: isDimmed) }
            .foregroundStyle(.primary)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(row.accessibilityLabel)
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { path = [.session(key)] }
            .swipeActions(edge: .trailing, allowsFullSwipe: row.isUnread) {
                if !isDimmed {
                    if row.isUnread { seenButton.tint(.accentColor) }
                    if let gate = openGate { deferButton(gate).tint(.accentColor) }
                    muteButton.tint(.gray)
                }
            }
            .swipeActions(edge: .leading, allowsFullSwipe: true) {
                if !isDimmed { pinButton.tint(.gray) }
            }
            .contextMenu {
                if !isDimmed {
                    if row.isUnread { seenButton }
                    if let gate = openGate { deferButton(gate) }
                    pinButton
                    muteButton
                    if row.session.canDismiss {
                        Divider()
                        Button(L10n.menuDismiss, systemImage: "xmark", role: .destructive) {
                            model.dismissEnded(key)
                        }
                    }
                }
            }
    }

    /// Giving a request back to the computer is safe to swipe. Allow and Deny never are.
    private var openGate: PendingGateInfo? {
        let state = row.session.answerState(
            capabilities: model.hostCapabilities,
            hostName: model.hostName,
            nowMs: currentTimeMs()
        )
        return state?.canAnswerHere == true ? row.session.waiting?.gate : nil
    }

    private var seenButton: some View {
        Button(L10n.agentsMarkSeen, systemImage: "checkmark") { model.markOutcomeSeen(row.session) }
    }

    private func deferButton(_ gate: PendingGateInfo) -> some View {
        Button(L10n.requestAnswerOnShort, systemImage: "desktopcomputer") {
            HerdallHaptics.tick()
            model.decideGate(gate, decision: .deferLocal)
        }
    }

    private var pinButton: some View {
        Button(row.isPinned ? L10n.menuUnpin : L10n.menuPin, systemImage: row.isPinned ? "pin.slash" : "pin") {
            model.pinSession(key, pinned: !row.isPinned)
        }
    }

    private var muteButton: some View {
        Button(row.isMuted ? L10n.menuUnmute : L10n.menuMute, systemImage: row.isMuted ? "bell" : "bell.slash") {
            model.muteSession(key, muted: !row.isMuted)
        }
    }
}

struct AgentRow: View {
    let row: InboxRow
    /// Old numbers while the computer is away. The text turns quiet but stays easy to read.
    let isDimmed: Bool
    @Environment(\.dynamicTypeSize) private var typeSize

    private var needsYou: Bool { row.section == .needsYou }
    private var mainColor: Color { isDimmed ? .quietText : .primary }
    private var mark: some View {
        StateMark(kind: StateMarkKind(row.section)).opacity(isDimmed ? 0.5 : 1)
    }

    var body: some View {
        if typeSize.isAccessibilitySize {
            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    mark
                    Spacer()
                    trailing
                }
                Text(row.title).font(.headline).foregroundStyle(mainColor)
                lines
            }
            .padding(.vertical, 4)
        } else {
            HStack(alignment: .top, spacing: 12) {
                mark.padding(.top, 1)
                VStack(alignment: .leading, spacing: 3) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(row.title).font(.headline).foregroundStyle(mainColor).lineLimit(1)
                        Spacer(minLength: 0)
                        trailing
                    }
                    lines
                }
            }
            .padding(.vertical, 1)
        }
    }

    @ViewBuilder
    private var lines: some View {
        let maxLines = typeSize.isAccessibilitySize ? nil : (needsYou ? 2 : 1)
        if needsYou {
            Text(row.line).font(.subheadline).foregroundStyle(mainColor).lineLimit(maxLines)
            Text(row.repoName == row.agentName ? row.agentName : "\(row.repoName) · \(row.agentName)")
                .font(.subheadline).foregroundStyle(Color.quietText).lineLimit(maxLines)
        } else {
            Text("\(row.line) · \(row.repoName)")
                .font(.subheadline).foregroundStyle(Color.quietText).lineLimit(maxLines)
        }
    }

    private var trailing: some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            if row.isPinned { Image(systemName: "pin.fill").imageScale(.small) }
            if row.isMuted { Image(systemName: "bell.slash.fill").imageScale(.small) }
            Text(row.timeLabel).monospacedDigit()
        }
        .font(.subheadline)
        .foregroundStyle(Color.quietText)
        .fixedSize()
    }
}

// MARK: - Limits

struct LimitsCapsule: View {
    let limits: [LimitSummary]
    let open: () -> Void

    var body: some View {
        Button(action: open) {
            // With the reset time of a low limit when there is room for it.
            ViewThatFits(in: .horizontal) {
                LimitsLine(limits: limits, showsReset: true)
                LimitsLine(limits: limits)
            }
            .frame(minHeight: 28)
        }
        .secondaryActionStyle(floats: true)
        .controlSize(.large)
        .foregroundStyle(.primary)
        .padding(.horizontal)
    }
}

/// "Claude 24% left until 16:40  Codex 82%": the tightest account first, with the percentages in
/// bold and a low one in the colour the Limits screen uses for it.
private struct LimitsLine: View {
    let limits: [LimitSummary]
    var showsReset = false

    var body: some View {
        HStack(spacing: 16) {
            ForEach(Array(limits.prefix(2).enumerated()), id: \.offset) { index, limit in
                let left = Text(index == 0 ? limit.leftLine : percent(limit)).bold()
                    .foregroundStyle(limit.isLow ? Color.limitLow : .primary)
                if showsReset, limit.isLow, let reset = ResetText.short(limit.resetsAtMsOrZero) {
                    Text("\(limit.agentName) \(left) \(reset)")
                } else {
                    Text("\(limit.agentName) \(left)")
                }
            }
        }
        .font(.subheadline)
        .monospacedDigit()
        .lineLimit(1)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(limits.map(\.accessibilityLabel).joined(separator: ". "))
        .accessibilityHint(L10n.agentsSpokenShowsLimits)
    }

    private func percent(_ limit: LimitSummary) -> String {
        String(limit.shortBarLine.dropFirst(limit.agentName.count)).trimmingCharacters(in: .whitespaces)
    }
}

// MARK: - Computers

private struct ComputerMenu: View {
    @Binding var path: [Route]
    @Environment(HerdallAppModel.self) private var model

    var body: some View {
        Menu {
            Picker(L10n.agentsSwitchComputer, selection: selection) {
                ForEach(model.pairedHosts, id: \.hostId) { host in
                    Text(host.hostName).tag(Optional(host.hostId))
                }
            }
            Button(L10n.agentsManageComputers, systemImage: "gearshape") { path = [.settings] }
        } label: {
            HStack(spacing: 6) {
                Image(systemName: model.isCloud ? "cloud" : "desktopcomputer")
                Text(model.hostName).lineLimit(1)
            }
        }
        .accessibilityLabel(L10n.agentsSwitchComputer)
        .accessibilityValue(model.hostName)
    }

    private var selection: Binding<String?> {
        Binding { model.activeHostId } set: { next in
            if let next, next != model.activeHostId { model.switchHost(next) }
        }
    }
}

// MARK: - Empty states

private struct UnpairedState: View {
    @Environment(HerdallAppModel.self) private var model

    var body: some View {
        ScrollingState {
            ContentUnavailableView {
                Label(L10n.agentsUnpairedTitle, systemImage: "desktopcomputer.and.arrow.down")
            } description: {
                VStack(spacing: 12) {
                    Text(L10n.agentsUnpairedText).foregroundStyle(Color.quietText)
                    if let host = model.discoveredLanHost, !host.isEmpty {
                        Text(L10n.agentsUnpairedFound(host)).fontWeight(.medium).foregroundStyle(.primary)
                    }
                    // Why the last entry is gone, when the cloud link was turned off on another device.
                    if let error = model.actionError, !error.isEmpty {
                        ProblemLine(message: error, dismiss: { model.clearActionError() }).foregroundStyle(.primary)
                    }
                }
            } actions: {
                StateActions(
                    primary: L10n.agentsUnpairedScan,
                    onPrimary: { model.showPairSheet = true },
                    secondary: L10n.agentsUnpairedDemo,
                    onSecondary: { model.enterDemoMode() }
                )
            }
        }
    }
}

private struct RevokedState: View {
    @Environment(HerdallAppModel.self) private var model

    var body: some View {
        ScrollingState {
            ContentUnavailableView {
                Label(L10n.agentsRevokedTitle, systemImage: "lock.slash")
            } description: {
                Text(L10n.agentsRevokedText).foregroundStyle(Color.quietText)
            } actions: {
                StateActions(
                    primary: L10n.agentsRevokedPair,
                    onPrimary: { model.showPairSheet = true },
                    secondary: L10n.agentsRevokedForget,
                    onSecondary: { model.unpair() }
                )
            }
        }
    }
}

private struct OfflineState: View {
    let hostName: String
    let lastSeen: String?
    @Environment(HerdallAppModel.self) private var model

    var body: some View {
        ScrollingState {
            ContentUnavailableView {
                Label(L10n.agentsOffline(hostName), systemImage: "wifi.slash")
            } description: {
                VStack(spacing: 8) {
                    if let lastSeen { Text(L10n.agentsLastSeen(lastSeen)).foregroundStyle(Color.quietText) }
                    Text(L10n.agentsOfflineText).foregroundStyle(Color.quietText)
                }
            } actions: {
                StateActions(primary: L10n.commonRetry, onPrimary: { model.retryNow() })
            }
        }
    }
}

private struct StateActions: View {
    let primary: String
    let onPrimary: () -> Void
    var secondary: String?
    var onSecondary: () -> Void = {}

    var body: some View {
        VStack(spacing: 8) {
            Button(action: onPrimary) { Text(primary).padding(.horizontal, 12) }
                .fontWeight(.semibold)
                .primaryActionStyle()
                .controlSize(.large)
            if let secondary {
                Button(secondary, action: onSecondary).buttonStyle(.textAction)
            }
        }
        .padding(.top, 8)
    }
}

/// Centres a state, and lets it scroll when large text makes it taller than the screen.
private struct ScrollingState<Content: View>: View {
    @ViewBuilder var content: Content

    var body: some View {
        GeometryReader { geo in
            ScrollView {
                content.frame(maxWidth: .infinity, minHeight: geo.size.height)
            }
            .scrollBounceBehavior(.basedOnSize)
        }
        .background(Color(.systemGroupedBackground))
    }
}

/// The one confirmation line above whatever floats at the bottom.
struct ToastArea: View {
    @Environment(HerdallAppModel.self) private var model
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            if let text = model.confirmation {
                Toast(message: text, symbol: model.confirmationSymbol)
                    .transition(reduceMotion ? .opacity : .move(edge: .bottom).combined(with: .opacity))
                    .onTapGesture { model.clearConfirmation() }
            }
        }
        .animation(.default, value: model.confirmation)
    }
}
