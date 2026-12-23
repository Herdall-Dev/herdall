import AppIntents
import SwiftUI
import WidgetKit

// The parts the Live Activity and the home screen widget share. Nothing here may allow, deny or give
// more time: a phone that lies on a table must never answer for you.

/// The same shapes as in the app: orange circle with "!", red square with "x", blue dot, grey ring.
struct GlanceMark: View {
    let state: GlanceState
    @Environment(\.widgetRenderingMode) private var mode

    var body: some View {
        Group {
            switch state {
            case .needsYou: symbol("exclamationmark.circle.fill", Color.black.opacity(0.88), .stateNeedsYou)
            case .failed: symbol("xmark.square.fill", .white, .stateFailed)
            case .working: Image(systemName: "circle.dotted").foregroundStyle(.secondary)
            case .done: symbol("checkmark.circle.fill", .white, .stateDone)
            }
        }
        .widgetAccentable()
        .accessibilityHidden(true)
    }

    /// Two colours only where the system shows them; else the inner shape would disappear.
    @ViewBuilder
    private func symbol(_ name: String, _ inner: Color, _ outer: Color) -> some View {
        if mode == .fullColor {
            Image(systemName: name).symbolRenderingMode(.palette).foregroundStyle(inner, outer)
        } else {
            Image(systemName: name).symbolRenderingMode(.monochrome)
        }
    }
}

extension GlanceCounts {
    /// The state the whole surface is in.
    var state: GlanceState {
        if needsYou > 0 { return .needsYou }
        if failed > 0 { return .failed }
        return working > 0 ? .working : .done
    }

    /// "3 need you".
    var lead: String {
        switch state {
        case .needsYou: needsYou == 1 ? L10n.glanceNeedsYouOne : L10n.glanceNeedYou(needsYou)
        case .failed: L10n.glanceFailed(failed)
        case .working: L10n.glanceWorking(working)
        case .done: L10n.glanceDone
        }
    }

    /// "1 failed, 2 working": what else there is, or nil.
    var rest: String? {
        var parts: [String] = []
        if state == .needsYou, failed > 0 { parts.append(L10n.glanceFailed(failed)) }
        if state != .working, working > 0 { parts.append(L10n.glanceWorking(working)) }
        return parts.isEmpty ? nil : parts.joined(separator: ", ")
    }

    var leadNumber: Int {
        switch state {
        case .needsYou: needsYou
        case .failed: failed
        case .working: working
        case .done: 0
        }
    }
}

/// Time left to answer. The system keeps it running without updates.
struct TimeLeft: View {
    let expiresAtMs: Int64?

    var body: some View {
        if let expiresAtMs {
            let end = Date(timeIntervalSince1970: Double(expiresAtMs) / 1000)
            if end > .now {
                Text(timerInterval: Date.now...end, countsDown: true)
                    .monospacedDigit()
                    .multilineTextAlignment(.trailing)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: 56)
            }
        }
    }
}

/// "Answer on studio-mac" for a request, "Mute" for everything else that calls for you.
struct GlanceAction: View {
    let item: GlanceItem
    let hostName: String
    let hostId: String?

    var body: some View {
        Group {
            if let gateId = item.gateId, let digest = item.payloadDigest, !gateId.isEmpty, !digest.isEmpty {
                Button(intent: DeferGateLiveIntent(gateId: gateId, payloadDigest: digest, hostId: hostId)) {
                    label(answerTitle)
                }
            } else if item.state == .needsYou || item.state == .failed {
                Button(intent: MuteSessionLiveIntent(sessionKey: item.sessionKey, hostId: hostId)) {
                    label(L10n.menuMute)
                }
            }
        }
        .buttonStyle(.bordered)
        .buttonBorderShape(.capsule)
        .tint(.primary)
    }

    /// The daemon sends a placeholder when it does not know the computer's name.
    private var answerTitle: String {
        let name = hostName.trimmingCharacters(in: .whitespacesAndNewlines)
        return ["", "herdall host", "this mac"].contains(name.lowercased())
            ? L10n.requestAnswerOnDefault : L10n.requestAnswerOn(name)
    }

    private func label(_ text: String) -> some View {
        Text(text).font(.subheadline.weight(.semibold)).lineLimit(1).frame(maxWidth: .infinity)
    }
}

/// Task and line of a session; only a hint while the phone is locked and hides previews.
struct GlanceText: View {
    let item: GlanceItem
    var lines = 2
    @Environment(\.redactionReasons) private var redaction

    var body: some View {
        if redaction.contains(.privacy) {
            Text(L10n.glanceHidden).font(.subheadline).foregroundStyle(.secondary).unredacted()
        } else {
            VStack(alignment: .leading, spacing: 2) {
                Text(item.title).font(.subheadline.weight(.semibold)).lineLimit(1)
                Text(item.line).font(.subheadline).lineLimit(lines)
            }
            .privacySensitive()
            .accessibilityElement(children: .combine)
        }
    }
}
