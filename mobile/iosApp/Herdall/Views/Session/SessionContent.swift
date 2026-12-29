import HerdallShared
import SwiftUI

// MARK: - Working

/// Steps, or the line that says what the agent is doing when it has no plan.
struct WorkingContent: View {
    let session: SessionSnapshot

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            if session.planSteps.isEmpty {
                Text(session.inboxLine)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 4)
            } else {
                Card {
                    VStack(alignment: .leading, spacing: 14) {
                        ForEach(Array(session.planSteps.enumerated()), id: \.offset) { _, step in
                            StepRow(step: step)
                        }
                    }
                    .padding(16)
                }
                .accessibilityLabel(L10n.detailSteps)
            }
            if let run = session.run { RunProgress(run: run) }
            if !session.activeSubagents.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    // Without steps the line above already says it.
                    if !session.planSteps.isEmpty { CardTitle(L10n.detailSubagents) }
                    Card {
                        let all = session.activeSubagents
                        ForEach(Array(all.enumerated()), id: \.element.stableIdentity) { index, subagent in
                            if index > 0 { Divider().padding(.leading, 48) }
                            SubagentRow(subagent: subagent)
                        }
                    }
                }
            }
        }
    }
}

private extension ActiveSubagent {
    var stableIdentity: String { "\(id ?? "")-\(label ?? "")-\(startedAtMs)" }
}

private struct StepRow: View {
    let step: RunNode
    @ScaledMetric(relativeTo: .body) private var column: CGFloat = 20

    private enum Kind { case done, active, failed, pending }

    private var kind: Kind {
        switch step.state.lowercased() {
        case "done", "completed": .done
        case "active", "running", "in_progress": .active
        case "failed", "error": .failed
        default: .pending
        }
    }

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Group {
                switch kind {
                case .done: Image(systemName: "checkmark").foregroundStyle(Color.quietText)
                case .active: Image(systemName: "circle.fill").imageScale(.small).scaleEffect(0.6)
                case .failed: Image(systemName: "xmark").foregroundStyle(Color.stateFailed)
                case .pending: Color.clear.frame(height: 1)
                }
            }
            .font(.callout)
            .frame(width: column)
            Text(step.label)
                .fontWeight(kind == .active ? .semibold : .regular)
                .foregroundStyle(kind == .active || kind == .failed ? .primary : Color.quietText)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(step.label)
        .accessibilityValue(spokenState)
    }

    private var spokenState: String {
        switch kind {
        case .done: L10n.detailStepDone
        case .active: L10n.detailStepActive
        case .failed: L10n.detailStepFailed
        case .pending: L10n.detailStepPending
        }
    }
}

private struct SubagentRow: View {
    let subagent: ActiveSubagent

    private var mark: StateMarkKind {
        switch subagent.status {
        case .running: .working
        case .waiting: .needsYou
        case .done: .finished
        case .error: .failed
        }
    }

    private var spokenState: String {
        switch subagent.status {
        case .running: L10n.detailStepActive
        case .waiting: InboxSection.needsYou.title
        case .done: L10n.detailStepDone
        case .error: L10n.detailStepFailed
        }
    }

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            StateMark(kind: mark).padding(.top, 1)
            VStack(alignment: .leading, spacing: 2) {
                Text(subagent.displayLabel)
                if let activity = subagent.cleanActivity {
                    Text(activity).font(.subheadline).foregroundStyle(Color.quietText)
                }
            }
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            if let duration {
                Text(duration).font(.subheadline).monospacedDigit().foregroundStyle(Color.quietText)
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
        .accessibilityElement(children: .combine)
        .accessibilityValue(spokenState)
    }

    private var duration: String? {
        guard subagent.startedAtMs > 0 else { return nil }
        let end = subagent.isActive ? currentTimeMs() : max(subagent.updatedAtMsOrZero, subagent.startedAtMs)
        return InboxFormat.shared.duration(ms: end - subagent.startedAtMs)
    }
}

/// Progress and metrics of a tracked script or loop (`herdall run`).
private struct RunProgress: View {
    let run: RunMetadata

    var body: some View {
        let metrics = run.metrics.sorted { $0.key < $1.key }
        let progress = run.effectiveProgressFraction?.doubleValue
        if progress != nil || !metrics.isEmpty {
            Card {
                VStack(alignment: .leading, spacing: 12) {
                    if let progress {
                        ProgressView(value: min(max(progress, 0), 1)).tint(Color.quietText)
                    }
                    ForEach(metrics, id: \.key) { FactRow(title: $0.key, value: $0.value) }
                }
                .padding(16)
            }
        }
    }
}

