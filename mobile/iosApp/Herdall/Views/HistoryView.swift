import HerdallShared
import SwiftUI

/// The sessions of the last 30 days that left the list, newest first.
struct HistoryView: View {
    @Binding var path: [Route]
    @Environment(HerdallAppModel.self) private var model
    /// Coming back from a session keeps the pages that were loaded.
    @State private var hasAsked = false

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { _ in
            content
        }
        .navigationTitle(L10n.historyTitle)
        .navigationBarTitleDisplayMode(.inline)
        .task(id: Reach(canAsk: canAsk, hostId: model.activeHostId)) {
            guard canAsk, !hasAsked || !model.historyState.isLoaded else { return }
            hasAsked = true
            model.loadHistory()
        }
    }

    private struct Reach: Hashable {
        let canAsk: Bool
        let hostId: String?
    }

    private var canAsk: Bool { model.isDemoMode || (!model.isOffline && model.hostCapabilities.historyEnabled) }

    private var content: some View {
        let history = model.historyState
        let rows = history.rows(listed: Set(model.missionState.sessions.keys), nowMs: currentTimeMs())
        return List {
            Section {
                ForEach(rows, id: \.sessionKey) { row in
                    Button { path.append(.session(row.sessionKey)) } label: {
                        AgentRow(row: row, isDimmed: model.isOffline)
                    }
                    .foregroundStyle(.primary)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(row.accessibilityLabel)
                    .accessibilityAddTraits(.isButton)
                    .accessibilityAction { path.append(.session(row.sessionKey)) }
                }
                if model.isOffline {
                    ActionLine(text: model.offlineText, action: L10n.commonRetry) { model.retryNow() }
                } else if let error = history.error, !history.isBusy {
                    ProblemLine(message: error, retry: { retry(history) })
                } else if history.isBusy {
                    HStack {
                        Spacer()
                        ProgressView().accessibilityLabel(L10n.historyLoading)
                        Spacer()
                    }
                } else if history.hasMore {
                    Button(L10n.historyOlder) { model.loadOlderHistory() }
                } else if !canAsk, model.missionState.isInitialLoaded {
                    Text(L10n.historyUpdate(model.hostName)).foregroundStyle(Color.quietText)
                } else if history.isLoaded, rows.isEmpty {
                    Text(L10n.historyEmpty)
                }
            } footer: {
                Text(L10n.historyFooter).foregroundStyle(Color.quietText)
            }
        }
        .listStyle(.insetGrouped)
        .refreshable {
            guard canAsk else { return }
            model.loadHistory()
            try? await Task.sleep(for: .seconds(1))
        }
    }

    private func retry(_ history: HistoryState) {
        if history.hasMore { model.loadOlderHistory() } else { model.loadHistory() }
    }
}
