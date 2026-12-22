import HerdallShared
import SwiftUI

// MARK: - Inline Subagents Roster

private struct SubagentRowItem: Identifiable {
    let id: String
    let sub: ActiveSubagent
}

struct InstrumentSubagentsBlock: View {
    let subagents: [ActiveSubagent]
    let palette: HerdallPalette
    let maxVisible: Int?
    let onTapOverflow: (() -> Void)?
    var sessionKey: String = ""
    var autoCollapseInGateFocus: Bool = false

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var userExpandedInGateFocus = false
    /// Status glyph columns grow with the scaled glyphs so labels stay aligned across rows.
    @ScaledMetric(relativeTo: .caption2) private var collapsedGlyphBox: CGFloat = 16
    @ScaledMetric(relativeTo: .caption2) private var rowGlyphColumn: CGFloat = 15

    private var hasActive: Bool {
        subagents.contains { $0.isActive }
    }

    private var isCollapsed: Bool {
        autoCollapseInGateFocus && !userExpandedInGateFocus
    }

    var body: some View {
        Group {
            if isCollapsed {
                collapsedBar
            } else if hasActive {
                TimelineView(.periodic(from: .now, by: 1)) { ctx in
                    content(nowMs: Int64(ctx.date.timeIntervalSince1970 * 1000))
                }
            } else {
                content(nowMs: Int64(Date().timeIntervalSince1970 * 1000))
            }
        }
        .onChange(of: sessionKey) { _, _ in
            userExpandedInGateFocus = false
        }
        .onChange(of: autoCollapseInGateFocus) { _, _ in
            userExpandedInGateFocus = false
        }
    }

    private var collapsedBar: some View {
        let (badgeText, badgeColor) = headerBadge()
        let firstActiveLabel = subagents.first(where: { $0.isActive })?.displayLabel
        let summaryText = firstActiveLabel.map { "Subagents · \(badgeText) · \($0)" } ?? "Subagents · \(badgeText)"

        return Button {
            HerdallHaptics.tick()
            withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
                userExpandedInGateFocus = true
            }
        } label: {
            HStack(spacing: 9) {
                Group {
                    if subagents.contains(where: { $0.status == .waiting }) {
                        Image(systemName: "hand.raised.fill")
                            .herdallText(.caption, weight: .semibold)
                            .foregroundStyle(palette.waiting)
                    } else if hasActive {
                        PulsingStatusDot(color: palette.running, shouldPulse: true, size: 7.5)
                    } else {
                        Image(systemName: "person.2.fill")
                            .herdallText(.caption, weight: .semibold)
                            .foregroundStyle(badgeColor)
                    }
                }
                .frame(width: collapsedGlyphBox, height: collapsedGlyphBox, alignment: .center)

                Text(summaryText)
                    .herdallText(.bodySmall, weight: .medium)
                    .monospacedDigit()
                    .foregroundStyle(palette.textSecondary)
                    .lineLimit(2)
                    .minimumScaleFactor(0.9)
                    .frame(maxWidth: .infinity, alignment: .leading)

                Image(systemName: "chevron.down")
                    .herdallText(.caption, weight: .semibold)
                    .foregroundStyle(palette.textMuted)
                    .accessibilityHidden(true)
            }
            .padding(.horizontal, 20)
            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(summaryText), collapsed")
        .accessibilityHint("Double tap to expand subagents")
    }

    private func headerBadge() -> (String, Color) {
        let total = subagents.count
        let waitingCount = subagents.filter { $0.status == .waiting }.count
        let runningCount = subagents.filter { $0.isActive }.count
        let errorCount = subagents.filter { $0.status == .error }.count
        let doneCount = subagents.filter { $0.status == .done }.count
        let finishedCount = total - runningCount

        if waitingCount > 0 {
            return ("WAIT", palette.waiting)
        }
        if runningCount > 0 && finishedCount > 0 {
            return ("\(finishedCount)/\(total) DONE", palette.antigravity)
        }
        if runningCount > 0 {
            return ("\(runningCount) ACTIVE", palette.running)
        }
        if errorCount > 0 && doneCount == 0 {
            return ("\(errorCount) ERR", palette.error)
        }
        if errorCount > 0 {
            return ("\(doneCount)/\(total) DONE", palette.waiting)
        }
        return ("\(total) DONE", palette.textSecondary)
    }

