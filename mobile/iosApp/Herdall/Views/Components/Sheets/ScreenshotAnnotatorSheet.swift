import HerdallShared
import SwiftUI
import UIKit

/// Full-screen AirDrop-to-Agent screenshot reviewer & optional red-pen annotator.
/// Uses `.fullScreenCover` so freeform finger markup never conflicts with sheet swipe-to-dismiss.
struct AirDropScreenshotAnnotatorSheet: View {
    let draftId: UUID
    let rawData: Data
    let availableSessions: [SessionSnapshot]
    let preferredSessionKey: String?
    let initialCaption: String
    let isBusy: Bool
    let palette: HerdallPalette
    let onCancel: () -> Void
    let onSend: (_ sessionKey: String, _ strokes: [NormalizedRedStroke], _ caption: String?) -> Void

    @State private var previewImage: UIImage? = nil
    @State private var previewLoaded: Bool = false
    @State private var selectedSessionKey: String
    @State private var caption: String
    @State private var strokes: [NormalizedRedStroke] = []
    @State private var activePoints: [CGPoint] = []
    @StateObject private var voice = IosVoiceDictator()

    private let redPenColor = Color(red: 1.0, green: 0.231, blue: 0.188)
    private let redHaloColor = Color.black.opacity(0.47)

    init(
        draftId: UUID,
        rawData: Data,
        availableSessions: [SessionSnapshot],
        preferredSessionKey: String?,
        initialCaption: String,
        isBusy: Bool,
        palette: HerdallPalette,
        onCancel: @escaping () -> Void,
        onSend: @escaping (_ sessionKey: String, _ strokes: [NormalizedRedStroke], _ caption: String?) -> Void
    ) {
        self.draftId = draftId
        self.rawData = rawData
        self.availableSessions = availableSessions
        self.preferredSessionKey = preferredSessionKey
        self.initialCaption = initialCaption
        self.isBusy = isBusy
        self.palette = palette
        self.onCancel = onCancel
        self.onSend = onSend

        let initialKey: String = {
            if let preferred = preferredSessionKey,
               availableSessions.contains(where: { $0.sessionKey == preferred })
            {
                return preferred
            }
            return availableSessions.first?.sessionKey ?? "shared-inbox"
        }()
        _selectedSessionKey = State(initialValue: initialKey)
        _caption = State(initialValue: String(initialCaption.prefix(500)))
    }

    private var targetLabel: String {
        availableSessions.first(where: { $0.sessionKey == selectedSessionKey })?.projectName ?? "Mac Inbox"
    }

