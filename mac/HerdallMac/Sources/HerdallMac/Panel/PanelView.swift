import HerdallMacCore
import SwiftUI

/// The menu bar panel. The system draws the window, so nothing here has a background of its own.
struct PanelView: View {
    @Environment(MacAppModel.self) private var model

    static let width: CGFloat = 360
    /// With the footer the panel stays at about 640 points.
    private static let maxContentHeight: CGFloat = 596

    var body: some View {
        VStack(spacing: 0) {
            switch model.panelPage {
            case .inbox:
                HuggingScroll(maxHeight: Self.maxContentHeight) { InboxPage() }
            case .limits:
                PageHeader(title: "Limits")
                HuggingScroll(maxHeight: Self.maxContentHeight - 40) { LimitsView().padding(16) }
            case .history:
                PageHeader(title: "History")
                HuggingScroll(maxHeight: Self.maxContentHeight - 40) { HistoryView().padding(16) }
            case .handoff:
                PageHeader(title: "Hand off")
                HuggingScroll(maxHeight: Self.maxContentHeight - 40) { HandoffView().padding(16) }
            }
            Divider()
            PanelFooter()
        }
        .frame(width: Self.width)
        .background(WindowObserver(onShow: { _ in model.panelOpened() }, onHide: { model.panelClosed() }))
    }
}

/// As tall as its content up to a limit, then it scrolls. One view either way, so text being typed
/// keeps its focus when the list grows.
struct HuggingScroll<Content: View>: View {
    let maxHeight: CGFloat
    @ViewBuilder let content: Content
    @State private var height: CGFloat = 0

    var body: some View {
        ScrollView {
            content
                .frame(maxWidth: .infinity, alignment: .leading)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(height: min(max(height, 40), maxHeight))
    }
}

private struct PageHeader: View {
    let title: String
    @Environment(MacAppModel.self) private var model

    var body: some View {
        HStack(spacing: 6) {
            Button("Back", systemImage: "chevron.left") {
                if model.panelPage == .handoff { model.closeHandoff() } else { model.panelPage = .inbox }
            }
            .labelStyle(.iconOnly)
            .buttonStyle(.borderless)
            .keyboardShortcut(.cancelAction)
            Text(title).fontWeight(.semibold).accessibilityAddTraits(.isHeader)
            Spacer()
        }
        .padding(.horizontal, 12)
        .frame(height: 40)
    }
}

private struct InboxPage: View {
    @Environment(MacAppModel.self) private var model
    @State private var showsAllEarlier = false

    private static let shortEarlier = 3

    var body: some View {
        TimelineView(.periodic(from: .now, by: 30)) { context in
            let nowMs = context.date.ms
            let sections = model.missionState.inboxSections(seenOutcomes: model.seenOutcomes, nowMs: nowMs)
            VStack(alignment: .leading, spacing: 16) {
                ConnectionLine()
                if let digest = model.catchUpDigest?.quietLine {
                    Text(digest).foregroundStyle(Theme.quiet).fixedSize(horizontal: false, vertical: true)
                }
                if sections.isEmpty {
                    if model.missionState.isInitialLoaded { FirstRunView() }
                } else {
                    if !sections.contains(where: { $0.section == .needsYou || $0.section == .failed }) {
                        Text("Nothing needs you.").font(.headline)
                    }
                    ForEach(sections) { section in
                        SectionView(
                            section: section,
                            limit: section.section == .earlier && !showsAllEarlier ? Self.shortEarlier : nil,
                            showAll: { showsAllEarlier = true }
                        )
                    }
                    if model.showIdleFlightLog, !sections.contains(where: { $0.section == .working || $0.section == .needsYou }),
                       let today = model.missionState.flightLog.todayLine
                    {
                        Text(today).font(.callout).foregroundStyle(Theme.quiet)
                    }
                }
            }
            .padding(16)
        }
    }
}

private struct SectionView: View {
    let section: InboxGroup
    let limit: Int?
    let showAll: () -> Void
    @Environment(MacAppModel.self) private var model

    var body: some View {
        let rows = limit.map { Array(section.rows.prefix($0)) } ?? section.rows
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(section.title)
                    .font(.callout.weight(.semibold))
                    .foregroundStyle(Theme.quiet)
                    .accessibilityAddTraits(.isHeader)
                Spacer()
                if section.section == .failed, section.rows.count > 1 {
                    Button("Clear all") { model.dismissAllFailed() }
                        .buttonStyle(.link)
                        .font(.callout)
                }
            }
            VStack(alignment: .leading, spacing: 14) {
                ForEach(rows) { PanelRow(row: $0) }
            }
            if section.rows.count > rows.count {
                Button("Show \(section.rows.count - rows.count) more", action: showAll)
                    .buttonStyle(.link)
                    .padding(.leading, 25)
            }
        }
    }
}

/// Only says something when the list may be out of date.
struct ConnectionLine: View {
    @Environment(MacAppModel.self) private var model

    var body: some View {
        switch model.connectionState {
        case .connected:
            EmptyView()
        case .starting:
            busy("Starting Herdall")
        case .reconnecting:
            busy("Reconnecting. This may be out of date.")
        case .offline(let reason):
            VStack(alignment: .leading, spacing: 8) {
                Text(reason).fixedSize(horizontal: false, vertical: true)
                Button("Try again") { model.retryConnection() }
            }
        }
    }

    private func busy(_ text: String) -> some View {
        HStack(spacing: 7) {
            ProgressView().controlSize(.small)
            Text(text).foregroundStyle(Theme.quiet)
        }
    }
}
