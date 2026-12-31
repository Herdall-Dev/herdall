import HerdallShared
import PhotosUI
import SwiftUI

/// One session: what it needs, what it did or what it is doing, and the one thing to do about it.
struct SessionView: View {
    let sessionKey: String
    let linkedGateId: String?
    @Binding var path: [Route]
    @Binding var screenshotDraft: ScreenshotDraft?

    @Environment(HerdallAppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.openURL) private var openURL
    @State private var answer = AnswerFlow()
    /// The note or reply being written. An answer is typed into `answer`, so a request that comes in
    /// between neither takes this text for its answer nor throws it away.
    private var message: String {
        get { model.messageDrafts[sessionKey] ?? "" }
        nonmutating set { model.messageDrafts[sessionKey] = newValue.isEmpty ? nil : newValue }
    }
    @State private var handoffTarget: AgentKind?
    /// Set while the note sheet is open. Kept from when it opened: the agent may finish meanwhile.
    @State private var noteMode: SteeringMode?
    @State private var picksPhoto = false
    @State private var photo: PhotosPickerItem?
    @State private var second = 0
    /// Above zero for a moment after a request appeared or took the place of another one.
    @State private var settling = 0

    /// The request on screen stays there while its answer is on the way.
    private var session: SessionSnapshot? {
        if let held = answer.heldSession { return held }
        return model.session(sessionKey)
    }