    var body: some View {
        VStack(spacing: 0) {
            // Top Instrument Bar
            HStack(spacing: 8) {
                Button {
                    voice.stop()
                    onCancel()
                } label: {
                    Text("Cancel")
                        .herdallText(.subheadline, weight: .medium)
                        .foregroundStyle(palette.textSecondary)
                        .frame(minWidth: 56, minHeight: 44, alignment: .leading)
                }

                Spacer()

                HStack(spacing: 5) {
                    Image(systemName: "lock.fill")
                        .herdallText(.caption, weight: .semibold)
                        .foregroundStyle(palette.running)
                    Text(L10n.screenshotSendTitle)
                        .herdallText(.label, weight: .bold)
                        .tracking(0.7)
                        .foregroundStyle(palette.textPrimary)
                }

                Spacer()

                HStack(spacing: 4) {
                    Button {
                        HerdallHaptics.tick()
                        if !strokes.isEmpty {
                            strokes.removeLast()
                        }
                    } label: {
                        Image(systemName: "arrow.uturn.backward")
                            // fixed-size glyph: a toolbar icon centred in a fixed 44 pt square button.
                            .font(.system(size: 16, weight: .semibold))
                            .foregroundStyle(strokes.isEmpty ? palette.textMuted.opacity(0.35) : palette.textPrimary)
                            .frame(width: 44, height: 44)
                    }
                    .disabled(strokes.isEmpty)
                    .accessibilityLabel("Undo red stroke")

                    Button {
                        HerdallHaptics.tick()
                        strokes.removeAll()
                        activePoints.removeAll()
                    } label: {
                        Image(systemName: "trash")
                            // fixed-size glyph: a toolbar icon centred in a fixed 44 pt square button.
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundStyle(strokes.isEmpty ? palette.textMuted.opacity(0.35) : palette.error)
                            .frame(width: 44, height: 44)
                    }
                    .disabled(strokes.isEmpty)
                    .accessibilityLabel("Clear red markup")
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 6)
            .background(palette.canvas)
            .overlay(alignment: .bottom) {
                Rectangle().fill(palette.hairline).frame(height: 1)
            }

            // Interactive Red-Pen Screenshot Canvas
            ZStack {
                palette.inset
                if let uiImage = previewImage, uiImage.size.width > 0, uiImage.size.height > 0 {
                    let imgAspect = uiImage.size.width / uiImage.size.height
                    GeometryReader { outer in
                        let maxW = max(1, outer.size.width - 32)
                        let maxH = max(1, outer.size.height - 24)
                        let fitSize: CGSize = {
                            if maxW / maxH > imgAspect {
                                return CGSize(width: maxH * imgAspect, height: maxH)
                            } else {
                                return CGSize(width: maxW, height: maxW / imgAspect)
                            }
                        }()
                        ZStack {
                            Image(uiImage: uiImage)
                                .resizable()
                                .frame(width: fitSize.width, height: fitSize.height)

                            Canvas { context, size in
                                let strokeWidth = min(max(max(size.width, size.height) * 0.0065, 3.0), 10.0)
                                let haloStyle = StrokeStyle(lineWidth: strokeWidth * 1.45, lineCap: .round, lineJoin: .round)
                                let redStyle = StrokeStyle(lineWidth: strokeWidth, lineCap: .round, lineJoin: .round)

                                func drawNormalized(_ pts: [CGPoint]) {
                                    guard !pts.isEmpty else { return }
                                    if pts.count == 1 {
                                        let cx = pts[0].x * size.width
                                        let cy = pts[0].y * size.height
                                        let haloR = strokeWidth * 0.85
                                        let redR = strokeWidth * 0.60
                                        context.fill(
                                            Path(ellipseIn: CGRect(x: cx - haloR, y: cy - haloR, width: haloR * 2, height: haloR * 2)),
                                            with: .color(redHaloColor)
                                        )
                                        context.fill(
                                            Path(ellipseIn: CGRect(x: cx - redR, y: cy - redR, width: redR * 2, height: redR * 2)),
                                            with: .color(redPenColor)
                                        )
                                    } else {
                                        var path = Path()
                                        for (i, pt) in pts.enumerated() {
                                            let p = CGPoint(x: pt.x * size.width, y: pt.y * size.height)
                                            if i == 0 {
                                                path.move(to: p)
                                            } else {
                                                path.addLine(to: p)
                                            }
                                        }
                                        context.stroke(path, with: .color(redHaloColor), style: haloStyle)
                                        context.stroke(path, with: .color(redPenColor), style: redStyle)
                                    }
                                }

                                for stroke in strokes {
                                    drawNormalized(stroke.points)
                                }
                                if !activePoints.isEmpty {
                                    drawNormalized(activePoints)
                                }
                            }
                            .frame(width: fitSize.width, height: fitSize.height)
                            .contentShape(Rectangle())
                            .gesture(
                                DragGesture(minimumDistance: 0, coordinateSpace: .local)
                                    .onChanged { value in
                                        guard strokes.count < 100, activePoints.count < 2_000 else { return }
                                        let nx = min(max(value.location.x / max(1, fitSize.width), 0), 1)
                                        let ny = min(max(value.location.y / max(1, fitSize.height), 0), 1)
                                        let pt = CGPoint(x: nx, y: ny)
                                        if let last = activePoints.last {
                                            if hypot(pt.x - last.x, pt.y - last.y) > 0.0025 {
                                                activePoints.append(pt)
                                            }
                                        } else {
                                            activePoints = [pt]
                                        }
                                    }
                                    .onEnded { value in
                                        guard strokes.count < 100 else {
                                            activePoints.removeAll()
                                            return
                                        }
                                        if activePoints.isEmpty {
                                            let nx = min(max(value.location.x / max(1, fitSize.width), 0), 1)
                                            let ny = min(max(value.location.y / max(1, fitSize.height), 0), 1)
                                            activePoints = [CGPoint(x: nx, y: ny)]
                                        }
                                        strokes.append(NormalizedRedStroke(points: activePoints))
                                        activePoints.removeAll()
                                    }
                            )
                        }
                        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 12, style: .continuous)
                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                        )
                        .position(x: outer.size.width / 2, y: outer.size.height / 2)
                    }
                } else if !previewLoaded {
                    ProgressView()
                        .tint(palette.antigravity)
                } else {
                    Text("Could not load screenshot preview")
                        .herdallText(.bodySmall)
                        .foregroundStyle(palette.textMuted)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)

            // Red-Pen Status Strip
            HStack(spacing: 8) {
                Circle()
                    .fill(redPenColor)
                    .frame(width: 9, height: 9)
                Text(
                    strokes.isEmpty
                        ? "Red pen ready · Drag on screenshot to highlight an issue (optional)"
                        : "\(strokes.count) red-pen stroke\(strokes.count == 1 ? "" : "s") added"
                )
                .herdallText(.label)
                .foregroundStyle(palette.textSecondary)
                .lineLimit(2)
                Spacer()
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            .background(palette.surface)
            .overlay(alignment: .bottom) {
                Rectangle().fill(palette.hairline).frame(height: 1)
            }

            // Bottom Control Deck: Target Session + Voice Caption + Send CTA
            VStack(alignment: .leading, spacing: 10) {
                if !availableSessions.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        Text("TARGET SESSION")
                            .herdallText(.caption, weight: .bold)
                            .tracking(0.6)
                            .foregroundStyle(palette.textMuted)

                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 6) {
                                ForEach(availableSessions, id: \.sessionKey) { sess in
                                    let selected = selectedSessionKey == sess.sessionKey
                                    let accent = palette.sessionAccent(sess)
                                    Button {
                                        HerdallHaptics.tick()
                                        selectedSessionKey = sess.sessionKey
                                    } label: {
                                        HStack(spacing: 6) {
                                            Circle()
                                                .fill(accent)
                                                .frame(width: 7, height: 7)
                                            Text("\(sess.projectName) · \(sess.agent.displayName)")
                                                .herdallText(.bodySmall, weight: selected ? .semibold : .medium)
                                                .foregroundStyle(selected ? accent : palette.textSecondary)
                                                .lineLimit(1)
                                        }
                                        .padding(.horizontal, 10)
                                        .frame(minHeight: 36)
                                        .background(
                                            selected ? accent.opacity(palette.pillTintOpacity) : palette.surface,
                                            in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                                        )
                                        .overlay(
                                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                                .strokeBorder(selected ? accent.opacity(0.55) : palette.hairlineStrong, lineWidth: 1)
                                        )
                                    }
                                    .buttonStyle(.plain)
                                }

                                let generalSelected = selectedSessionKey == "shared-inbox"
                                Button {
                                    HerdallHaptics.tick()
                                    selectedSessionKey = "shared-inbox"
                                } label: {
                                    Text("Mac Inbox (general)")
                                        .herdallText(.bodySmall, weight: generalSelected ? .semibold : .medium)
                                        .foregroundStyle(generalSelected ? palette.antigravity : palette.textSecondary)
                                        .padding(.horizontal, 10)
                                        .frame(minHeight: 36)
                                        .background(
                                            generalSelected ? palette.antigravity.opacity(palette.pillTintOpacity) : palette.surface,
                                            in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                                        )
                                        .overlay(
                                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                                .strokeBorder(
                                                    generalSelected ? palette.antigravity.opacity(0.55) : palette.hairlineStrong,
                                                    lineWidth: 1
                                                )
                                        )
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                }

                HStack(spacing: 8) {
                    TextField("Voice or text note for agent (optional)…", text: $caption)
                        .herdallText(.bodySmall)
                        .padding(.horizontal, 10)
                        .frame(minHeight: 44)
                        .background(palette.surface, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .strokeBorder(palette.hairlineStrong, lineWidth: 1)
                        )
                        .onChange(of: caption) { _, next in
                            if next.count > 500 {
                                caption = String(next.prefix(500))
                            }
                        }

                    VoiceDictationButton(voice: voice, currentText: caption, palette: palette) { transcript in
                        caption = String(transcript.prefix(500))
                    }
                }

                if let voiceErr = voice.errorMessage {
                    Text(voiceErr)
                        .herdallText(.label)
                        .foregroundStyle(palette.waiting)
                        .fixedSize(horizontal: false, vertical: true)
                }

                Button {
                    voice.stop()
                    HerdallHaptics.confirm()
                    let cleanCaption = caption.trimmingCharacters(in: .whitespacesAndNewlines)
                    onSend(selectedSessionKey, strokes, cleanCaption.isEmpty ? nil : cleanCaption)
                } label: {
                    HStack(spacing: 8) {
                        if isBusy {
                            ProgressView()
                                .tint(.white)
                                .scaleEffect(0.85)
                        } else {
                            Image(systemName: "paperplane.fill")
                                .herdallText(.body, weight: .semibold)
                        }
                        Text(isBusy ? "Sending screenshot…" : "Send to \(targetLabel)")
                            .herdallText(.body, weight: .semibold)
                            .multilineTextAlignment(.center)
                    }
                    .foregroundStyle(.white)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 10)
                    .frame(maxWidth: .infinity)
                    .frame(minHeight: 48)
                    .background(palette.antigravity, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
                }
                .disabled(isBusy || previewImage == nil)
                .buttonStyle(InstrumentPressStyle())
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
            .background(palette.canvas)
        }
        .background(palette.canvas.ignoresSafeArea())
        .task(id: draftId) {
            let data = rawData
            let decoded = await Task.detached(priority: .userInitiated) {
                UIImage(data: data)
            }.value
            previewImage = decoded
            previewLoaded = true
        }
        .onDisappear { voice.stop() }
    }
}

