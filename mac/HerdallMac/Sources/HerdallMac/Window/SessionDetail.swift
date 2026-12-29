import HerdallMacCore
import SwiftUI

/// One session, from what it wants now down to what it was asked.
struct SessionDetail: View {
    let session: SessionSnapshot
    @Environment(MacAppModel.self) private var model

    private static let textWidth: CGFloat = 640

    var body: some View {
        let section = session.pageSection(seenOutcomes: model.seenOutcomes)
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                DetailHeader(session: session)
                NoticesView(session: session)
                switch section {
                case .needsYou:
                    part(session.inboxLine) { AskContent(session: session, maxHeight: 420, numbersOptions: true) }
                case .failed:
                    part(session.inboxLine) {
                        FailedView(session: session, showsButtons: false).frame(maxWidth: Self.textWidth, alignment: .leading)
                    }
                    outcome
                case .done, .earlier:
                    outcome
                case .working:
                    EmptyView()
                }
                if !session.planSteps.isEmpty { part("Steps") { StepsView(steps: session.planSteps, spacing: 9) } }
                if !session.activeSubagents.isEmpty { part("Subagents") { SubagentsView(session: session) } }
                if !session.prioritizedShowcaseFiles.isEmpty {
                    part(session.repoFilesTouchedCount > 0 ? "Changed files" : "Files") { FilesView(session: session) }
                }
                if let request = session.lastPromptPreview ?? session.initialGoal, !request.isBlank {
                    part("You asked") {
                        VStack(alignment: .leading, spacing: 8) {
                            if let goal = session.initialGoal, session.distinctLatestRequest != nil, goal != request {
                                asked(goal)
                            }
                            asked(request)
                        }
                    }
                }
                DetailFacts(session: session)
            }
            .padding(.horizontal, 28)
            .padding(.vertical, 22)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .floatingBar { DetailBar(session: session, section: section) }
        .toolbar { toolbar }
        .focusedSceneValue(\.selectedSession, session)
    }

    @ViewBuilder
    private var outcome: some View {
        if session.lastOutcomeDetail ?? session.lastOutcomePreview != nil {
            OutcomeView(session: session).frame(maxWidth: Self.textWidth, alignment: .leading)
        }
    }

    private func asked(_ text: String) -> some View {
        Text(text)
            .foregroundStyle(Theme.quiet)
            .textSelection(.enabled)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: Self.textWidth, alignment: .leading)
    }

    private func part(_ title: String, @ViewBuilder content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 9) {
            Text(title)
                .fontWeight(.semibold)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityAddTraits(.isHeader)
            content()
        }
    }

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        // Without a title the buttons would start on the left.
        ToolbarItem(placement: .principal) { Spacer() }
        ToolbarItemGroup(placement: .primaryAction) {
            if session.hasTerminal {
                Button(session.terminalTitle, systemImage: session.terminalSymbol) { model.goToTerminal(session) }
                    .help(session.terminalTitle)
            }
            if session.cloud == nil {
                Button("Hand off", systemImage: "arrow.left.arrow.right") { model.openHandoff(for: session.sessionKey) }
                    .help("Hand off to another agent or a new session")
            }
            if model.isListed(session.sessionKey) {
                Button(session.muted ? "Unmute" : "Mute", systemImage: session.muted ? "bell.slash.fill" : "bell.slash") {
                    model.muteSession(session.sessionKey, muted: !session.muted)
                }
                .help(session.muted ? "Unmute this session" : "Mute this session")
            }
            Menu("More", systemImage: "ellipsis") { SessionMenu(session: session, skipsToolbarItems: true) }
                .menuIndicator(.hidden)
                .help("More")
        }
    }
}

