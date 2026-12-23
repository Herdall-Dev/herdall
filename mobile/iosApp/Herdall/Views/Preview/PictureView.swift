import HerdallShared
import ImageIO
import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// An image file of a session, ready to draw.
struct Picture {
    let image: UIImage
    /// As in the file, turned the way it is shown.
    let pixels: CGSize
    private let file: Data
    private let mediaType: String

    var dimensions: String { "\(Int(pixels.width))\u{00A0}\u{00D7}\u{00A0}\(Int(pixels.height))" }

    func copy() {
        UIPasteboard.general.setData(file, forPasteboardType: (UTType(mimeType: mediaType) ?? .image).identifier)
    }

    /// The most that is ever held decoded, about a square as wide as a large screen is high. A long page
    /// keeps enough width to be read.
    private static let maxPixels: Double = 7_000_000
    private static let maxSide: Double = 8192

    /// Only the size that is needed is decoded, and never on the main thread. Nil when it is damaged.
    static func decode(_ source: PreviewImage) async -> Picture? {
        let file = source.toNSData() as Data
        let mediaType = source.mediaType
        let width = Double(source.width), height = Double(source.height)
        return await Task.detached(priority: .userInitiated) {
            let scale = min(1, (maxPixels / (width * height)).squareRoot(), maxSide / max(width, height))
            let options: [CFString: Any] = [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceShouldCacheImmediately: true,
                kCGImageSourceThumbnailMaxPixelSize: Int((max(width, height) * scale).rounded(.up)),
            ]
            // ImageIO draws a PNG that is only half written as an empty area, without an error.
            guard mediaType != "image/png" || file.range(of: Data("IEND".utf8), options: .backwards) != nil,
                  let data = CGImageSourceCreateWithData(file as CFData, [kCGImageSourceShouldCache: false] as CFDictionary),
                  let decoded = CGImageSourceCreateThumbnailAtIndex(data, 0, options as CFDictionary)
            else { return nil }
            // A photo can be stored lying on its side.
            let isTurned = width != height && (width > height) != (decoded.width > decoded.height)
            return Picture(
                image: UIImage(cgImage: decoded),
                pixels: isTurned ? CGSize(width: height, height: width) : CGSize(width: width, height: height),
                file: file, mediaType: mediaType
            )
        }.value
    }
}

/// The whole picture at first; pinch or double tap to look closer. It runs below the bars.
struct PictureView: View {
    let picture: Picture
    let name: String

    var body: some View {
        GeometryReader { space in
            ZoomingPicture(
                picture: picture,
                label: L10n.previewPicture(name, Int(picture.pixels.width), Int(picture.pixels.height)),
                bars: UIEdgeInsets(
                    top: space.safeAreaInsets.top, left: space.safeAreaInsets.leading,
                    bottom: space.safeAreaInsets.bottom, right: space.safeAreaInsets.trailing
                )
            )
            .ignoresSafeArea()
        }
    }
}

private struct ZoomingPicture: UIViewRepresentable {
    let picture: Picture
    let label: String
    let bars: UIEdgeInsets

    func makeUIView(context: Context) -> PictureScrollView { PictureScrollView() }

    func updateUIView(_ view: PictureScrollView, context: Context) {
        view.show(picture, label: label, bars: bars)
    }
}

private final class PictureScrollView: UIScrollView, UIScrollViewDelegate {
    private let canvas = PictureCanvas()
    private var pixels = CGSize.zero
    private var bars = UIEdgeInsets.zero
    private var fittedFor = CGSize.zero

    override init(frame: CGRect) {
        super.init(frame: frame)
        delegate = self
        contentInsetAdjustmentBehavior = .never
        showsVerticalScrollIndicator = false
        showsHorizontalScrollIndicator = false
        minimumZoomScale = 1
        addSubview(canvas)
        canvas.onToggle = { [weak self] in self?.toggleZoom(at: nil) }
        let tap = UITapGestureRecognizer(target: self, action: #selector(doubleTapped))
        tap.numberOfTapsRequired = 2
        addGestureRecognizer(tap)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    func show(_ picture: Picture, label: String, bars: UIEdgeInsets) {
        canvas.accessibilityLabel = label
        if canvas.image !== picture.image {
            canvas.image = picture.image
            pixels = picture.pixels
            fittedFor = .zero
        }
        if self.bars != bars {
            self.bars = bars
            // The title can slide away while the picture is moved. Fitting it again then would make it jump.
            if zoomScale == 1, !isTracking, !isDecelerating { fittedFor = .zero } else { center() }
        }
        setNeedsLayout()
    }

    private var room: CGSize { bounds.inset(by: bars).size }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.size != fittedFor, room.width > 0, room.height > 0, pixels.width > 0 else { return }
        fittedFor = bounds.size
        let zoom = zoomScale
        zoomScale = 1
        // A small icon is not blown up; a closer look is a pinch away.
        let scale = min(1, room.width / pixels.width, room.height / pixels.height)
        canvas.frame = CGRect(x: 0, y: 0, width: max(1, pixels.width * scale), height: max(1, pixels.height * scale))
        contentSize = canvas.frame.size
        maximumZoomScale = max(4, fillScale * 1.5, 1 / scale)
        zoomScale = min(zoom, maximumZoomScale)
        center()
        if zoomScale == 1 { contentOffset = CGPoint(x: -contentInset.left, y: -contentInset.top) }
    }

    /// Fills the screen in the direction where the fitted picture leaves room.
    private var fillScale: CGFloat {
        let size = canvas.bounds.size
        return max(room.width / size.width, room.height / size.height)
    }

    /// The bars and whatever is left over stay free around the picture.
    private func center() {
        let size = canvas.frame.size
        let x = max(0, (room.width - size.width) / 2), y = max(0, (room.height - size.height) / 2)
        contentInset = UIEdgeInsets(top: bars.top + y, left: bars.left + x, bottom: bars.bottom + y, right: bars.right + x)
    }

    func viewForZooming(in scrollView: UIScrollView) -> UIView? { canvas }

    func scrollViewDidZoom(_ scrollView: UIScrollView) { center() }

    @objc private func doubleTapped(_ tap: UITapGestureRecognizer) { toggleZoom(at: tap.location(in: canvas)) }

    private func toggleZoom(at point: CGPoint?) {
        let animated = !UIAccessibility.isReduceMotionEnabled
        guard zoomScale < 1.01 else { return setZoomScale(1, animated: animated) }
        let scale = min(maximumZoomScale, max(2.5, fillScale))
        let point = point ?? CGPoint(x: canvas.bounds.midX, y: canvas.bounds.midY)
        let size = CGSize(width: room.width / scale, height: room.height / scale)
        zoom(to: CGRect(x: point.x - size.width / 2, y: point.y - size.height / 2, width: size.width, height: size.height),
             animated: animated)
    }
}

/// What VoiceOver reads and zooms.
private final class PictureCanvas: UIImageView {
    var onToggle: () -> Void = {}

    init() {
        super.init(frame: .zero)
        isAccessibilityElement = true
        accessibilityTraits = .image
        // Behind see-through parts: dark and light drawings both stand out from it.
        backgroundColor = .systemGray
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override func accessibilityActivate() -> Bool {
        onToggle()
        return true
    }
}
