import HerdallShared
import SwiftUI

struct HerdallPalette {
    let isDark: Bool
    let canvas: Color
    let surface: Color
    let surfaceElevated: Color
    let inset: Color
    let hairline: Color
    let hairlineStrong: Color
    let track: Color
    let textPrimary: Color
    let textSecondary: Color
    let textMuted: Color
    let running: Color
    let waiting: Color
    let error: Color
    let idle: Color
    let stale: Color
    let antigravity: Color
    let claude: Color
    let grok: Color
    let onRunning: Color
    let onAccent: Color
    let onWaiting: Color
    let onError: Color

    var pillTintOpacity: Double { isDark ? 0.14 : 0.10 }

    /// Verified WCAG AA (>= 4.83:1 on all surface/elevated pairs) Instrument dark palette.
    static let dark = HerdallPalette(
        isDark: true,
        canvas: Color(hex: 0x0A0B0E),
        surface: Color(hex: 0x12141A),
        surfaceElevated: Color(hex: 0x1A1D26),
        inset: Color(hex: 0x0E1015),
        hairline: Color.white.opacity(0.08),
        hairlineStrong: Color.white.opacity(0.14),
        track: Color.white.opacity(0.11),
        textPrimary: Color(hex: 0xF4F5F7),
        textSecondary: Color(hex: 0xA5AEBC),
        textMuted: Color(hex: 0x848E9F),
        running: Color(hex: 0x34D399),
        waiting: Color(hex: 0xFBBF24),
        error: Color(hex: 0xF87171),
        idle: Color(hex: 0x8E95A5),
        stale: Color(hex: 0x747E90),
        antigravity: Color(hex: 0x38BDF8),
        claude: Color(hex: 0xE89274),
        grok: Color(hex: 0xB59BFA),
        onRunning: Color(hex: 0x062218),
        onAccent: Color(hex: 0x04131E),
        onWaiting: Color(hex: 0x1B1202),
        onError: Color(hex: 0x2B0707)
    )

    /// Verified WCAG AA (>= 4.72:1 on canvas, surface, inset, and 10% tinted pills) Instrument light palette.
    static let light = HerdallPalette(
        isDark: false,
        canvas: Color(hex: 0xF5F5F3),
        surface: Color(hex: 0xFFFFFF),
        surfaceElevated: Color(hex: 0xECECE8),
        inset: Color(hex: 0xF0F0EC),
        hairline: Color(hex: 0x111318, alpha: 0.08),
        hairlineStrong: Color(hex: 0x111318, alpha: 0.15),
        track: Color(hex: 0x111318, alpha: 0.10),
        textPrimary: Color(hex: 0x111318),
        textSecondary: Color(hex: 0x4A5160),
        textMuted: Color(hex: 0x5A6272),
        running: Color(hex: 0x046C4E),
        waiting: Color(hex: 0x9A4108),
        error: Color(hex: 0xB91C1C),
        idle: Color(hex: 0x5A6272),
        stale: Color(hex: 0x666F80),
        antigravity: Color(hex: 0x0369A1),
        claude: Color(hex: 0xB44B27),
        grok: Color(hex: 0x6D28D9),
        onRunning: Color.white,
        onAccent: Color.white,
        onWaiting: Color.white,
        onError: Color.white
    )

    static func forScheme(_ scheme: ColorScheme) -> HerdallPalette {
        scheme == .dark ? .dark : .light
    }

    func statusColor(_ status: SessionStatus) -> Color {
        switch status {
        case .running: return running
        case .waitingInput: return waiting
        case .error: return error
        case .idle: return idle
        case .stale, .ended: return stale
        }
    }

    func agentColor(_ agent: AgentKind) -> Color {
        switch agent {
        case .antigravity, .gemini: return antigravity
        case .claude: return claude
        case .grok, .opencode: return grok
        case .codex, .windsurf, .custom: return running
        case .cline: return waiting
        default: return antigravity
        }
    }

