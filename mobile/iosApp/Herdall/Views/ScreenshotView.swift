import HerdallShared
import SwiftUI

/// A picture for an agent: circle what matters, say a word about it and send it. Full screen, so
/// drawing never drags a sheet away.
struct ScreenshotView: View {
    let draft: ScreenshotDraft
    let close: () -> Void

    /// What the computer calls a picture without a session.
    private static let general = "shared-inbox"
    private static let maxCaption = 500

    @Environment(HerdallAppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var image: UIImage?
    @State private var isBroken = false
    @State private var target: String?
    @State private var caption = ""
    @State private var strokes: [NormalizedRedStroke] = []
    @State private var confirmsDiscard = false

    private var isTouched: Bool {
        !strokes.isEmpty || caption.trimmingCharacters(in: .whitespacesAndNewlines) != draft.caption
    }

    var body: some View {
        NavigationStack {
            Group {
                if let image {
                    AnnotatedPicture(image: image, strokes: $strokes).padding(.horizontal)
                } else if isBroken {
                    ContentUnavailableView(L10n.screenshotBroken, systemImage: "photo")
                } else {
                    ProgressView().accessibilityLabel(L10n.detailLoading)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .topBar { header }
            .floatingBar { bar }
            .background(Color(.systemGroupedBackground))
            .navigationTitle(L10n.menuScreenshot)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { tools }
        }
        .onAppear {
            guard target == nil else { return }
            let sessions = model.missionState.orderedSessions
            target = sessions.first { $0.sessionKey == draft.sessionKey }?.sessionKey ?? Self.general
            caption = String(draft.caption.prefix(Self.maxCaption))
        }
        .task {
            let data = draft.data
            image = await Task.detached(priority: .userInitiated) { UIImage(data: data) }.value
            isBroken = image == nil
        }
        .onChange(of: caption) { _, text in
            if text.count > Self.maxCaption { caption = String(text.prefix(Self.maxCaption)) }
        }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 8) {
                // The menu says it to VoiceOver; at accessibility sizes the name needs the room.
                if !typeSize.isAccessibilitySize { Text(L10n.screenshotFor).accessibilityHidden(true) }
                Menu {
                    Picker(L10n.screenshotFor, selection: $target) {
                        ForEach(model.missionState.orderedSessions, id: \.sessionKey) { session in
                            Text(session.displayTitle).tag(Optional(session.sessionKey))
                        }
                        Text(L10n.screenshotGeneral).tag(Optional(Self.general))
                    }
                } label: {
                    HStack(spacing: 4) {
                        Text(targetName)
                            .lineLimit(typeSize.isAccessibilitySize ? 2 : 1)
                            .multilineTextAlignment(.leading)
                        Image(systemName: "chevron.up.chevron.down").imageScale(.small)
                    }
                    .frame(minHeight: 44)
                    .contentShape(.rect)
                }
                .accessibilityLabel(L10n.screenshotFor)
                .accessibilityValue(targetName)
                Spacer(minLength: 0)
            }
            Text(hint)
                .font(.footnote)
                .foregroundStyle(Color.quietText)
                .fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 20)
        .padding(.bottom, 12)
    }

    private var targetName: String {
        model.missionState.orderedSessions.first { $0.sessionKey == target }?.displayTitle ?? L10n.screenshotGeneral
    }

    private var hint: String {
        strokes.isEmpty ? L10n.screenshotHint : NormalizedRedStroke.countText(strokes)
    }

    private var bar: some View {
        MessageBar(
            prompt: L10n.screenshotCaption, text: $caption, canSendEmpty: image != nil,
            isBusy: model.inboxBusy || image == nil, send: send
        )
        .padding(.horizontal)
        .padding(.vertical, 8)
        .frame(maxWidth: 680)
        .frame(maxWidth: .infinity)
    }

    @ToolbarContentBuilder
    private var tools: some ToolbarContent {
        ToolbarItem(placement: .cancellationAction) {
            CloseButton { isTouched ? (confirmsDiscard = true) : close() }
                .confirmationDialog(
                    L10n.screenshotDiscardTitle, isPresented: $confirmsDiscard, titleVisibility: .visible
                ) {
                    Button(L10n.commonDiscard, role: .destructive, action: close)
                    Button(L10n.commonCancel, role: .cancel) {}
                }
        }
        ToolbarItemGroup(placement: .topBarTrailing) {
            Button(L10n.screenshotUndo, systemImage: "arrow.uturn.backward") {
                HerdallHaptics.tick()
                strokes.removeLast()
            }
            .disabled(strokes.isEmpty)
            Button(L10n.screenshotClear, systemImage: "trash") {
                HerdallHaptics.tick()
                strokes.removeAll()
            }
            .disabled(strokes.isEmpty)
        }
    }

    private func send() {
        HerdallHaptics.confirm()
        let text = caption.trimmingCharacters(in: .whitespacesAndNewlines)
        model.uploadInboxImageData(
            draft.data, sessionKey: target ?? Self.general, caption: text.isEmpty ? nil : text, strokes: strokes
        )
        close()
    }
}

private extension NormalizedRedStroke {
    static func countText(_ strokes: [Self]) -> String {
        strokes.count == 1 ? L10n.screenshotLineOne : L10n.screenshotLines(strokes.count)
    }
}

/// The picture at the size that fits, with red lines drawn on top. Points are stored as fractions of
/// the picture, so the same lines land in the same place on the full-size upload.
private struct AnnotatedPicture: View {
    let image: UIImage
    @Binding var strokes: [NormalizedRedStroke]