    var body: some View {
        let _ = second
        Group {
            if let session {
                screen(SessionScreen(session: session, model: model, nowMs: currentTimeMs()))
            } else if model.missionState.isInitialLoaded {
                ContentUnavailableView(L10n.requestGone, systemImage: "tray")
            } else {
                ProgressView().accessibilityLabel(L10n.detailLoading)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(.systemGroupedBackground))
        .navigationBarTitleDisplayMode(.inline)
        .task(id: session?.waiting?.gate?.gateId) {
            // A countdown needs every second, the other time labels do not.
            let step: Duration = session?.waiting?.gate == nil ? .seconds(20) : .seconds(1)
            while !Task.isCancelled {
                try? await Task.sleep(for: step)
                second += 1
            }
        }
        .onDisappear {
            if !path.contains(.session(sessionKey)) { model.clearHandoff() }
        }
    }

    // MARK: - Layout

    private func screen(_ s: SessionScreen) -> some View {
        // Large text leaves room for little more than the title, so the request comes right after it.
        let asksFirst = typeSize.isAccessibilitySize && s.session.status == .waitingInput
        return ScrollViewReader { page in
            ScrollView {
                VStack(alignment: .leading, spacing: 20) {
                    VStack(alignment: .leading, spacing: 5) {
                        SessionTitle(session: s.session)
                        if !asksFirst { SessionPlace(session: s.session, statusLine: s.statusLine) }
                    }
                    notices(s)
                    content(s)
                    if asksFirst {
                        SessionPlace(session: s.session, statusLine: s.statusLine)
                        pinnedExtras(s)
                    }
                    SessionExtras(session: s.session, path: $path)
                }
                .padding(.horizontal)
                .padding(.bottom, 24)
                .id(Self.top)
                .frame(maxWidth: 680, alignment: .leading)
                .frame(maxWidth: .infinity)
            }
            .onChange(of: model.actionError) { _, error in
                guard error?.isEmpty == false else { return }
                // The problem is at the top, and the button that failed can be far below it.
                withAnimation(reduceMotion ? nil : .snappy) { page.scrollTo(Self.top, anchor: .top) }
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .bottomEdge(hard: s.canAnswer || s.offersHandoff)
        .floatingBar(legacyBackground: hasBar(s) ? AnyShapeStyle(.bar) : AnyShapeStyle(.clear)) { bar(s) }
        .navigationTitle(s.title)
        .hidesBarTitle()
        .toolbar {
            // The menu of a cloud session has only what needs its place in the list.
            if s.session.cloud == nil || model.isListed(sessionKey) {
                ToolbarItem(placement: .topBarTrailing) { menu(s) }
            }
        }
        .sheet(isPresented: Binding { noteMode != nil } set: { if !$0 { noteMode = nil } }) {
            if let noteMode { NoteSheet(session: s.session, box: s.box, mode: noteMode) }
        }
        #if DEBUG
        .task { if DebugLaunch.sheet == "note" { noteMode = s.box.noteMode ?? .whisper } }
        #endif
        .photosPicker(isPresented: $picksPhoto, selection: $photo, matching: .images)
        .onChange(of: photo) { _, item in annotate(item) }
        .onChange(of: s.answerState?.capability) { old, new in
            guard old == .answerHere, new == .timedOut, !answer.isBusy, let state = s.answerState else { return }
            answer.isAskingWhy = false
            HerdallHaptics.warning()
            AccessibilityNotification.Announcement(state.sentence).post()
        }
        .onChange(of: model.session(sessionKey)?.waiting?.gate?.gateId) { _, next in
            guard next != nil, answer.result != nil else { return }
            showNextOfSameSession()
        }
        .onChange(of: s.session.brakePending) { _, pending in
            if pending { AccessibilityNotification.Announcement(L10n.detailPauses).post() }
        }
        .onChange(of: s.gate?.gateId) { _, new in
            if new != nil { settle() }
            if !answer.isBusy { answer.reset() }
        }
    }

    private static let top = "top"

    @ViewBuilder
    private func notices(_ s: SessionScreen) -> some View {
        if model.isOffline {
            ActionLine(text: model.offlineText, action: L10n.commonRetry) { model.retryNow() }
                .padding(.horizontal, 4)
        }
        if let error = model.actionError, !error.isEmpty {
            // SECURITY: Retry reconnects and refreshes the request. It never sends an answer again.
            ProblemLine(
                message: error,
                retry: model.canRetryActionError ? { model.retryActionError() } : nil,
                dismiss: { model.clearActionError() }
            )
            .padding(.horizontal, 4)
        }
        if let linkedGateId, linkedGateId != s.gate?.gateId, model.missionState.isInitialLoaded,
           !answer.wasUsed
        {
            QuietLine(HostProblemKt.requestNoLongerOpenText())
        }
        SessionNotices(session: s.session, path: $path)
    }

    @ViewBuilder
    private func content(_ s: SessionScreen) -> some View {
        switch s.session.status {
        case .waitingInput:
            RequestContent(screen: s, answer: answer) { answers in
                send(s, .allow, answers: answers)
            }
            .disabled(settling > 0 || model.isOffline)
        case .error:
            FailedContent(screen: s, target: $handoffTarget, path: $path)
        case .running:
            WorkingContent(session: s.session)
        default:
            FinishedContent(session: s.session, path: $path)
        }
        if s.session.status != .waitingInput, !s.box.isAvailable, !s.offersHandoff, !s.waitsForLimit,
           let reason = s.box.reason, !reason.isEmpty
        {
            QuietLine(reason)
        }
    }

    /// At accessibility sizes only the answer itself stays pinned; the rest scrolls with the text.
    @ViewBuilder
    private func pinnedExtras(_ s: SessionScreen) -> some View {
        if s.canAnswer, !answer.isBusy, !model.isOffline, let gate = s.gate {
            VStack(alignment: .leading, spacing: 4) {
                AnswerTimer(gate: gate, nowMs: s.nowMs)
                AnswerOnComputerButton(hostName: s.hostName) { send(s, .deferLocal) }
                    .padding(.horizontal, 4)
            }
        }
    }

    // MARK: - Bottom bar

    private func hasBar(_ s: SessionScreen) -> Bool {
        answer.isBusy || s.canAnswer || s.offersHandoff || s.cloudUrl != nil
            || (s.session.status != .waitingInput && s.box.isAvailable)
    }

    private func bar(_ s: SessionScreen) -> some View {
        VStack(spacing: 8) {
            ToastArea()
            if answer.isBusy {
                AnswerProgress(answer: answer, next: nextRequest(after: s.session)) { key in
                    path = [.session(key)]
                }
            } else if s.canAnswer, let gate = s.gate {
                // SECURITY: a hold or an open confirmation must end with the request it was for.
                answerBar(s, gate).id(gate.gateId).disabled(settling > 0 || model.isOffline)
            } else if s.offersHandoff {
                HandoffBar(screen: s, target: handoffTarget)
            } else if s.session.status != .waitingInput, s.box.isAvailable {
                MessageBar(
                    prompt: s.box.placeholder, text: Binding { message } set: { message = $0 },
                    isBusy: model.steeringBusy || model.isOffline
                ) {
                    sendMessage(s)
                }
            } else if let url = s.cloudUrl {
                Button { openURL(url) } label: {
                    Text(L10n.detailOpenInAgent(s.session.plainAgentName)).multilineTextAlignment(.center).frame(maxWidth: .infinity)
                }
                .fontWeight(.semibold)
                .primaryActionStyle()
                .controlSize(.large)
            }
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .frame(maxWidth: 680)
        .frame(maxWidth: .infinity)
    }

    @ViewBuilder
    private func answerBar(_ s: SessionScreen, _ gate: PendingGateInfo) -> some View {
        let isLarge = typeSize.isAccessibilitySize
        VStack(spacing: isLarge ? 8 : 4) {
            if model.isOffline {
                // The page says it as well, but that can be scrolled away.
                if !isLarge {
                    QuietLine(L10n.agentsOffline(s.hostName))
                        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                }
            } else if !isLarge {
                AnswerTimer(gate: gate, nowMs: s.nowMs)
            }
            if gate.asksQuestions {
                if gate.isOneTapQuestion {
                    let question = gate.questions[0].question
                    let typed = Binding { answer.typed[question] ?? "" } set: { answer.typed[question] = $0 }
                    MessageBar(prompt: s.box.placeholder, text: typed) {
                        let text = typed.wrappedValue.trimmingCharacters(in: .whitespacesAndNewlines)
                        send(s, .allow, answers: [question: text])
                    }
                } else {
                    Button { send(s, .allow, answers: answer.answers(for: gate)) } label: {
                        Text(L10n.requestSendAnswers).multilineTextAlignment(.center).frame(maxWidth: .infinity)
                    }
                    .fontWeight(.semibold)
                    .primaryActionStyle()
                    .controlSize(.large)
                    .disabled(answer.answers(for: gate).count < gate.questions.count)
                }
            } else if answer.isAskingWhy {
                DenyStep(gate: gate, agent: s.session.plainAgentName, answer: answer) { reason in
                    send(s, .deny, reason: reason)
                }
            } else {
                AnswerButtons(
                    gate: gate,
                    deny: { withAnimation(.snappy) { answer.isAskingWhy = true } },
                    allow: { send(s, .allow) }
                )
            }
            if !isLarge, !answer.isAskingWhy {
                AnswerOnComputerButton(hostName: s.hostName) { send(s, .deferLocal) }
            }
        }
    }

    private func nextRequest(after session: SessionSnapshot) -> InboxRow? {
        let groups = model.missionState.inboxSections(
            seenOutcomes: model.seenOutcomesKotlinMap, nowMs: currentTimeMs(), hostName: nil
        )
        return groups.first { $0.section == .needsYou }?.rows
            .first { $0.sessionKey != session.sessionKey && !$0.isMuted }
    }

    // MARK: - Sending

    private func send(
        _ s: SessionScreen,
        _ decision: GateDecision,
        reason: String? = nil,
        answers: [String: String]? = nil
    ) {
        // SECURITY: only for the request that was on screen when the finger went down.
        guard let gate = s.gate, !answer.isBusy, settling == 0, !model.isOffline,
              model.session(sessionKey)?.waiting?.gate?.gateId == gate.gateId
        else { return }
        let remembers = decision == .allow && gate.canRemember && answer.remembers
        let continued = s.session.continuedNotice(denied: decision == .deny)
        model.clearActionError()
        decision == .deny ? HerdallHaptics.warning() : HerdallHaptics.confirm()
        withAnimation(.snappy) { answer.begin(with: s.session) }
        model.decideGate(
            gate, decision: decision, reason: reason, answers: answers, rememberForSession: remembers
        )
        Task {
            // Long enough to read "Sending", then as long as the computer needs.
            try? await Task.sleep(for: .milliseconds(700))
            let arrived = await model.answerArrived(gate)
            guard arrived, decision != .deferLocal else {
                withAnimation(.snappy) { arrived ? answer.reset() : answer.release() }
                if arrived { announceWhereItWaits() }
                return
            }
            HerdallHaptics.success()
            withAnimation(.snappy) { answer.finish(continued) }
            AccessibilityNotification.Announcement(continued).post()
            showNextOfSameSession()
            guard answer.result != nil, nextRequest(after: s.session) == nil else { return }
            try? await Task.sleep(for: .milliseconds(1600))
            // Back to the list, unless something else was opened in the meantime.
            if path == [.session(sessionKey)], answer.result != nil { path = [] }
        }
    }

    /// The same agent already asks the next thing: show that instead of the old answer.
    private func showNextOfSameSession() {
        guard let next = model.session(sessionKey)?.waiting?.gate?.gateId,
              next != answer.heldSession?.waiting?.gate?.gateId
        else { return }
        withAnimation(.snappy) { answer.reset() }
    }

    /// A tap meant for what was there before must not land on the new request.
    private func settle() {
        settling += 1
        Task {
            try? await Task.sleep(for: .milliseconds(500))
            settling -= 1
        }
    }

    private func announceWhereItWaits() {
        guard let session else { return }
        let state = session.answerState(
            capabilities: model.hostCapabilities, hostName: model.hostName, nowMs: currentTimeMs()
        )
        if let state { AccessibilityNotification.Announcement(state.sentence).post() }
    }

    private func sendMessage(_ s: SessionScreen) {
        let text = message.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        HerdallHaptics.confirm()
        model.clearActionError()
        let isOnItsWay = if s.box.kind == .reply {
            model.replyIdleSession(sessionKey: sessionKey, text: text)
        } else if let mode = s.box.noteMode {
            model.enqueueSteering(sessionKey: sessionKey, mode: mode, text: text)
        } else {
            false
        }
        guard isOnItsWay else { return }
        message = ""
        Task {
            if await !model.messageArrived() {
                // Give the text back instead of losing it.
                if message.isEmpty { message = text }
            } else if s.box.kind != .reply, let done = s.box.noteConfirmation {
                model.confirm(done)
            }
        }
    }

    // MARK: - Menu

    private func menu(_ s: SessionScreen) -> some View {
        let session = s.session
        let caps = model.hostCapabilities
        // A session from the history has no place in the list to pin, mute or remove.
        let isListed = model.isListed(sessionKey)
        // Nothing here reaches the machine of a cloud session, and its events stay there.
        let isCloud = session.cloud != nil
        return Menu(L10n.menuMore, systemImage: "ellipsis") {
            // As on the list: while the computer is away nothing it has to do is offered.
            Section {
                if session.status == .running, caps.steeringEnabled, caps.canSteer, !session.brakePending, !isCloud {
                    Button(L10n.menuPause, systemImage: "pause") {
                        HerdallHaptics.tick()
                        model.requestSafeBrake(sessionKey: sessionKey)
                    }
                }
                if let mode = s.box.noteMode {
                    Button(L10n.menuNote, systemImage: "text.bubble") { noteMode = mode }
                }
                if !session.isCustomRun, !isCloud {
                    Button(L10n.menuHandoff, systemImage: "arrow.left.arrow.right") {
                        model.openHandoff(sessionKey: sessionKey)
                    }
                }
                if caps.inboxEnabled, isListed, !isCloud {
                    Button(L10n.menuScreenshot, systemImage: "photo") { picksPhoto = true }
                }
            }
            .disabled(model.isOffline)
            Section {
                if session.status == .running, !isCloud {
                    Toggle(L10n.menuNotifyDone, systemImage: "bell.badge", isOn: Binding {
                        session.watched
                    } set: { model.watchTurn(sessionKey, watched: $0) })
                }
                if isListed {
                    Button(session.pinned ? L10n.menuUnpin : L10n.menuPin,
                           systemImage: session.pinned ? "pin.slash" : "pin") {
                        model.pinSession(sessionKey, pinned: !session.pinned)
                    }
                    Button(session.muted ? L10n.menuUnmute : L10n.menuMute,
                           systemImage: session.muted ? "bell" : "bell.slash") {
                        model.muteSession(sessionKey, muted: !session.muted)
                    }
                }
            }
            .disabled(model.isOffline)
            if !isCloud {
                Section {
                    Button(L10n.menuActivity, systemImage: "clock") { path.append(.activity(sessionKey)) }
                }
            }
            if isListed, session.canDismiss {
                Section {
                    Button(L10n.menuDismiss, systemImage: "xmark", role: .destructive) {
                        model.dismissEnded(sessionKey)
                        path = []
                    }
                }
                .disabled(model.isOffline)
            }
        }
    }

    private func annotate(_ item: PhotosPickerItem?) {
        guard let item else { return }
        photo = nil
        Task {
            guard let data = try? await item.loadTransferable(type: Data.self) else {
                model.reportProblem(L10n.screenshotBroken)
                return
            }
            screenshotDraft = ScreenshotDraft(data: data, sessionKey: sessionKey, caption: message)
        }
    }
}

/// Everything the screen derives from the session, worked out once per update.
@MainActor
struct SessionScreen {
    let session: SessionSnapshot
    let nowMs: Int64
    let hostName: String
    let title: String
    let statusLine: String
    let answerState: AnswerState?
    let box: MessageBox
    /// What to do first after a usage limit; nil while no limit stopped the session, and in the cloud,
    /// where nobody can wait at its window or hand it off.
    let limitAdvice: LimitAdvice?
    /// A stopped agent whose work another agent can take over is the main thing to offer, unless it
    /// usually continues by itself soon.
    let offersHandoff: Bool

    init(session: SessionSnapshot, model: HerdallAppModel, nowMs: Int64) {
        let caps = model.hostCapabilities
        let host = model.hostName
        let isCloud = session.cloud != nil
        let advice = isCloud ? nil : session.limitAdvice(quotas: model.missionState.quotas, nowMs: nowMs)
        let box = session.messageBox(capabilities: caps, hostName: host, nowMs: nowMs, limitAdvice: advice)
        self.session = session
        self.nowMs = nowMs
        self.hostName = host
        self.title = session.displayTitle
        self.statusLine = session.detailStatusLine(hostName: host, nowMs: nowMs)
        self.answerState = session.answerState(capabilities: caps, hostName: host, nowMs: nowMs)
        self.box = box
        self.limitAdvice = advice
        self.offersHandoff = session.status == .error && !session.isCustomRun && !box.isAvailable && !isCloud
            && advice?.isWait != true
            && (model.showHandoffPrompts || session.isQuotaLimitError)
    }

    var waitsForLimit: Bool { limitAdvice?.isWait == true }
    var gate: PendingGateInfo? { session.waiting?.gate }
    /// The page of a cloud session at its own service, where it can be answered.
    var cloudUrl: URL? {
        guard let raw = session.cloud?.url, let url = URL(string: raw), url.scheme == "https" else { return nil }
        return url
    }
    var canAnswer: Bool { answerState?.canAnswerHere == true && gate != nil }
}

/// Where the answer to the open request is: being chosen, on its way, or delivered.
@MainActor
@Observable
final class AnswerFlow {
    var isAskingWhy = false
    var reason = ""
    var remembers = false
    var picked: [String: Set<String>] = [:]
    var typed: [String: String] = [:]
    private(set) var heldSession: SessionSnapshot?
    private(set) var result: String?
    /// True once this screen answered something, so it is not reported as answered elsewhere.
    private(set) var wasUsed = false

    var isBusy: Bool { heldSession != nil }

    func begin(with session: SessionSnapshot) {
        heldSession = session
        result = nil
        wasUsed = true
    }

    func finish(_ text: String) {
        result = text
    }

    /// The computer did not take it: everything that was typed or picked stays.
    func release() {
        heldSession = nil
        result = nil
    }

    func reset() {
        release()
        isAskingWhy = false
        reason = ""
        remembers = false
        picked = [:]
        typed = [:]
    }

    func toggle(_ option: String, in question: GateQuestionItem) {
        var current = picked[question.question] ?? []
        if question.multiSelect {
            if current.remove(option) == nil { current.insert(option) }
        } else {
            current = current.contains(option) ? [] : [option]
        }
        picked[question.question] = current
        if !current.isEmpty { typed[question.question] = "" }
    }

    /// Typed text wins over picked options; several options are joined in their own order.
    func answers(for gate: PendingGateInfo) -> [String: String] {
        var result: [String: String] = [:]
        for question in gate.questions {
            let text = (typed[question.question] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            let options = question.options.map(\.label).filter { picked[question.question]?.contains($0) == true }
            if !text.isEmpty {
                result[question.question] = text
            } else if !options.isEmpty {
                result[question.question] = options.joined(separator: ", ")
            }
        }
        return result
    }
}

extension PendingGateInfo {
    var asksQuestions: Bool { kind == .question && !questions.isEmpty }
    /// One question with one answer: tapping an option is the answer.
    var isOneTapQuestion: Bool { questions.count == 1 && !questions[0].multiSelect }
    var isHighRisk: Bool { riskLevel == .high }
    /// Never for high risk: the computer refuses such a rule as well.
    var canRemember: Bool { !isHighRisk && sessionRuleSuggestion?.isEmpty == false }
}

// MARK: - Small shared parts

struct SessionTitle: View {
    let session: SessionSnapshot

    var body: some View {
        Text(session.displayTitle)
            .font(.title2.bold())
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityAddTraits(.isHeader)
            .padding(.horizontal, 4)
    }
}

/// "api-gateway · feat/rate-limit" and "Claude on studio-mac · waiting 1m".
struct SessionPlace: View {
    let session: SessionSnapshot
    let statusLine: String

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            if !session.repoBranchLine.isEmpty {
                Text(session.repoBranchLine).foregroundStyle(Color.quietText)
            }
            Text(statusLine).foregroundStyle(Color.quietText)
        }
        .font(.subheadline)
        .fixedSize(horizontal: false, vertical: true)
        .padding(.horizontal, 4)
    }
}

/// A plain secondary sentence in the content.
struct QuietLine: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.subheadline)
            .foregroundStyle(Color.quietText)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 4)
    }
}