    func sessionAccent(_ session: SessionSnapshot) -> Color {
        if let raw = session.run?.accent?.lowercased() {
            switch raw {
            case "emerald", "green": return running
            case "cyan", "sky": return antigravity
            case "violet", "purple": return grok
            case "amber", "orange": return waiting
            case "coral", "red", "rose": return claude
            case "blue": return antigravity
            default: break
            }
        }
        return agentColor(session.agent)
    }

    func agentColor(rawName: String) -> Color {
        switch rawName.lowercased() {
        case "antigravity", "gemini", "gemini cli": return antigravity
        case "claude": return claude
        case "grok", "grok build", "cursor", "opencode": return grok
        case "codex", "windsurf": return running
        case "cline": return waiting
        default: return antigravity
        }
    }

    func contextTone(usedPct: Int) -> Color {
        if usedPct >= 90 { return error }
        if usedPct >= 75 { return waiting }
        return antigravity
    }

    func quotaTone(remainingPct: Int) -> Color {
        if remainingPct <= 10 { return error }
        if remainingPct <= 25 { return waiting }
        return running
    }
}

extension Color {
    init(hex: UInt32, alpha: Double = 1.0) {
        let r = Double((hex >> 16) & 0xFF) / 255.0
        let g = Double((hex >> 8) & 0xFF) / 255.0
        let b = Double(hex & 0xFF) / 255.0
        self.init(.sRGB, red: r, green: g, blue: b, opacity: alpha)
    }
}

enum HerdallFormatting {
    static func relativeAge(timestampMs: Int64, nowMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)) -> String {
        guard timestampMs > 0 else { return "—" }
        let deltaSec = max(0, (nowMs - timestampMs) / 1000)
        if deltaSec < 5 { return "now" }
        if deltaSec < 60 { return "\(deltaSec)s" }
        let mins = deltaSec / 60
        if mins < 60 { return "\(mins)m" }
        let hrs = mins / 60
        if hrs < 24 { return "\(hrs)h" }
        return "\(hrs / 24)d"
    }

    static func dialClock(sinceMs: Int64, nowMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)) -> String {
        guard sinceMs > 0 else { return "00:00" }
        let deltaSec = max(0, (nowMs - sinceMs) / 1000)
        if deltaSec < 3600 {
            let mins = deltaSec / 60
            let secs = deltaSec % 60
            return String(format: "%02lld:%02lld", mins, secs)
        }
        let hrs = deltaSec / 3600
        if hrs < 24 {
            let mins = (deltaSec % 3600) / 60
            return "\(hrs)h \(mins)m"
        }
        let days = hrs / 24
        let remHrs = hrs % 24
        return "\(days)d \(remHrs)h"
    }

    static func durationMs(_ ms: Int64) -> String {
        if ms < 1000 { return "\(ms)ms" }
        let sec = Double(ms) / 1000.0
        if sec < 60.0 { return String(format: "%.1fs", sec) }
        let mins = Int(sec) / 60
        let rem = Int(sec) % 60
        return "\(mins)m \(rem)s"
    }

    static func clockTime(timestampMs: Int64) -> String {
        guard timestampMs > 0 else { return "--:--:--" }
        let date = Date(timeIntervalSince1970: Double(timestampMs) / 1000.0)
        return clockFormatter.string(from: date)
    }

    static func countdown(untilMs: Int64, nowMs: Int64 = Int64(Date().timeIntervalSince1970 * 1000)) -> String {
        let remSec = max(0, (untilMs - nowMs) / 1000)
        let mins = remSec / 60
        let secs = remSec % 60
        return String(format: "%02lld:%02lld", mins, secs)
    }

    private static let clockFormatter: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "HH:mm:ss"
        return f
    }()
}

struct RelativeAgeText: View {
    let timestampMs: Int64

    var body: some View {
        TimelineView(.periodic(from: .now, by: 15)) { context in
            let nowMs = Int64(context.date.timeIntervalSince1970 * 1000)
            Text(HerdallFormatting.relativeAge(timestampMs: timestampMs, nowMs: nowMs))
                .monospacedDigit()
        }
    }
}