// MARK: - Finished

struct FinishedContent: View {
    let session: SessionSnapshot
    @Binding var path: [Route]

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            if let text = session.outcomeMarkdown {
                OutcomeText(markdown: text).padding(.horizontal, 4)
            } else {
                Text(session.inboxLine)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 4)
            }
            ChangedFiles(session: session, path: $path)
        }
    }
}

extension SessionSnapshot {
    /// The agent's last message, in full when the computer sent it.
    var outcomeMarkdown: String? {
        for candidate in [lastOutcomeDetail, lastOutcomePreview] {
            let text = candidate?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            if !text.isEmpty { return text }
        }
        return nil
    }
}

// MARK: - Failed

struct FailedContent: View {
    let screen: SessionScreen
    @Binding var target: AgentKind?
    @Binding var path: [Route]

    @Environment(HerdallAppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var typeSize

    private var session: SessionSnapshot { screen.session }

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            VStack(alignment: .leading, spacing: 12) {
                Group {
                    Text(sentence)
                    if let advice = screen.limitAdvice?.sentence(nowMs: screen.nowMs) { Text(advice) }
                }
                .textSelection(.enabled)
                if screen.waitsForLimit, !session.isCustomRun {
                    Button(L10n.menuHandoff) { model.openHandoff(sessionKey: session.sessionKey) }
                        .font(.subheadline.weight(.medium))
                        .buttonStyle(.textAction)
                        .disabled(model.isOffline)
                }
            }
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 4)
            if let text = session.outcomeMarkdown, text != session.lastError {
                OutcomeText(markdown: text).padding(.horizontal, 4)
            }
            if screen.offersHandoff {
                ContinueWith(session: session, nowMs: screen.nowMs, target: $target)
                if typeSize.isAccessibilitySize, let target {
                    AskPlanButton(session: session, target: target).padding(.horizontal, 4)
                }
            }
            TitledFiles(session: session, path: $path)
        }
    }

    private var sentence: String {
        let error = session.lastError?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let what = if session.isQuotaLimitError {
            L10n.detailHitLimit(session.plainAgentName)
        } else {
            error.isEmpty ? session.inboxLine : error
        }
        switch session.filesTouched.count {
        case 0: return what
        case 1: return "\(what) \(L10n.detailFileChangedOne)"
        case let count: return "\(what) \(L10n.detailFilesChanged(count))"
        }
    }
}

/// Who can take over, with what each has left.
private struct ContinueWith: View {
    let session: SessionSnapshot
    let nowMs: Int64
    @Binding var target: AgentKind?
    @Environment(HerdallAppModel.self) private var model
    @State private var choices: [HandoffChoice] = []

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if !choices.isEmpty {
                // Next to the choice it is about. The bar below stays off until the brief is there.
                if let error = model.handoffError, !error.isEmpty {
                    ProblemLine(message: error, retry: hasBrief ? nil : { load(target) }).padding(.horizontal, 4)
                }
                CardTitle(L10n.detailContinueWith)
                Card {
                    ForEach(Array(choices.enumerated()), id: \.element.agent.name) { index, choice in
                        if index > 0 { Divider().padding(.leading, 52) }
                        row(choice)
                    }
                }
                Text(L10n.detailBriefFooter)
                    .font(.footnote)
                    .foregroundStyle(Color.quietText)
                    .padding(.horizontal)
            } else if model.handoffError != nil {
                ProblemLine(message: model.handoffError ?? "", retry: { load(nil) })
            } else {
                HStack(spacing: 10) {
                    ProgressView()
                    Text(L10n.detailPreparingBrief).foregroundStyle(Color.quietText)
                }
                .padding(.horizontal, 4)
            }
        }
        .onAppear { if model.handoffState?.sessionKey != session.sessionKey { load(nil) } }
        .onChange(of: model.handoffState, initial: true) { _, response in
            guard let response, response.sessionKey == session.sessionKey else { return }
            choices = model.missionState.handoffChoices(response: response, nowMs: nowMs)
            // The brief in memory may be for an agent picked in the sheet.
            if target == nil { target = response.briefTarget ?? response.recommendedTarget ?? choices.first?.agent }
        }
    }

    /// The plan has errors too, and for those loading the brief again is no way out.
    private var hasBrief: Bool {
        guard let target else { return false }
        return model.handoffState?.isBriefFor(agent: target) == true
    }

    private func row(_ choice: HandoffChoice) -> some View {
        HandoffChoiceRow(choice: choice, isPicked: target == choice.agent) {
            target = choice.agent
            load(choice.agent)
        }
        .buttonStyle(RowPressStyle())
    }

    private func load(_ agent: AgentKind?) {
        model.fetchHandoffInline(sessionKey: session.sessionKey, targetAgent: agent)
    }
}

