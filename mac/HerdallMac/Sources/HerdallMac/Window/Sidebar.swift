import HerdallMacCore
import SwiftUI

enum SidebarGrouping: String {
    case state, project
}

struct Sidebar: View {
    @Binding var grouping: SidebarGrouping
    @Environment(MacAppModel.self) private var model
    @State private var query = ""
    @FocusState private var isListFocused: Bool
    @Environment(\.controlActiveState) private var activeState

    var body: some View {
        @Bindable var model = model
        TimelineView(.periodic(from: .now, by: 30)) { context in
            let sections = model.missionState.inboxSections(seenOutcomes: model.seenOutcomes, nowMs: context.date.ms)
            List(selection: $model.windowSelection) {
                switch grouping {
                case .state:
                    ForEach(sections) { section in
                        group(section.title, rows: section.rows) { $0.repoName }
                    }
                case .project:
                    ForEach(ProjectGroup.groups(from: sections)) { project in
                        group(project.title, rows: project.rows) { $0.agentName }
                    }
                }
            }
            .listStyle(.sidebar)
            // On the list alone: the search field in the inset must not count as the list.
            .focused($isListFocused)
            .safeAreaInset(edge: .top, spacing: 0) {
                VStack(spacing: 8) {
                    SearchField(text: $query, wantsFocus: $model.isSearching)
                    HStack(spacing: 8) {
                        Picker("Group by", selection: $grouping) {
                            Text("State").tag(SidebarGrouping.state)
                            Text("Project").tag(SidebarGrouping.project)
                        }
                        .pickerStyle(.segmented)
                        .labelsHidden()
                        Button("History", systemImage: "clock.arrow.circlepath") { model.windowSheet = .history }
                            .labelStyle(.iconOnly)
                            .buttonStyle(.borderless)
                            .help("History")
                    }
                    // Without any session it is on the right, where the first steps are.
                    if !model.missionState.sessions.isEmpty {
                        // The width keeps the text from wrapping without end, see `DetailBar`.
                        ConnectionLine().frame(minWidth: 230, maxWidth: .infinity, alignment: .leading)
                    }
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
            }
            .overlay {
                if !query.isBlank, !sections.flatMap(\.rows).contains(where: { $0.matches(query) }) {
                    Text("Nothing found.").foregroundStyle(Theme.quiet)
                }
            }
        }
        .floatingBar { SidebarLimits() }
        .onKeyPress(.return) {
            guard isListFocused, let session = selected else { return .ignored }
            model.goToTerminal(session)
            return .handled
        }
        .task {
            // The window gives the search field the keyboard once it is up; the list is more useful.
            try? await Task.sleep(for: .milliseconds(150))
            if !model.isSearching { isListFocused = true }
        }
    }

    private var selected: SessionSnapshot? {
        model.windowSelection.flatMap { model.session($0) }
    }

    @ViewBuilder
    private func group(_ title: String, rows: [InboxRow], place: @escaping (InboxRow) -> String) -> some View {
        let visible = query.isBlank ? rows : rows.filter { $0.matches(query) }
        if !visible.isEmpty {
            Section {
                ForEach(visible) { row in
                    let isHighlighted = isListFocused && activeState == .key && model.windowSelection == row.sessionKey
                    RowLabel(
                        row: row,
                        isOpened: model.openedKeys.contains(row.sessionKey),
                        layout: .sidebar(place: place(row))
                    )
                    .padding(.vertical, 3)
                    .tag(row.sessionKey)
                    // White on our own blue: on the system's selection blue white reaches only about 3:1.
                    .foregroundStyle(isHighlighted ? AnyShapeStyle(.white) : AnyShapeStyle(.primary))
                    .transformEnvironment(\.backgroundProminence) { if isHighlighted { $0 = .increased } }
                    .listRowBackground(SelectionFill(isOn: isHighlighted))
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(row.accessibilityLabel)
                    .contextMenu { SessionMenu(session: row.session) }
                }
            } header: {
                // The system's own header colour is too faint to read on a light sidebar.
                Text(title).foregroundStyle(Theme.quiet)
            }
        }
    }
}

private struct SelectionFill: View {
    let isOn: Bool

    var body: some View {
        if isOn { RoundedRectangle(cornerRadius: 6).fill(Theme.action).padding(.horizontal, 10) }
    }
}

/// One line per account. A click shows every limit.
private struct SidebarLimits: View {
    @Environment(MacAppModel.self) private var model

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { context in
            let nowMs = context.date.ms
            let limits = model.missionState.limitSummaries(nowMs: nowMs)
            if !limits.isEmpty {
                Button { model.windowSheet = .limits } label: {
                    Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: 7) {
                        ForEach(limits) { limit in
                            GridRow {
                                Text(limit.agentName).lineLimit(1)
                                LimitBar(percent: limit.percentLeft, isLow: limit.isLow)
                                Text(line(limit, nowMs: nowMs)).monospacedDigit().fixedSize()
                            }
                            .accessibilityElement(children: .ignore)
                            .accessibilityLabel(limit.accessibilityLabel)
                        }
                    }
                    .font(.callout)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 12)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .help("Limits")
            }
        }
    }

    private func line(_ limit: LimitSummary, nowMs: Int64) -> String {
        guard let reset = limit.resetsAtMs else { return "\(limit.percentLeft)% left" }
        return "\(limit.percentLeft)% left, until \(clockLabel(reset, nowMs: nowMs))"
    }
}