    @ViewBuilder
    private func content(nowMs: Int64) -> some View {
        let (badgeText, badgeColor) = headerBadge()
        let visibleSubs = maxVisible.map { Array(subagents.prefix($0)) } ?? subagents
        let extraCount = max(0, subagents.count - visibleSubs.count)
        let rowItems = visibleSubs.enumerated().map { idx, sub in
            SubagentRowItem(id: sub.stableId(index: Int32(idx)), sub: sub)
        }

        VStack(alignment: .leading, spacing: 9) {
            if autoCollapseInGateFocus {
                Button {
                    HerdallHaptics.tick()
                    withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
                        userExpandedInGateFocus = false
                    }
                } label: {
                    HStack(alignment: .center, spacing: 8) {
                        Text("SUBAGENTS")
                            .herdallText(.label, weight: .semibold)
                            .tracking(0.8)
                            .foregroundStyle(palette.textMuted)

                        Spacer(minLength: 8)

                        Text(badgeText)
                            .herdallText(.caption, weight: .bold, design: .monospaced)
                            .monospacedDigit()
                            .foregroundStyle(badgeColor)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(badgeColor.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))

                        Image(systemName: "chevron.up")
                            .herdallText(.caption, weight: .semibold)
                            .foregroundStyle(palette.textMuted)
                            .accessibilityHidden(true)
                    }
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Subagents, \(badgeText), expanded")
                .accessibilityHint("Double tap to collapse subagents")
            } else {
                HStack(alignment: .center, spacing: 8) {
                    Text("SUBAGENTS")
                        .herdallText(.label, weight: .semibold)
                        .tracking(0.8)
                        .foregroundStyle(palette.textMuted)

                    Spacer(minLength: 8)

                    Text(badgeText)
                        .herdallText(.caption, weight: .bold, design: .monospaced)
                        .monospacedDigit()
                        .foregroundStyle(badgeColor)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(badgeColor.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
                }
            }

            VStack(alignment: .leading, spacing: 7) {
                ForEach(rowItems) { item in
                    subagentRow(item.sub, nowMs: nowMs)
                }
            }

            if extraCount > 0, let onTapOverflow {
                Button {
                    HerdallHaptics.tick()
                    onTapOverflow()
                } label: {
                    HStack(spacing: 5) {
                        Text("View all \(subagents.count) subagents")
                            .herdallText(.bodySmall, weight: .semibold)
                            .foregroundStyle(palette.antigravity)
                        Spacer(minLength: 4)
                        Image(systemName: "chevron.right")
                            .herdallText(.caption, weight: .semibold)
                            .foregroundStyle(palette.antigravity)
                            .accessibilityHidden(true)
                    }
                    .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 20)
        .padding(.top, autoCollapseInGateFocus ? 4 : 13)
        .padding(.bottom, 13)
    }

    @ViewBuilder
    private func subagentRow(_ sub: ActiveSubagent, nowMs: Int64) -> some View {
        let durationText = sub.formattedDuration(nowMs: nowMs)
        let statusWord: String = {
            switch sub.status {
            case .running: return "running"
            case .waiting: return "waiting for input"
            case .done: return "completed"
            case .error: return "failed"
            }
        }()
        let rowA11y = [sub.displayLabel, statusWord, sub.cleanActivity, durationText.isEmpty ? nil : durationText]
            .compactMap { $0 }
            .joined(separator: ", ")

        HStack(alignment: .center, spacing: 9) {
            Group {
                switch sub.status {
                case .running:
                    PulsingStatusDot(color: palette.running, shouldPulse: true, size: 7.5)
                case .waiting:
                    Image(systemName: "hand.raised.fill")
                        .herdallText(.caption, weight: .semibold)
                        .foregroundStyle(palette.waiting)
                case .done:
                    Image(systemName: "checkmark")
                        .herdallText(.caption, weight: .bold)
                        .foregroundStyle(palette.running.opacity(palette.isDark ? 0.85 : 0.90))
                case .error:
                    Image(systemName: "exclamationmark.triangle.fill")
                        .herdallText(.caption, weight: .semibold)
                        .foregroundStyle(palette.error)
                }
            }
            .frame(width: rowGlyphColumn, alignment: .center)

            VStack(alignment: .leading, spacing: 1.5) {
                Text(sub.displayLabel)
                    .herdallText(.bodySmall, weight: .medium)
                    .foregroundStyle(sub.isActive ? palette.textPrimary : palette.textSecondary)
                    .lineLimit(1)
                if let act = sub.cleanActivity {
                    Text(act)
                        .herdallText(.bodySmall)
                        .foregroundStyle(sub.status == .error ? palette.error : (sub.status == .waiting ? palette.waiting : palette.textMuted))
                        .lineLimit(1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)

            if !durationText.isEmpty {
                Text(durationText)
                    .herdallText(.label, weight: .medium, design: .monospaced)
                    .monospacedDigit()
                    .foregroundStyle(palette.textMuted)
                    .fixedSize(horizontal: true, vertical: false)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(rowA11y)
    }
}

// MARK: - Inline Plan Steps Checklist (Adaptive Folding, Slot 2 Hero-Only)

private struct StepActiveDot: View {
    let color: Color

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var pulsed = false

    var body: some View {
        let shouldPulse = !reduceMotion
        ZStack {
            Circle()
                .fill(color.opacity(shouldPulse && pulsed ? 0.14 : 0.24))
                .frame(width: 14, height: 14)
                .scaleEffect(shouldPulse ? (pulsed ? 1.12 : 0.94) : 1.0)
                .id(shouldPulse)
                .animation(
                    shouldPulse
                        ? .easeInOut(duration: 1.15).repeatForever(autoreverses: true)
                        : .linear(duration: 0.01),
                    value: pulsed
                )
            Circle()
                .fill(color)
                .frame(width: 6.5, height: 6.5)
        }
        .onAppear {
            pulsed = shouldPulse
        }
        .onDisappear {
            pulsed = false
        }
        .onChange(of: shouldPulse) { _, next in
            pulsed = next
        }
        .accessibilityHidden(true)
    }
}

struct InstrumentStepsBlock: View {
    let session: SessionSnapshot
    let palette: HerdallPalette
    let isGateFocusMode: Bool
    let hasSubagents: Bool

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var userUnfolded = false
    @State private var showAllSteps = false
    /// The step glyph box grows with the scaled glyphs so step labels stay aligned.
    @ScaledMetric(relativeTo: .subheadline) private var stepGlyphBox: CGFloat = 16

    private var steps: [RunNode] { session.planSteps }
    private var completedCount: Int { Int(session.completedStepsCount) }
    private var totalCount: Int { steps.count }
    private var allDone: Bool { totalCount > 0 && completedCount == totalCount && !session.hasFailedSteps }
    private var isCompletedOrIdle: Bool { session.status == .ended || session.status == .idle }
    private var autoCollapseByDefault: Bool { isGateFocusMode || isCompletedOrIdle }
    private var isCollapsed: Bool { autoCollapseByDefault && !userUnfolded }

    private var activeAccent: Color {
        if session.hasFailedSteps { return palette.error }
        if allDone { return palette.running }
        if session.status == .waitingInput { return palette.waiting }
        return palette.sessionAccent(session)
    }

    private var chipColor: Color { activeAccent }

    var body: some View {
        Group {
            if isCollapsed {
                collapsedDisclosureBar
            } else {
                expandedContent
            }
        }
        .onChange(of: session.sessionKey) { _, _ in
            userUnfolded = false
            showAllSteps = false
        }
        .onChange(of: isGateFocusMode) { _, _ in
            userUnfolded = false
            showAllSteps = false
        }
        .onChange(of: isCompletedOrIdle) { _, _ in
            userUnfolded = false
            showAllSteps = false
        }
    }

    private var collapsedDisclosureBar: some View {
        let iconName: String = {
            if session.hasFailedSteps { return "exclamationmark.circle.fill" }
            if isCompletedOrIdle && allDone { return "checkmark.circle.fill" }
            return "checklist"
        }()
        let iconColor: Color = {
            if session.hasFailedSteps { return palette.error }
            if isCompletedOrIdle && allDone { return palette.running }
            return chipColor
        }()
        let summaryText: String = {
            if isCompletedOrIdle {
                if session.hasFailedSteps { return "\(completedCount)/\(totalCount) steps · failed" }
                if allDone { return "\(completedCount)/\(totalCount) steps completed" }
                return "\(completedCount)/\(totalCount) steps"
            }
            if let active = session.activeStepHeadline {
                return "\(completedCount)/\(totalCount) steps · \(active)"
            }
            if session.hasFailedSteps {
                return "\(completedCount)/\(totalCount) steps · failed"
            }
            return "\(completedCount)/\(totalCount) steps"
        }()

        return Button {
            HerdallHaptics.tick()
            withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
                userUnfolded = true
            }
        } label: {
            HStack(spacing: 10) {
                Image(systemName: iconName)
                    .herdallText(.bodySmall, weight: .semibold)
                    .foregroundStyle(iconColor)
                    .frame(width: stepGlyphBox, height: stepGlyphBox, alignment: .center)
                    .accessibilityHidden(true)

                Text(summaryText)
                    .herdallText(.bodySmall, weight: .medium)
                    .monospacedDigit()
                    .foregroundStyle(session.hasFailedSteps ? palette.error : palette.textSecondary)
                    .lineLimit(2)
                    .minimumScaleFactor(0.9)
                    .frame(maxWidth: .infinity, alignment: .leading)

                Image(systemName: "chevron.down")
                    .herdallText(.caption, weight: .semibold)
                    .foregroundStyle(palette.textMuted)
                    .accessibilityHidden(true)
            }
            .padding(.horizontal, 20)
            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(summaryText), collapsed")
        .accessibilityHint("Double tap to expand plan steps")
    }

    private var expandedContent: some View {
        let windowLimit = hasSubagents ? 3 : 4
        let visibleSteps = showAllSteps ? steps : session.compactPlanSteps(limit: Int32(windowLimit))
        let hasOverflow = totalCount > windowLimit

        return VStack(alignment: .leading, spacing: 10) {
            // Header row
            if autoCollapseByDefault {
                Button {
                    HerdallHaptics.tick()
                    withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
                        userUnfolded = false
                    }
                } label: {
                    headerRowContent(showCollapseChevron: true)
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Steps, \(completedCount) of \(totalCount), expanded")
                .accessibilityHint("Double tap to collapse plan steps")
            } else {
                headerRowContent(showCollapseChevron: false)
                    .accessibilityElement(children: .combine)
                    .accessibilityLabel("Steps, \(completedCount) of \(totalCount)")
            }

            // Integrated 4pt progress bar (micro-segmented <= 12, determinate > 12)
            integratedProgressBar

            // Step rows
            VStack(alignment: .leading, spacing: 8) {
                ForEach(keyedSteps(visibleSteps), id: \.key) { item in
                    stepRow(item.step)
                }
            }

            // Expand / collapse toggle when total steps exceed compact window
            if hasOverflow {
                Button {
                    HerdallHaptics.tick()
                    withAnimation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0)) {
                        showAllSteps.toggle()
                    }
                } label: {
                    HStack(spacing: 5) {
                        Text(showAllSteps ? "Show fewer" : "Show all \(totalCount) steps")
                            .herdallText(.bodySmall, weight: .semibold)
                            .monospacedDigit()
                            .foregroundStyle(palette.antigravity)
                        Spacer(minLength: 4)
                        Image(systemName: showAllSteps ? "chevron.up" : "chevron.down")
                            .herdallText(.caption, weight: .semibold)
                            .foregroundStyle(palette.antigravity)
                            .accessibilityHidden(true)
                    }
                    .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(
                    showAllSteps
                        ? "Show fewer steps, expanded, showing all \(totalCount) steps"
                        : "Show all \(totalCount) steps, collapsed, showing \(visibleSteps.count) of \(totalCount)"
                )
            }
        }
        .padding(.horizontal, 20)
        .padding(.top, autoCollapseByDefault ? 4 : 14)
        .padding(.bottom, hasOverflow ? 6 : 14)
    }

    private func headerRowContent(showCollapseChevron: Bool) -> some View {
        HStack(alignment: .center, spacing: 8) {
            Text("STEPS")
                .herdallText(.label, weight: .semibold)
                .tracking(0.8)
                .foregroundStyle(palette.textMuted)

            Spacer(minLength: 8)

            Text("\(completedCount)/\(totalCount)")
                .herdallText(.caption, weight: .bold, design: .monospaced)
                .monospacedDigit()
                .foregroundStyle(chipColor)
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(chipColor.opacity(palette.pillTintOpacity), in: RoundedRectangle(cornerRadius: 4, style: .continuous))

            if showCollapseChevron {
                Image(systemName: "chevron.up")
                    .herdallText(.caption, weight: .semibold)
                    .foregroundStyle(palette.textMuted)
                    .accessibilityHidden(true)
            }
        }
    }

    @ViewBuilder
    private var integratedProgressBar: some View {
        if totalCount <= 12 {
            HStack(spacing: totalCount > 8 ? 2 : 3) {
                ForEach(Array(steps.enumerated()), id: \.offset) { _, step in
                    Capsule(style: .continuous)
                        .fill(segmentColor(step.state))
                        .frame(maxWidth: .infinity)
                        .frame(height: 4)
                        .animation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0), value: step.state)
                }
            }
            .accessibilityHidden(true)
        } else {
            let fraction = CGFloat(session.stepProgressFraction?.doubleValue ?? 0.06)
            GeometryReader { geo in
                let trackWidth = max(0, geo.size.width)
                let clamped = max(0.06, min(1.0, fraction))
                let fillWidth = trackWidth > 0 ? min(trackWidth, max(8, trackWidth * clamped)) : 0
                ZStack(alignment: .leading) {
                    Capsule(style: .continuous)
                        .fill(palette.track)
                    Capsule(style: .continuous)
                        .fill(chipColor)
                        .frame(width: fillWidth)
                        .animation(reduceMotion ? nil : .spring(duration: 0.26, bounce: 0), value: fraction)
                }
                .clipShape(Capsule(style: .continuous))
            }
            .frame(height: 4)
            .accessibilityHidden(true)
        }
    }

    @ViewBuilder
    private func stepRow(_ step: RunNode) -> some View {
        let lower = step.state.lowercased()
        let isActive = lower == "active"
        let isError = lower == "error"
        let isDone = lower == "done"
        let isSkipped = lower == "skipped"

        let textColor: Color = {
            if isActive { return palette.textPrimary }
            if isError { return palette.error }
            if isDone { return palette.textSecondary }
            return palette.textMuted
        }()

        HStack(alignment: .top, spacing: 10) {
            Group {
                if isDone {
                    Image(systemName: "checkmark.circle.fill")
                        .herdallText(.bodySmall, weight: .semibold)
                        .foregroundStyle(palette.running.opacity(palette.isDark ? 0.88 : 0.92))
                } else if isSkipped {
                    Image(systemName: "minus.circle")
                        .herdallText(.bodySmall, weight: .medium)
                        .foregroundStyle(palette.textMuted)
                } else if isError {
                    Image(systemName: "exclamationmark.circle.fill")
                        .herdallText(.bodySmall, weight: .semibold)
                        .foregroundStyle(palette.error)
                } else if isActive {
                    StepActiveDot(color: activeAccent)
                } else {
                    Circle()
                        .strokeBorder(palette.textMuted.opacity(0.65), lineWidth: 1.5)
                        .frame(width: 7.5, height: 7.5)
                }
            }
            .frame(width: stepGlyphBox, height: stepGlyphBox, alignment: .center)
            .padding(.top, 1.5)
            .accessibilityHidden(true)

            Text(step.label)
                .herdallFont(isActive || isError ? 13.5 : 13, weight: isActive || isError ? .medium : .regular)
                .foregroundStyle(textColor)
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(stepStatusWord(lower)): \(step.label)")
    }

    private func segmentColor(_ state: String) -> Color {
        switch state.lowercased() {
        case "done": return palette.running
        case "skipped": return palette.running.opacity(palette.isDark ? 0.48 : 0.42)
        case "active": return activeAccent
        case "error": return palette.error
        default: return palette.track
        }
    }

    private func keyedSteps(_ list: [RunNode]) -> [(key: String, step: RunNode)] {
        var seen: [String: Int] = [:]
        return list.map { step in
            let count = (seen[step.id] ?? 0) + 1
            seen[step.id] = count
            let key = count == 1 ? step.id : "\(step.id)#\(count)"
            return (key, step)
        }
    }

    private func stepStatusWord(_ lowerState: String) -> String {
        switch lowerState {
        case "done": return "Completed"
        case "skipped": return "Skipped"
        case "error": return "Failed"
        case "active": return "In progress"
        default: return "Pending"
        }
    }
}