/// One agent or a fresh session that can take over, with what is left.
struct HandoffChoiceRow: View {
    let choice: HandoffChoice
    let isPicked: Bool
    /// False inside a form, where the row brings its own insets.
    var hasInsets = true
    let pick: () -> Void

    var body: some View {
        Button {
            HerdallHaptics.tick()
            pick()
        } label: {
            HStack(spacing: 12) {
                Image(systemName: isPicked ? "largecircle.fill.circle" : "circle")
                    .imageScale(.large)
                    .foregroundStyle(isPicked ? Color.accentColor : Color.quietText)
                    .accessibilityHidden(true)
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .firstTextBaseline) {
                        Text(choice.name).lineLimit(1)
                        Spacer(minLength: 12)
                        limit.lineLimit(1)
                    }
                    VStack(alignment: .leading, spacing: 2) {
                        Text(choice.name)
                        limit
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .foregroundStyle(Color.primary)
            .padding(.horizontal, hasInsets ? 16 : 0)
            .padding(.vertical, hasInsets ? 12 : 0)
            .frame(minHeight: hasInsets ? 52 : nil)
            .contentShape(.rect)
        }
        .accessibilityAddTraits(isPicked ? .isSelected : [])
    }

    private var limit: some View {
        Text(choice.limitLine)
            .font(.subheadline)
            .foregroundStyle(choice.isLow || choice.isExhausted ? Color.limitLow : Color.quietText)
    }
}

/// "Copy brief for Codex" and, when the computer allows it, "Ask Codex for a plan, read-only".
struct HandoffBar: View {
    let screen: SessionScreen
    let target: AgentKind?
    @Environment(HerdallAppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        if let target, let response = model.handoffState, response.sessionKey == screen.session.sessionKey {
            VStack(spacing: 4) {
                Button {
                    UIPasteboard.general.string = response.briefMarkdown
                    HerdallHaptics.success()
                    model.confirm(L10n.detailBriefCopied(response.nameInSentence(agent: target)))
                } label: {
                    Text(L10n.detailCopyBriefFor(response.nameInSentence(agent: target)))
                        .multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity)
                }
                .fontWeight(.semibold)
                .primaryActionStyle()
                .controlSize(.large)
                // A brief names the agent it is for, and the one here can be for the agent picked before.
                .disabled(model.handoffBusy || !response.isBriefFor(agent: target))

                if !typeSize.isAccessibilitySize { AskPlanButton(session: screen.session, target: target) }
            }
        }
    }
}

/// Starts a read-only plan with the chosen agent. Part of the bar, or of the page at large text sizes.
struct AskPlanButton: View {
    let session: SessionSnapshot
    let target: AgentKind
    @Environment(HerdallAppModel.self) private var model

    private var name: String {
        let handoff = model.handoffState.flatMap { $0.sessionKey == session.sessionKey ? $0 : nil }
        return handoff?.nameInSentence(agent: target) ?? target.plainName
    }

    var body: some View {
        if model.hostCapabilities.remoteHandoffEnabled, Self.canPlan(target) {
            Button {
                HerdallHaptics.confirm()
                model.launchRemotePlanHandoff(sessionKey: session.sessionKey, targetAgent: target)
            } label: {
                Text(L10n.detailAskPlan(name))
            }
            .font(.subheadline.weight(.medium))
            .buttonStyle(.textAction)
            .disabled(model.handoffBusy)
        }
    }

    /// The daemon starts a read-only plan only for these.
    static func canPlan(_ agent: AgentKind) -> Bool {
        agent == .claude || agent == .codex || agent == .gemini
    }
}

// MARK: - Files

private struct TitledFiles: View {
    let session: SessionSnapshot
    @Binding var path: [Route]

