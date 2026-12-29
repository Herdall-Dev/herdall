import HerdallMacCore
import SwiftUI

/// The plan: done steps with a check, the current one bold.
struct StepsView: View {
    let steps: [RunNode]
    var spacing: CGFloat = 6

    var body: some View {
        VStack(alignment: .leading, spacing: spacing) {
            ForEach(Array(steps.enumerated()), id: \.offset) { _, step in
                let state = StepState(step.state)
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    mark(state).frame(width: 12)
                    Text(step.label)
                        .fontWeight(state == .active ? .semibold : .regular)
                        .foregroundStyle(state == .active ? .primary : Theme.quiet)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("\(step.label), \(state.spoken)")
            }
        }
    }

    private enum StepState {
        case done, active, failed, waiting

        init(_ raw: String) {
            switch raw.lowercased() {
            case "done", "skipped", "completed": self = .done
            case "active", "in_progress": self = .active
            case "error", "failed": self = .failed
            default: self = .waiting
            }
        }

        var spoken: String {
            switch self {
            case .done: return "done"
            case .active: return "in progress"
            case .failed: return "failed"
            case .waiting: return "not started"
            }
        }
    }

    @ViewBuilder
    private func mark(_ state: StepState) -> some View {
        switch state {
        case .done: Image(systemName: "checkmark").font(.caption.weight(.medium)).foregroundStyle(Theme.quiet)
        case .active: Text("\u{2022}").fontWeight(.bold)
        case .failed: Image(systemName: "xmark").font(.caption.weight(.bold)).foregroundStyle(Theme.failedText)
        case .waiting: Color.clear.frame(height: 1)
        }
    }
}

struct SubagentsView: View {
    let session: SessionSnapshot

    var body: some View {
        TimelineView(.periodic(from: .now, by: 30)) { context in
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Array(session.activeSubagents.enumerated()), id: \.offset) { _, agent in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        mark(agent.status).frame(width: 12)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(agent.displayLabel)
                            if let activity = agent.cleanActivity {
                                Text(activity).font(.callout).foregroundStyle(Theme.quiet).lineLimit(1)
                            }
                        }
                        Spacer(minLength: 8)
                        Text(agent.formattedDuration(nowMs: context.date.ms))
                            .font(.callout)
                            .foregroundStyle(Theme.quiet)
                            .monospacedDigit()
                    }
                    .accessibilityElement(children: .combine)
                    .accessibilityValue(spoken(agent.status))
                }
            }
        }
    }

    @ViewBuilder
    private func mark(_ status: SubagentStatus) -> some View {
        switch status {
        case .running: Text("\u{2022}").fontWeight(.bold)
        case .waiting: Image(systemName: "exclamationmark").font(.caption.weight(.bold)).foregroundStyle(Theme.warningText)
        case .done: Image(systemName: "checkmark").font(.caption.weight(.medium)).foregroundStyle(Theme.quiet)
        case .error: Image(systemName: "xmark").font(.caption.weight(.bold)).foregroundStyle(Theme.failedText)
        }
    }

    private func spoken(_ status: SubagentStatus) -> String {
        switch status {
        case .running: return "working"
        case .waiting: return "waiting"
        case .done: return "done"
        case .error: return "failed"
        }
    }
}

/// "+156 −23" in the diff colours.
struct LineCount: View {
    let added: Int64
    let removed: Int64

    var body: some View {
        HStack(spacing: 5) {
            if added > 0 { Text("+\(added)").foregroundStyle(Theme.addedText) }
            if removed > 0 { Text("\u{2212}\(removed)").foregroundStyle(Theme.removedText) }
        }
        .monospacedDigit()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(LineTotals(added: added, removed: removed).accessibilityLabel)
    }
}

/// Every file the session touched. A click opens one on this Mac; the menu shows it in Finder or copies its path.
struct FilesView: View {
    let session: SessionSnapshot
    @Environment(MacAppModel.self) private var model
    @State private var showsAll = false

    private static let shortCount = 8

    var body: some View {
        let files = session.prioritizedShowcaseFiles
        let visible = showsAll ? files : Array(files.prefix(Self.shortCount))
        VStack(alignment: .leading, spacing: 8) {
            VStack(spacing: 0) {
                ForEach(visible, id: \.self) { path in
                    if path != visible.first { Divider() }
                    row(path)
                }
            }
            .background(Theme.codeFill, in: .rect(cornerRadius: 8))
            .overlay { RoundedRectangle(cornerRadius: 8).strokeBorder(.separator, lineWidth: 1) }
            if files.count > Self.shortCount {
                Button(showsAll ? "Show fewer" : "Show all \(files.count) files") { showsAll.toggle() }
                    .buttonStyle(.link)
            }
        }
    }

    private func row(_ path: String) -> some View {
        let file = classifyTouchedPath(path)
        let delta = session.fileDeltas[path]
        let label = HStack(spacing: 8) {
            Text(shortPath(path))
                .font(.callout.monospaced())
                .lineLimit(1)
                .truncationMode(.middle)
            if let badge = file.badgeLabel {
                Text(badge.lowercased()).font(.callout).foregroundStyle(Theme.quiet)
            }
            Spacer(minLength: 8)
            if let delta {
                // Two columns, so the counts line up from row to row.
                HStack(spacing: 8) {
                    Text(delta.added > 0 ? "+\(delta.added)" : "").foregroundStyle(Theme.addedText)
                    Text(delta.removed > 0 ? "\u{2212}\(delta.removed)" : "")
                        .foregroundStyle(Theme.removedText)
                        .frame(minWidth: 34, alignment: .trailing)
                }
                .font(.callout.monospaced())
            }
        }
        .padding(.horizontal, 11)
        .frame(minHeight: 28)
        .contentShape(.rect)
        return Group {
            if session.cloud == nil {
                Button { model.openFile(path, in: session) } label: { label }
                    .buttonStyle(.plain)
                    .help("Open \(path)")
                    .contextMenu {
                        Button("Open") { model.openFile(path, in: session) }
                        Button("Show in Finder") { model.revealFile(path, in: session) }
                        Button("Copy path") { model.copyToPasteboard(model.fileURL(path, in: session).path) }
                    }
            } else {
                // The file is on the cloud machine, so there is nothing to open.
                label.accessibilityElement(children: .ignore)
            }
        }
        .accessibilityLabel([
            path, file.badgeLabel, delta.map { LineTotals(added: Int64($0.added), removed: Int64($0.removed)).accessibilityLabel },
        ].compactMap { $0 }.joined(separator: ", "))
    }

    /// Relative to the repository when it is inside it.
    private func shortPath(_ path: String) -> String {
        for root in [session.repoRoot, session.projectRoot, session.cwd].compactMap({ $0 }) where path.hasPrefix(root + "/") {
            return String(path.dropFirst(root.count + 1))
        }
        return path.hasPrefix("/") ? tildePath(path) : path
    }
}

/// "4 files changed  +156 −23"
struct ChangesLine: View {
    let session: SessionSnapshot

    var body: some View {
        if let line = session.changedFilesLine {
            HStack(spacing: 8) {
                Text(line)
                if let lines = session.changedLines { LineCount(added: lines.added, removed: lines.removed) }
            }
            .foregroundStyle(Theme.quiet)
        }
    }
}
