import HerdallMacCore
import SwiftUI

struct PanelFooter: View {
    @Environment(MacAppModel.self) private var model

    var body: some View {
        HStack(spacing: 14) {
            if model.showRunway {
                Button { model.panelPage = model.panelPage == .limits ? .inbox : .limits } label: { LimitsLine() }
                    .buttonStyle(.plain)
                    .help("Limits")
            }
            if model.awakeGuardActive {
                Image(systemName: "cup.and.saucer.fill")
                    .foregroundStyle(Theme.quiet)
                    .help("Keeping this Mac awake while agents work")
                    .accessibilityLabel("Keeping this Mac awake while agents work")
            }
            Spacer(minLength: 0)
            Group {
                Button("Open the window", systemImage: "sidebar.left") { model.openWindowById?(.main) }
                    .keyboardShortcut("o")
                    .help("Open the window")
                Button("History", systemImage: "clock.arrow.circlepath") {
                    model.panelPage = model.panelPage == .history ? .inbox : .history
                }
                .help("History")
                Button("Settings", systemImage: "slider.horizontal.3") { model.openWindowById?(.settings) }
                    .keyboardShortcut(",")
                    .help("Settings")
            }
            .labelStyle(.iconOnly)
            .buttonStyle(.borderless)
            .foregroundStyle(.primary)
            .imageScale(.large)
        }
        .padding(.horizontal, 16)
        .frame(height: 40)
    }
}

/// "Claude 24% left until 16:40   Codex 82%"
private struct LimitsLine: View {
    @Environment(MacAppModel.self) private var model

    var body: some View {
        TimelineView(.periodic(from: .now, by: 60)) { context in
            let limits = model.missionState.limitSummaries(nowMs: context.date.ms)
            Group {
                if limits.isEmpty {
                    Text("No limits yet").foregroundStyle(Theme.quiet)
                } else {
                    // The first with its reset time when there is room for it.
                    ViewThatFits(in: .horizontal) {
                        line(Array(limits.prefix(2)), withReset: true)
                        line(Array(limits.prefix(2)), withReset: false)
                        line(Array(limits.prefix(1)), withReset: false)
                    }
                }
            }
            .font(.callout)
            .monospacedDigit()
            .contentShape(.rect)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(limits.isEmpty ? "No limits yet" : limits.map(\.accessibilityLabel).joined(separator: ". "))
        }
    }

    private func line(_ limits: [LimitSummary], withReset: Bool) -> some View {
        HStack(spacing: 14) {
            ForEach(limits) { limit in
                let isFirst = limit.id == limits.first?.id
                let left = Text(isFirst ? "\(limit.percentLeft)% left" : "\(limit.percentLeft)%").bold()
                    .foregroundStyle(limit.isLow ? Theme.warningText : .primary)
                if isFirst, withReset, let reset = limit.resetsAtMs {
                    Text("\(limit.agentName) \(left) \(Text("until \(clockLabel(reset, nowMs: MacAppModel.nowMs))").foregroundStyle(Theme.quiet))")
                } else {
                    Text("\(limit.agentName) \(left)")
                }
            }
        }
        .fixedSize()
    }
}