    var body: some View {
        if !session.filesTouched.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                CardTitle(L10n.detailChangedFiles)
                ChangedFiles(session: session, path: $path)
            }
        }
    }
}

struct ChangedFiles: View {
    let session: SessionSnapshot
    @Binding var path: [Route]
    @Environment(HerdallAppModel.self) private var model
    @State private var showsAll = false

    private static let shortCount = 5

    var body: some View {
        let files = Array(session.filesTouched.reversed())
        let shown = showsAll ? files : Array(files.prefix(Self.shortCount))
        // The files of a cloud session are on its machine; no switch here opens them.
        let isCloud = session.cloud != nil
        let canPreview = model.filePreviewMode != "off" && !isCloud
        if !files.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                Card {
                    ForEach(Array(shown.enumerated()), id: \.element) { index, file in
                        if index > 0 { Divider().padding(.leading, 16) }
                        if canPreview {
                            Button {
                                path.append(.file(sessionKey: session.sessionKey, path: file))
                            } label: { row(file) }
                                .buttonStyle(RowPressStyle())
                                .contextMenu { copyButton(file) }
                        } else {
                            row(file).contextMenu { copyButton(file) }
                        }
                    }
                    if shown.count < files.count {
                        Divider().padding(.leading, 16)
                        Button(L10n.detailAllFiles(files.count)) { withAnimation { showsAll = true } }
                            .buttonStyle(.textAction)
                            .padding(.horizontal, 16)
                    }
                }
                .accessibilityElement(children: .contain)
                .accessibilityLabel(L10n.detailChangedFiles)
                if !canPreview, !isCloud {
                    Text(L10n.detailPreviewOff).font(.footnote).foregroundStyle(Color.quietText).padding(.horizontal)
                }
            }
        }
    }

    private var hasRemovals: Bool { session.fileDeltas.values.contains { $0.removed > 0 } }

    private func row(_ file: String) -> some View {
        let delta = session.fileDeltas[file]
        let added = Int(delta?.added ?? 0)
        let removed = Int(delta?.removed ?? 0)
        let name = Text(session.pathInRepo(file)).font(.subheadline.monospaced())
        return ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                name.lineLimit(1)
                Spacer(minLength: 0)
                if added + removed > 0 {
                    LineDelta(added: added, removed: removed, alignsColumns: hasRemovals)
                }
            }
            VStack(alignment: .leading, spacing: 4) {
                name.multilineTextAlignment(.leading)
                if added + removed > 0 { LineDelta(added: added, removed: removed) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
        .frame(maxWidth: .infinity, minHeight: 48, alignment: .leading)
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }

    private func copyButton(_ file: String) -> some View {
        Button(L10n.menuCopyPath, systemImage: "doc.on.doc") {
            UIPasteboard.general.string = file
            model.confirm(L10n.detailCopied)
        }
    }
}

extension SessionSnapshot {
    /// The path as it reads inside the repository; other paths stay whole.
    func pathInRepo(_ file: String) -> String {
        for root in [repoRoot, projectRoot, cwd] {
            guard let root, !root.isEmpty else { continue }
            let prefix = root.hasSuffix("/") ? root : root + "/"
            if file.hasPrefix(prefix) { return String(file.dropFirst(prefix.count)) }
        }
        return file
    }
}

// MARK: - Notices

/// Plain sentences about the session: a request that went back to the computer, approvals that are
/// off, waiting notes, a pause that was asked for, warnings, and when another agent could help.
struct SessionNotices: View {
    let session: SessionSnapshot
    @Binding var path: [Route]
    @Environment(HerdallAppModel.self) private var model

    /// No container: without notices this must not leave a gap in the page.
    @ViewBuilder
    var body: some View {
        let nowMs = currentTimeMs()
        // While it still waits, the answer line below says the same.
        if session.status != .waitingInput,
           let text = session.gateFallbackMessage(hostName: model.hostName, nowMs: nowMs)
        {
            QuietLine(text)
        }
        if let text = session.approvalPostureNotice { QuietLine(text) }
        if let text = session.quotaAutoResumeLine(nowMs: nowMs) { QuietLine(text) }
        if session.brakePending { QuietLine(L10n.detailPauses) }
        if session.pendingSteeringCount > 0 { waitingNotes }
        ForEach(session.advisories, id: \.id) { AdvisoryNotice(advisory: $0, session: session, path: $path) }
        if let hint = handoffHint(nowMs: nowMs) {
            Notice(text: hint.text) {
                Button(hint.action) { model.openHandoff(sessionKey: session.sessionKey) }
            }
        }
    }