struct LiveDialClockText: View {
    let sinceMs: Int64

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let nowMs = Int64(context.date.timeIntervalSince1970 * 1000)
            Text(HerdallFormatting.dialClock(sinceMs: sinceMs, nowMs: nowMs))
                .monospacedDigit()
                .contentTransition(.numericText())
        }
    }
}

// MARK: - Dynamic Type

/// Scales a fixed design size with Dynamic Type while keeping it pixel-identical at the default size.
struct HerdallScaledFont: ViewModifier {
    @ScaledMetric private var size: CGFloat
    private let weight: Font.Weight
    private let design: Font.Design

    init(size: CGFloat, weight: Font.Weight, design: Font.Design, relativeTo style: Font.TextStyle) {
        _size = ScaledMetric(wrappedValue: size, relativeTo: style)
        self.weight = weight
        self.design = design
    }

    func body(content: Content) -> some View {
        content.font(.system(size: size, weight: weight, design: design))
    }
}

/// Named semantic typography roles shared across iOS and Android (`HerdallTextRoles`).
/// Enforces an 11 pt label floor and 12 pt minimum on risk badges while preserving Dynamic Type.
enum HerdallTextRole {
    case title
    case kpi
    case headline
    case subheadline
    case body
    case bodySmall
    case label
    case caption
    case badge
    case counter
    case code

    var size: CGFloat {
        switch self {
        case .title: return 28
        case .kpi: return 24
        case .headline: return 18
        case .subheadline: return 14.5
        case .body: return 14
        case .bodySmall: return 12.5
        case .label: return 11.5
        case .caption: return 11
        case .badge: return 12
        case .counter: return 12
        case .code: return 12.5
        }
    }

    var defaultWeight: Font.Weight {
        switch self {
        case .title, .kpi, .headline, .badge: return .bold
        case .subheadline, .label, .counter: return .semibold
        case .caption: return .medium
        case .body, .bodySmall, .code: return .regular
        }
    }

    var defaultDesign: Font.Design {
        switch self {
        case .kpi, .badge, .counter, .code: return .monospaced
        default: return .default
        }
    }
}

extension View {
    /// Applies a named semantic typography role backed by Dynamic Type (`herdallFont`).
    func herdallText(
        _ role: HerdallTextRole,
        weight: Font.Weight? = nil,
        design: Font.Design? = nil
    ) -> some View {
        herdallFont(
            role.size,
            weight: weight ?? role.defaultWeight,
            design: design ?? role.defaultDesign
        )
    }

    /// The app's font primitive: a design size that follows the reader's text size. Use it in place of
    /// `.font(.system(size:))`, which never scales.
    func herdallFont(
        _ size: CGFloat,
        weight: Font.Weight = .regular,
        design: Font.Design = .default,
        relativeTo style: Font.TextStyle? = nil
    ) -> some View {
        modifier(HerdallScaledFont(
            size: size,
            weight: weight,
            design: design,
            relativeTo: style ?? .herdallStyle(for: size)
        ))
    }
}

extension Font.TextStyle {
    /// The text style each design size scales with.
    static func herdallStyle(for size: CGFloat) -> Font.TextStyle {
        switch size {
        case ..<11.25: return .caption2
        case ..<12.25: return .caption
        case ..<13.5: return .footnote
        case ..<15.5: return .subheadline
        case ..<17.5: return .body
        case ..<21: return .title3
        case ..<26: return .title2
        case ..<32: return .title
        default: return .largeTitle
        }
    }
}

/// Lays a row of equal-width actions side by side, and stacks them when their labels no longer fit
/// on one line (large text sizes, long translations), so a label wraps or stacks instead of clipping.
struct AdaptiveActionRow<Content: View>: View {
    var spacing: CGFloat = 8
    @ViewBuilder let content: Content

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: spacing) { content }
            VStack(spacing: spacing) { content }
        }
    }
}