    private static let maxStrokes = 100
    private static let maxPoints = 2_000
    private static let pen = Color(red: 1.0, green: 0.231, blue: 0.188)
    private static let halo = Color.black.opacity(0.47)

    @State private var current: [CGPoint] = []

    var body: some View {
        Image(uiImage: image)
            .resizable()
            .scaledToFit()
            .overlay {
                GeometryReader { geo in
                    Canvas { context, size in
                        for stroke in strokes { draw(stroke.points, in: size, context) }
                        draw(current, in: size, context)
                    }
                    .contentShape(.rect)
                    .gesture(pen(in: geo.size))
                }
            }
            .clipShape(.rect(cornerRadius: 12))
            .accessibilityElement(children: .ignore)
            .accessibilityAddTraits(.isImage)
            .accessibilityLabel(L10n.screenshotPicture)
            .accessibilityValue(strokes.isEmpty ? "" : NormalizedRedStroke.countText(strokes))
    }

    private func pen(in size: CGSize) -> some Gesture {
        DragGesture(minimumDistance: 0, coordinateSpace: .local)
            .onChanged { value in
                guard strokes.count < Self.maxStrokes, current.count < Self.maxPoints else { return }
                let point = fraction(value.location, of: size)
                if let last = current.last, hypot(point.x - last.x, point.y - last.y) <= 0.0025 { return }
                current.append(point)
            }
            .onEnded { value in
                defer { current = [] }
                guard strokes.count < Self.maxStrokes else { return }
                strokes.append(NormalizedRedStroke(
                    points: current.isEmpty ? [fraction(value.location, of: size)] : current
                ))
            }
    }

    private func fraction(_ point: CGPoint, of size: CGSize) -> CGPoint {
        CGPoint(
            x: min(max(point.x / max(1, size.width), 0), 1),
            y: min(max(point.y / max(1, size.height), 0), 1)
        )
    }

    private func draw(_ points: [CGPoint], in size: CGSize, _ context: GraphicsContext) {
        guard let first = points.first else { return }
        let width = min(max(max(size.width, size.height) * 0.0065, 3), 10)
        func place(_ point: CGPoint) -> CGPoint { CGPoint(x: point.x * size.width, y: point.y * size.height) }
        if points.count == 1 {
            for (radius, color) in [(width * 0.85, Self.halo), (width * 0.6, Self.pen)] {
                let dot = CGRect(origin: place(first), size: .zero).insetBy(dx: -radius, dy: -radius)
                context.fill(Path(ellipseIn: dot), with: .color(color))
            }
            return
        }
        var path = Path()
        path.addLines(points.map(place))
        for (lineWidth, color) in [(width * 1.45, Self.halo), (width, Self.pen)] {
            context.stroke(
                path, with: .color(color), style: StrokeStyle(lineWidth: lineWidth, lineCap: .round, lineJoin: .round)
            )
        }
    }
}