    private var waitingNotes: some View {
        let count = Int(session.pendingSteeringCount)
        return Notice(text: count == 1 ? L10n.detailNoteWaitingOne : L10n.detailNotesWaiting(count)) {
            Button(L10n.detailCancelNotes) {
                HerdallHaptics.tick()
                model.cancelSteering(sessionKey: session.sessionKey)
            }
        }
    }

    private func handoffHint(nowMs: Int64) -> (text: String, action: String)? {
        guard model.showHandoffPrompts, session.status != .error, session.status != .waitingInput else { return nil }
        let signal = session.proactiveHandoffSignal(
            quotas: model.missionState.quotas, nowMs: nowMs, thresholdPct: InboxModelsKt.LOW_LIMIT_PERCENT
        )
        switch signal {
        case .lowRunway: return (L10n.detailLowLimitHint(session.plainAgentName), L10n.menuHandoff)
        case .contextRot:
            let isReported = session.advisories.contains { $0.kind == .contextRot }
            return isReported ? nil : (L10n.detailContextHint, L10n.handoffTitle)
        default: return nil
        }
    }
}

/// A sentence with an action next to it, or below it when both do not fit.
private struct Notice<Actions: View>: View {
    var title: String?
    let text: String
    @ViewBuilder var actions: Actions

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            if let title { Text(title).font(.subheadline.weight(.semibold)) }
            Text(text)
                .font(.subheadline)
                .foregroundStyle(Color.quietText)
                .fixedSize(horizontal: false, vertical: true)
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 20) { actions.lineLimit(1) }
                VStack(alignment: .leading, spacing: 0) { actions }
            }
            .font(.subheadline.weight(.medium))
            .buttonStyle(.textAction)
        }
        .padding(.horizontal, 4)
    }
}

private struct AdvisoryNotice: View {
    let advisory: SessionAdvisory
    let session: SessionSnapshot
    @Binding var path: [Route]
    @Environment(HerdallAppModel.self) private var model

    private var other: String? {
        advisory.relatedSessions.first { $0 != session.sessionKey && model.missionState.sessions[$0] != nil }
    }

    private var canPause: Bool {
        let caps = model.hostCapabilities
        return session.status == .running && session.cloud == nil && !session.brakePending && caps.steeringEnabled && caps.canSteer
            && advisory.severity != .info
    }

    private var suggestsHandoff: Bool {
        !session.isCustomRun && session.cloud == nil && (advisory.kind == .contextRot || advisory.kind == .fixLoop)
    }

    var body: some View {
        Card {
            HStack(alignment: .top, spacing: 12) {
                Image(systemName: advisory.severity == .info ? "info.circle" : "exclamationmark.triangle")
                    .foregroundStyle(advisory.severity == .info ? Color.quietText : Color.limitLow)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 4) {
                    Text(advisory.title).fontWeight(.medium)
                    if let detail = advisory.detail, !detail.isEmpty {
                        Text(detail).font(.subheadline).foregroundStyle(Color.quietText)
                    }
                    if let file = advisory.targetPath, !file.isEmpty {
                        Text(session.pathInRepo(file))
                            .font(.footnote.monospaced())
                            .foregroundStyle(Color.quietText)
                    }
                    if other != nil || canPause || suggestsHandoff { actions }
                }
                .fixedSize(horizontal: false, vertical: true)
            }
            .padding(16)
        }
    }

    private var actions: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let other {
                Button(L10n.detailOtherSession) { path = [.session(other)] }
            }
            if canPause {
                Button(L10n.menuPause) { model.requestSafeBrake(sessionKey: session.sessionKey) }
            }
            if suggestsHandoff {
                Button(L10n.handoffTitle) { model.openHandoff(sessionKey: session.sessionKey) }
            }
        }
        .font(.subheadline.weight(.medium))
        .buttonStyle(.textAction)
    }
}

// MARK: - Below the content