private struct DetailHeader: View {
    let session: SessionSnapshot
    @Environment(MacAppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(session.displayTitle)
                .font(.title2.bold())
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityAddTraits(.isHeader)
            HStack(alignment: .firstTextBaseline, spacing: 0) {
                Text(line).foregroundStyle(Theme.quiet)
                if let pr = session.pullRequest {
                    Text(" · ").foregroundStyle(Theme.quiet)
                    let text = [pr.chipText, pr.reviewStateLabel?.lowercased()].compactMap { $0 }.joined(separator: ", ")
                    if let url = pr.openableURL {
                        Link(text, destination: url).accessibilityLabel(pr.accessibilityLabel)
                    } else {
                        Text(text).foregroundStyle(Theme.quiet).accessibilityLabel(pr.accessibilityLabel)
                    }
                }
            }
        }
    }

    private var line: String {
        let host = model.missionState.host.name.trimmingCharacters(in: .whitespacesAndNewlines)
        let agent = session.cloudAgentName ?? (host.isEmpty ? session.plainAgentName : "\(session.plainAgentName) on \(host)")
        return [
            session.repoBranchLine, agent, session.usage?.contextUsedPct.map { "context \($0)% full" },
        ].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
    }
}

/// Model, cost, time and the like: there when wanted, closed until then.
private struct DetailFacts: View {
    let session: SessionSnapshot
    @AppStorage("herdall.mac.windowFactsOpen.v1") private var isOpen = false

    var body: some View {
        let facts = self.facts
        if !facts.isEmpty {
            DisclosureGroup(isExpanded: $isOpen) {
                Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 18, verticalSpacing: 7) {
                    ForEach(facts, id: \.0) { name, value in
                        GridRow {
                            Text(name).foregroundStyle(Theme.quiet)
                            Text(value).textSelection(.enabled).monospacedDigit()
                        }
                    }
                }
                .padding(.top, 8)
            } label: {
                Text("Details").fontWeight(.semibold)
            }
        }
    }

    private var facts: [(String, String)] {
        var list: [(String, String)] = []
        func add(_ name: String, _ value: String?) {
            if let value, !value.isEmpty { list.append((name, value)) }
        }
        add("Model", session.shortModelName)
        add("Cost", session.usage?.formattedCost)
        add("Context", session.usage?.formattedTokensSummary)
        add("Lines changed", session.changedLines?.displayText)
        add("Active for", session.activeMs >= 60_000 ? InboxFormat.duration(ms: session.activeMs) : nil)
        add("Last turn", session.lastTurnDurationMs.flatMap { $0 >= 1000 ? InboxFormat.duration(ms: $0) : nil })
        if let stats = session.digest?.stats, stats.reads + stats.edits + stats.commands > 0 {
            add("This turn", "\(stats.reads) read, \(stats.edits) edited, \(stats.commands) run")
        }
        for (name, value) in (session.run?.metrics ?? [:]).sorted(by: { $0.key < $1.key }) { add(name, value) }
        if session.cloud == nil { add("Approvals", session.approvalPosture?.label) }
        add("Folder", (session.cwd ?? session.projectRoot).map(tildePath))
        return list
    }
}

/// The bottom of the window: the answer while something waits, else the message field.
private struct DetailBar: View {
    let session: SessionSnapshot
    let section: InboxSection
    @Environment(MacAppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            switch section {
            case .needsYou:
                if hasSingleQuestion { MessageBar(session: session, prompt: "Something else") }
                AskActions(session: session, isBar: true)
            case .failed:
                FailedActions(session: session)
            default:
                ProgressLine(session: session)
                MessageBar(session: session)
            }
        }
        .padding(.horizontal, 28)
        .padding(.vertical, 14)
        // The split view asks for the height at no width at all, where wrapped text is taller than the
        // screen, and then pushes the window's content out at the top.
        .frame(minWidth: 340)
    }

    private var hasSingleQuestion: Bool {
        guard let gate = session.waiting?.gate, !gate.questions.isEmpty else { return false }
        return QuestionOptions.answersOnClick(gate) && model.progress[session.sessionKey] != .sending
            && session.answerState(
                capabilities: model.capabilities(for: session), hostName: nil, nowMs: MacAppModel.nowMs
            )?.canAnswerHere == true
    }
}
