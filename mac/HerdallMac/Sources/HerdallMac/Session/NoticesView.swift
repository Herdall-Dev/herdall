import HerdallMacCore
import SwiftUI

/// Everything about a session the user should know but does not have to act on: warnings from other
/// sessions, running rules, queued notes, a limit that runs low. Nothing here for a normal session.
struct NoticesView: View {
    let session: SessionSnapshot
    @Environment(MacAppModel.self) private var model

    var body: some View {
        // Nothing at all for a normal session, not even an empty view that takes up spacing.
        if !notices(nowMs: MacAppModel.nowMs).isEmpty {
            TimelineView(.periodic(from: .now, by: 30)) { context in
                let notices = self.notices(nowMs: context.date.ms)
                VStack(alignment: .leading, spacing: 7) {
                    ForEach(notices) { notice in
                        HStack(alignment: .firstTextBaseline, spacing: 10) {
                            VStack(alignment: .leading, spacing: 1) {
                                Text(notice.text).foregroundStyle(notice.isWarning ? Theme.warningText : Theme.quiet)
                                if let detail = notice.detail {
                                    Text(detail).font(.callout).foregroundStyle(Theme.quiet)
                                }
                            }
                            .fixedSize(horizontal: false, vertical: true)
                            Spacer(minLength: 0)
                            if let title = notice.actionTitle {
                                Button(title, action: notice.action).buttonStyle(.link)
                            }
                        }
                    }
                }
                .onChange(of: notices.map(\.text)) { old, new in
                    // VoiceOver hears a warning that comes up while the session is open.
                    for text in new where !old.contains(text) { postAccessibilityAnnouncement(text) }
                }
            }
        }
    }

    private struct Notice: Identifiable {
        let id: String
        let text: String
        var detail: String?
        var isWarning = false
        var actionTitle: String?
        var action: () -> Void = {}
    }

    private func notices(nowMs: Int64) -> [Notice] {
        var list: [Notice] = []
        let key = session.sessionKey
        for advisory in session.advisories {
            let other = advisory.relatedSessions.compactMap { model.missionState.sessions[$0] }
                .first { $0.sessionKey != key }
            list.append(Notice(
                id: "advisory-\(advisory.id)",
                text: advisory.title,
                detail: advisory.detail,
                isWarning: advisory.severity != .info,
                actionTitle: other == nil ? nil : "Show the other session",
                action: { if let other { model.showInWindow(other.sessionKey) } }
            ))
        }
        if session.status == .running, let hint = model.handoffHint(for: session) {
            list.append(Notice(
                id: "handoff", text: hint, isWarning: true, actionTitle: "Hand off",
                action: { model.openHandoff(for: key) }
            ))
        }
        if session.status != .waitingInput, session.visibleGateFallback(nowMs: nowMs)?.reason == .answeredOnHost {
            list.append(Notice(id: "answered", text: "Answered in the terminal."))
        }
        if let line = session.quotaAutoResumeLine(nowMs: nowMs) {
            list.append(Notice(id: "auto-resume", text: line))
        }
        if session.cloud == nil, let badge = session.approvalPostureBadge {
            list.append(Notice(
                id: "posture",
                text: session.isRemoteApprovalOff ? "This session does not ask Herdall before it acts." : badge
            ))
        }
        if session.brakePending {
            list.append(Notice(id: "brake", text: "Pausing at the next step."))
        }
        if session.pendingSteeringCount > 0 {
            let count = session.pendingSteeringCount
            list.append(Notice(
                id: "notes",
                text: count == 1 ? "1 note is waiting to be read." : "\(count) notes are waiting to be read.",
                actionTitle: "Clear", action: { model.clearNotes(key) }
            ))
        }
        for rule in session.visibleAllowRules(nowMs: nowMs) {
            list.append(Notice(
                id: "rule-\(rule.pattern)",
                text: "Allowed until \(clockLabel(rule.expiresAtMs, nowMs: nowMs)): \(ruleTarget(rule.pattern))",
                actionTitle: "Stop", action: { model.revokeAllowRule(rule, in: session) }
            ))
        }
        return list
    }

    /// "edits in src/routes", from the same words as the checkbox.
    private func ruleTarget(_ pattern: String) -> String {
        var text = allowRuleLabel(pattern)
        if text.hasPrefix("Allow ") { text.removeFirst("Allow ".count) }
        if text.hasSuffix(" for 30 min") { text.removeLast(" for 30 min".count) }
        return text
    }
}