/// Allow rules that are active, files while it works, and the way to everything else.
struct SessionExtras: View {
    let session: SessionSnapshot
    @Binding var path: [Route]
    @Environment(HerdallAppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            // Finished and failed sessions show their files with the result.
            if session.status == .running || session.status == .waitingInput {
                TitledFiles(session: session, path: $path)
            }
            ActiveRules(session: session)
            Card {
                if let plan = session.activePlanPath, !plan.isEmpty, let name = session.activePlanDisplayName {
                    if session.cloud != nil {
                        FactRow(title: L10n.aboutPlan, value: name).rowPadding()
                    } else {
                        linkRow(L10n.aboutPlan, value: name) {
                            path.append(.file(sessionKey: session.sessionKey, path: plan))
                        }
                        .disabled(model.filePreviewMode == "off")
                    }
                    Divider().padding(.leading, 16)
                }
                if let pullRequest = session.visiblePullRequest {
                    PullRequestRow(pullRequest: pullRequest)
                    Divider().padding(.leading, 16)
                }
                linkRow(L10n.aboutTitle) { path.append(.about(session.sessionKey)) }
            }
        }
    }

    private func linkRow(_ title: String, value: String? = nil, open: @escaping () -> Void) -> some View {
        Button(action: open) {
            HStack(spacing: 12) {
                if let value {
                    FactRow(title: title, value: value)
                } else {
                    Text(title)
                    Spacer(minLength: 0)
                }
                Image(systemName: "chevron.right")
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(.tertiary)
                    .accessibilityHidden(true)
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
            .frame(minHeight: 48)
            .contentShape(.rect)
        }
        .buttonStyle(RowPressStyle())
    }
}

/// "PR #128" with its review state; a link only when the shared model says the address is safe.
struct PullRequestRow: View {
    let pullRequest: PullRequestInfo

    var body: some View {
        if let number = pullRequest.chipText {
            if let raw = pullRequest.openableUrl, let url = URL(string: raw) {
                Link(destination: url) {
                    HStack(spacing: 12) {
                        FactRow(title: number, value: state ?? "")
                        Image(systemName: "arrow.up.forward")
                            .font(.footnote.weight(.semibold))
                            .foregroundStyle(.tertiary)
                            .accessibilityHidden(true)
                    }
                    .rowPadding()
                }
                .buttonStyle(RowPressStyle())
            } else {
                FactRow(title: number, value: state ?? "").rowPadding()
            }
        }
    }

    private var state: String? {
        switch pullRequest.reviewStateKind {
        case .approved: L10n.aboutReviewApproved
        case .changesRequested: L10n.aboutReviewChanges
        case .pending: L10n.aboutReviewPending
        case .draft: L10n.aboutReviewDraft
        default: nil
        }
    }
}

private extension View {
    func rowPadding() -> some View {
        padding(.horizontal, 16).padding(.vertical, 12).frame(minHeight: 48).contentShape(.rect)
    }
}

/// What the session may do on its own for a while, and a way to stop that.
private struct ActiveRules: View {
    let session: SessionSnapshot
    @Environment(HerdallAppModel.self) private var model

    var body: some View {
        let nowMs = currentTimeMs()
        let rules = session.visibleAllowRules(nowMs: nowMs)
        if !rules.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                CardTitle(L10n.rulesTitle)
                Card {
                    ForEach(Array(rules.enumerated()), id: \.element.pattern) { index, rule in
                        if index > 0 { Divider().padding(.leading, 16) }
                        VStack(alignment: .leading, spacing: 2) {
                            Text(AllowRuleText.active(rule.pattern))
                            Text(L10n.rulesMinutesLeft(Int(rule.remainingMinutes(nowMs: nowMs))))
                                .font(.subheadline)
                                .foregroundStyle(Color.quietText)
                            Button(L10n.rulesStop) { stop(rule.pattern) }
                                .font(.subheadline.weight(.medium))
                                .buttonStyle(.textAction)
                                .disabled(isBusy(rule.pattern) || isBusy("*"))
                        }
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, 16)
                        .padding(.top, 12)
                        .padding(.bottom, 2)
                    }
                    if rules.count > 1 {
                        Divider().padding(.leading, 16)
                        Button(L10n.rulesStopAll) { stop(nil) }
                            .buttonStyle(.textAction)
                            .padding(.horizontal, 16)
                            .disabled(isBusy("*"))
                    }
                }
            }
        }
    }

    private func isBusy(_ pattern: String) -> Bool {
        model.ruleRevokeBusyKeys.contains("\(session.sessionKey):\(pattern)")
    }

    private func stop(_ pattern: String?) {
        HerdallHaptics.tick()
        model.revokeSessionRule(sessionKey: session.sessionKey, pattern: pattern)
    }
}
