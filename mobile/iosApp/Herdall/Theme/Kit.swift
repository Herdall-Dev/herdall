import HerdallShared
import SwiftUI

// The app's own building blocks. Every iOS 26 call lives here, so the screens stay free of
// availability checks. Glass is only for controls that float over content: the limits capsule, the
// answer buttons, the message field and the toast.

/// Milliseconds since 1970, the unit every shared model function takes.
func currentTimeMs() -> Int64 {
    Int64(Date().timeIntervalSince1970 * 1000)
}

// MARK: - Floating bars and glass

extension View {
    /// Pins a bar to the bottom of a scroll view. iOS 26 adds the scroll edge effect; before that
    /// pass `.bar` for a full-width bar or `.clear` for a floating capsule.
    @ViewBuilder
    func floatingBar(
        legacyBackground: some ShapeStyle = .bar,
        @ViewBuilder _ bar: () -> some View
    ) -> some View {
        if #available(iOS 26.0, *) {
            safeAreaBar(edge: .bottom, spacing: 0) { bar() }
        } else {
            safeAreaInset(edge: .bottom, spacing: 0) {
                bar().frame(maxWidth: .infinity)
                    .background(legacyBackground, ignoresSafeAreaEdges: .bottom)
            }
        }
    }

    /// Pins a bar below the navigation bar, for what belongs to the whole screen.
    @ViewBuilder
    func topBar(@ViewBuilder _ bar: () -> some View) -> some View {
        if #available(iOS 26.0, *) {
            safeAreaBar(edge: .top, spacing: 0) { bar() }
        } else {
            safeAreaInset(edge: .top, spacing: 0) { bar().background(.bar, ignoresSafeAreaEdges: .top) }
        }
    }

    /// Hard behind the decision bar, which has bare text; soft behind the message field.
    @ViewBuilder
    func bottomEdge(hard: Bool) -> some View {
        if #available(iOS 26.0, *) {
            scrollEdgeEffectStyle(hard ? .hard : .soft, for: .bottom)
        } else {
            self
        }
    }

    /// The one tinted action on a screen.
    @ViewBuilder
    func primaryActionStyle(tint: Color = .actionFill) -> some View {
        if #available(iOS 26.0, *) {
            buttonStyle(.glassProminent).tint(tint)
        } else {
            buttonStyle(LegacyProminentButtonStyle(fill: tint))
        }
    }

    /// Every other action in a floating bar. `floats` means nothing opaque is behind it before 26.
    @ViewBuilder
    func secondaryActionStyle(floats: Bool = false) -> some View {
        if #available(iOS 26.0, *) {
            buttonStyle(.glass)
        } else if floats {
            buttonStyle(LegacyFloatingButtonStyle())
        } else {
            buttonStyle(LegacyQuietButtonStyle())
        }
    }

    /// Glass for a floating control that is not a button (text field, hold button, toast).
    @ViewBuilder
    func floatingGlass<S: InsettableShape>(
        in shape: S,
        tint: Color? = nil,
        interactive: Bool = false
    ) -> some View {
        if #available(iOS 26.0, *) {
            glassEffect(.regular.tint(tint).interactive(interactive), in: shape)
        } else if let tint {
            background(tint, in: shape)
        } else {
            background(.regularMaterial, in: shape)
                .overlay { shape.strokeBorder(.separator, lineWidth: 0.5) }
        }
    }

    /// Hides the bar title where the content already shows it. The back menu and VoiceOver keep it.
    @ViewBuilder
    func hidesBarTitle() -> some View {
        if #available(iOS 26.0, *) {
            toolbar(removing: .title)
        } else {
            toolbar {
                ToolbarItem(placement: .principal) { Text(verbatim: "").accessibilityHidden(true) }
            }
        }
    }
}

// MARK: - Sheets

extension View {
    /// Half height first, full height when pulled up. The system draws the rest of the sheet.
    func resizableSheet() -> some View {
        presentationDetents([.medium, .large]).presentationDragIndicator(.visible)
    }

    /// Keeps the bar on top where the system would stack its buttons at the side. Next to a keyboard
    /// and the Live Activity of another app they do not fit there and would hide in a menu.
    @ViewBuilder
    func topBar() -> some View {
        if #available(iOS 27.1, *) { toolbarVerticalBehavior(.disabled) } else { self }
    }

    /// Form rows in a half-height sheet. Its glass lets the blue button of the page below through,
    /// and the rows of the system do too.
    func solidRows() -> some View {
        modifier(SolidRows())
    }
}

/// Leading button of every sheet.
struct CloseButton: View {
    let action: () -> Void

    var body: some View {
        if #available(iOS 26.0, *) {
            Button(role: .close, action: action)
        } else {
            Button(L10n.commonCancel, role: .cancel, action: action)
        }
    }
}

/// Trailing button of a sheet: the one thing it is for.
struct ConfirmButton: View {
    let title: String
    let systemImage: String
    let action: () -> Void

    var body: some View {
        if #available(iOS 26.0, *) {
            Button(title, systemImage: systemImage, role: .confirm, action: action)
        } else {
            Button(title, action: action).fontWeight(.semibold)
        }
    }
}

/// A plain text action that can be tapped in the full 44 points around it.
struct TextActionStyle: ButtonStyle {
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .multilineTextAlignment(.leading)
            .foregroundStyle(isEnabled ? Color.accentColor : Color.quietText)
            .frame(minHeight: 44)
            .contentShape(.rect)
            .opacity(configuration.isPressed ? 0.5 : 1)
    }
}

extension ButtonStyle where Self == TextActionStyle {
    static var textAction: TextActionStyle { TextActionStyle() }
}

private struct SolidRows: ViewModifier {
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    func body(content: Content) -> some View {
        // Without transparency the sheet itself is white, and only the rows of the system stand out.
        content.listRowBackground(reduceTransparency ? nil : Color(.secondarySystemGroupedBackground))
    }
}

/// A quiet sentence with one way out next to it, or below it when both do not fit on a line.
struct ActionLine: View {
    let text: String
    let action: String
    let perform: () -> Void

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                Text(text).foregroundStyle(Color.quietText).lineLimit(1)
                Button(action: perform) { Text(action) }
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(text).foregroundStyle(Color.quietText)
                Button(action: perform) { Text(action) }
            }
        }
        .font(.subheadline)
        .buttonStyle(.textAction)
    }
}

/// Glass cannot sample other glass, so neighbours share a container.
struct GlassGroup<Content: View>: View {
    var spacing: CGFloat?
    @ViewBuilder var content: Content

    var body: some View {
        if #available(iOS 26.0, *) {
            GlassEffectContainer(spacing: spacing) { content }
        } else {
            content
        }
    }
}

/// `.borderedProminent` all but disappears on a bar while it is disabled.
private struct LegacyProminentButtonStyle: ButtonStyle {
    let fill: Color
    @Environment(\.isEnabled) private var isEnabled
    @Environment(\.controlSize) private var controlSize

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .padding(.horizontal, controlSize == .large ? 20 : 12)
            .padding(.vertical, controlSize == .large ? 14 : 7)
            .foregroundStyle(isEnabled ? Color.white : Color.quietText)
            .background(isEnabled ? fill : Color(.secondarySystemFill), in: Capsule())
            .opacity(configuration.isPressed ? 0.7 : 1)
            .contentShape(.capsule)
    }
}

/// Neutral and as tall as a large prominent button. `.bordered` is too dark on a bar.
private struct LegacyQuietButtonStyle: ButtonStyle {
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .padding(.horizontal, 20)
            .padding(.vertical, 14)
            .background(Color(.secondarySystemFill), in: Capsule())
            .opacity(!isEnabled ? 0.4 : configuration.isPressed ? 0.6 : 1)
            .contentShape(.capsule)
    }
}

private struct LegacyFloatingButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .padding(.horizontal, 20)
            .padding(.vertical, 8)
            .floatingGlass(in: Capsule())
            .opacity(configuration.isPressed ? 0.6 : 1)
            .contentShape(.capsule)
    }
}

extension Text {
    /// The system placeholder grey is too light to read; this one passes AA.
    static func placeholder(_ text: String) -> Text { Text(text).foregroundStyle(Color.quietText) }
}

// MARK: - State marks

/// What a session, step or subagent is doing. Always a shape and a colour, and always next to a word
/// (visible or spoken), so colour never carries the state alone.
enum StateMarkKind {
    case needsYou, failed, done, working, finished, pending

    init(_ section: InboxSection) {
        switch section {
        case .needsYou: self = .needsYou
        case .failed: self = .failed
        case .done: self = .done
        case .working: self = .working
        case .earlier: self = .finished
        }
    }
}

struct StateMark: View {
    let kind: StateMarkKind
    @ScaledMetric(relativeTo: .body) private var side: CGFloat = 20

    var body: some View {
        Group {
            switch kind {
            case .needsYou:
                symbol("exclamationmark.circle.fill")
                    .symbolRenderingMode(.palette)
                    .foregroundStyle(Color.black.opacity(0.88), Color.stateNeedsYou)
            case .failed:
                symbol("xmark.square.fill")
                    .symbolRenderingMode(.palette)
                    .foregroundStyle(Color(.systemBackground), Color.stateFailed)
            case .done:
                Circle().fill(Color.stateDone).padding(side * 0.22)
            case .working:
                WorkingRing().padding(side * 0.14)
            case .finished:
                symbol("checkmark").fontWeight(.semibold).padding(side * 0.18)
                    .foregroundStyle(Color.quietText)
            case .pending:
                Circle().strokeBorder(.tertiary, lineWidth: side * 0.08).padding(side * 0.16)
            }
        }
        .frame(width: side, height: side)
        .accessibilityHidden(true)
    }

    private func symbol(_ name: String) -> some View {
        Image(systemName: name).resizable().scaledToFit()
    }
}

/// The open ring of a working session. It turns slowly, and stands still with Reduce Motion.
private struct WorkingRing: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var turned = false

    var body: some View {
        GeometryReader { geo in
            Circle()
                .trim(from: 0, to: 0.74)
                .stroke(Color.quietText, style: StrokeStyle(lineWidth: geo.size.width * 0.13, lineCap: .round))
        }
        // Only the turn repeats. A wider animation also catches a row that moves while the page
        // opens, and then the ring drifts away from its text for good.
        .animation(turned ? .linear(duration: 1.8).repeatForever(autoreverses: false) : nil) { ring in
            ring.rotationEffect(.degrees(turned ? 360 : 0))
        }
        .geometryGroup()
        .onAppear { turned = !reduceMotion }
        .onChange(of: reduceMotion) { _, reduce in turned = !reduce }
    }
}

// MARK: - Content blocks

/// A plain rounded group on the grouped background: no border, no tint, no glass.
struct Card<Content: View>: View {
    @ViewBuilder var content: Content

    static var radius: CGFloat {
        if #available(iOS 26.0, *) { 22 } else { 12 }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) { content }
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color(.secondarySystemGroupedBackground))
            .clipShape(.rect(cornerRadius: Self.radius))
    }
}

/// Section title over a card, in the same style as a list header.
struct CardTitle: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.subheadline.weight(.semibold))
            .foregroundStyle(Color.quietText)
            .padding(.horizontal)
            .accessibilityAddTraits(.isHeader)
    }
}

/// List header that keeps sentence case before iOS 26.
struct ListTitle: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text).font(.subheadline.weight(.semibold)).foregroundStyle(Color.quietText).textCase(nil)
    }
}

/// A symbol next to text, or above it at accessibility sizes.
struct SymbolRow<Content: View>: View {
    let symbol: String
    var color = Color.quietText
    @ViewBuilder var content: Content
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let layout = typeSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8))
            : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 12))
        layout {
            Image(systemName: symbol).foregroundStyle(color).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 4) { content }
        }
    }
}

/// Title on the left, value on the right; stacked when both do not fit on one line.
struct FactRow: View {
    let title: String
    let value: String

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .firstTextBaseline, spacing: 16) {
                Text(title)
                Spacer(minLength: 0)
                Text(value).foregroundStyle(Color.quietText).lineLimit(1)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                Text(value).foregroundStyle(Color.quietText)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// "+104" in green and "−9" in red, in aligned columns.
struct LineDelta: View {
    let added: Int
    let removed: Int
    /// Keeps the room for removed lines, so the numbers of several rows line up.
    var alignsColumns = false
    @ScaledMetric(relativeTo: .subheadline) private var removedColumn: CGFloat = 36

    var body: some View {
        HStack(spacing: 8) {
            if added > 0 {
                Text(verbatim: "+\(added)").foregroundStyle(Color.diffAdded)
            }
            if removed > 0 || alignsColumns {
                Text(verbatim: removed > 0 ? "\u{2212}\(removed)" : "")
                    .foregroundStyle(Color.stateFailed)
                    .frame(minWidth: alignsColumns ? removedColumn : nil, alignment: .trailing)
            }
        }
        .font(.subheadline)
        .monospacedDigit()
        .fixedSize()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(L10n.requestLinesChanged(added, removed))
    }
}

/// A command or raw input: the whole text, wrapped and selectable.
struct CodeBlock: View {
    let text: String

    var body: some View {
        Card {
            Text(text)
                .font(.callout.monospaced())
                .textSelection(.enabled)
                .padding(.horizontal, 16)
                .padding(.vertical, 14)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .contextMenu {
            Button(L10n.previewCopy, systemImage: "doc.on.doc") { UIPasteboard.general.string = text }
        }
    }
}

/// Diff lines with full-width fills. Long lines scroll sideways; at accessibility sizes, or when
/// `wraps` is set, they wrap instead. Nothing is ever cut.
struct DiffLines: View {
    let text: String
    var wraps = false
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var width: CGFloat = 0

    var body: some View {
        let wrapped = wraps || typeSize.isAccessibilitySize
        Group {
            if wrapped {
                lines(wrapped: true)
            } else {
                ScrollView(.horizontal) {
                    lines(wrapped: false).frame(minWidth: width, alignment: .leading)
                }
                .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
    }

    private func lines(wrapped: Bool) -> some View {
        let rows = text.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        let needsGap = rows.contains { row in
            guard let sign = row.first, sign == "+" || sign == "-" else { return false }
            return row.dropFirst().first.map { !$0.isWhitespace && $0 != sign } ?? false
        }
        return VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(rows.enumerated()), id: \.offset) { index, row in
                // Only a "---" and "+++" pair is a file header; "--- x" alone is a removed "-- x".
                let isHeader = (row.hasPrefix("--- ") && index + 1 < rows.count && rows[index + 1].hasPrefix("+++ "))
                    || (row.hasPrefix("+++ ") && index > 0 && rows[index - 1].hasPrefix("--- "))
                let isAdded = row.hasPrefix("+") && !isHeader
                let isRemoved = row.hasPrefix("-") && !isHeader
                let isCode = isAdded || isRemoved || row.hasPrefix(" ")
                Text(verbatim: row.isEmpty ? " " : needsGap && isCode ? "\(row.prefix(1)) \(row.dropFirst())" : row)
                    .foregroundStyle(row.hasPrefix("@@") ? Color.quietText : .primary)
                    .fixedSize(horizontal: !wrapped, vertical: true)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 3)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(isAdded ? Color.diffAddedFill : isRemoved ? Color.diffRemovedFill : .clear)
            }
        }
        .font(.footnote.monospaced())
        .textSelection(.enabled)
    }
}

// MARK: - Actions

/// Press and hold to allow something risky. Letting go early, VoiceOver, Voice Control and Switch
/// Control all open a confirmation instead, so holding is never the only way.
struct HoldToAllowButton: View {
    let detail: String
    let allow: () -> Void

    private static let holdSeconds = 0.85
    @State private var holding = false
    @State private var confirming = false
    @State private var allowed = false

    var body: some View {
        Text(L10n.requestHoldToAllow)
            .fontWeight(.semibold)
            .multilineTextAlignment(.center)
            .foregroundStyle(.white)
            .padding(.horizontal, 12)
            .padding(.vertical, 12)
            .frame(maxWidth: .infinity, minHeight: 50)
            .background(alignment: .leading) {
                Rectangle().fill(.white.opacity(0.3))
                    .scaleEffect(x: holding ? 1 : 0, anchor: .leading)
            }
            .clipShape(.capsule)
            .floatingGlass(in: .capsule, tint: .actionFill, interactive: true)
            .contentShape(.capsule)
            .onLongPressGesture(minimumDuration: Self.holdSeconds, maximumDistance: 44) {
                allowed = true
                allow()
            } onPressingChanged: { down in
                withAnimation(down ? .linear(duration: Self.holdSeconds) : .easeOut(duration: 0.2)) {
                    holding = down
                }
                if down {
                    allowed = false
                    HerdallHaptics.tick()
                } else if !allowed {
                    confirming = true
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(L10n.actionAllow)
            .accessibilityHint(L10n.requestHoldHint)
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { confirming = true }
            .alert(L10n.requestConfirmTitle, isPresented: $confirming) {
                Button(L10n.actionAllow, role: .destructive, action: allow)
                Button(L10n.commonCancel, role: .cancel) {}
            } message: {
                Text(detail)
            }
    }
}

/// The text box at the bottom of a session, with on-device dictation while it is empty.
struct MessageBar: View {
    let prompt: String
    @Binding var text: String
    var canSendEmpty = false
    var isBusy = false
    let send: () -> Void

    @Environment(\.dynamicTypeSize) private var typeSize
    @StateObject private var voice = IosVoiceDictator()

    private var isEmpty: Bool {
        text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if let problem = voice.errorMessage {
                Text(problem).font(.footnote).foregroundStyle(Color.quietText).padding(.horizontal, 16)
            }
            GlassGroup(spacing: 4) {
                HStack(alignment: .bottom, spacing: 8) {
                    HStack(alignment: .bottom, spacing: 0) {
                        TextField(prompt, text: $text, prompt: .placeholder(prompt), axis: .vertical)
                            // A second line at once, or large text cuts the prompt after its first word.
                            .lineLimit((typeSize.isAccessibilitySize ? 2 : 1)...6)
                            .padding(.leading, 18)
                            .padding(.vertical, 13)
                        if isEmpty || voice.isListening {
                            DictationButton(voice: voice, text: $text)
                        } else {
                            Color.clear.frame(width: 18, height: 1)
                        }
                    }
                    .frame(minHeight: 48)
                    .floatingGlass(in: .rect(cornerRadius: 24), interactive: true)

                    Button {
                        voice.stop()
                        send()
                    } label: {
                        Image(systemName: "arrow.up")
                            .fontWeight(.semibold)
                            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                            .frame(width: 24, height: 34)
                    }
                    .buttonBorderShape(.circle)
                    .primaryActionStyle()
                    .disabled(isBusy || (isEmpty && !canSendEmpty))
                    .accessibilityLabel(L10n.requestSend)
                }
            }
        }
        .onDisappear { voice.stop() }
    }
}

/// Dictates into `text` on the device; nothing is sent to a speech service.
struct DictationButton: View {
    @ObservedObject var voice: IosVoiceDictator
    @Binding var text: String

    var body: some View {
        Button {
            HerdallHaptics.tick()
            voice.toggle(currentText: text) { text = $0 }
        } label: {
            Image(systemName: voice.isListening ? "waveform" : "mic")
                .foregroundStyle(voice.isListening ? Color.stateFailed : Color.quietText)
                .dynamicTypeSize(...DynamicTypeSize.accessibility1)
                .frame(width: 48, height: 48)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(voice.isListening ? L10n.detailStopDictating : L10n.detailDictate)
    }
}

/// Short confirmation that floats above the bottom bar. Never the only copy of a problem.
struct Toast: View {
    let message: String
    var symbol = "checkmark"

    var body: some View {
        Label(message, systemImage: symbol)
            .font(.subheadline.weight(.medium))
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
            .floatingGlass(in: .rect(cornerRadius: 22))
            .padding(.horizontal)
            .accessibilityElement(children: .combine)
    }
}

/// A problem in plain text, with the way out next to it.
struct ProblemLine: View {
    let message: String
    var retry: (() -> Void)?
    var dismiss: (() -> Void)?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Label {
                Text(message).fixedSize(horizontal: false, vertical: true)
            } icon: {
                Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(Color.stateFailed)
            }
            .font(.subheadline)
            HStack(spacing: 20) {
                if let retry {
                    Button(L10n.commonRetry, action: retry).fontWeight(.semibold)
                }
                if let dismiss {
                    Button(L10n.commonDismiss, action: dismiss)
                }
            }
            .font(.subheadline)
            .buttonStyle(.textAction)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}
