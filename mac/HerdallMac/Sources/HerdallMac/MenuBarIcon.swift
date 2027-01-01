import AppKit

/// The Herdall dog as a template image, so the menu bar colours it.
/// Same outlines as scripts/app-icon/icon.svg, without the body and with holes for the blaze and the eyes.
enum HerdallMenuBarIcon {
    private static let idleIcon: NSImage = render(active: false)
    private static let activeIcon: NSImage = render(active: true)

    static func image(active: Bool) -> NSImage {
        active ? activeIcon : idleIcon
    }

    private static func render(active: Bool) -> NSImage {
        let img = NSImage(size: NSSize(width: 18, height: 18), flipped: true) { rect in
            guard let ctx = NSGraphicsContext.current?.cgContext else { return false }
            // The head is drawn upright on a 1024 canvas, then tilted and fitted into 17 of the 18 points.
            let scale = rect.width / 18 * 0.02177
            ctx.translateBy(x: rect.width / 2, y: rect.height / 2)
            ctx.scaleBy(x: scale, y: scale)
            ctx.translateBy(x: 13.7, y: 0.2)
            ctx.rotate(by: -9 * .pi / 180)
            ctx.translateBy(x: -540, y: -520)

            ctx.setAlpha(active ? 1.0 : 0.88)
            // The layer keeps the cleared holes inside the icon.
            ctx.beginTransparencyLayer(auxiliaryInfo: nil)
            ctx.setFillColor(NSColor.black.cgColor)
            ctx.setStrokeColor(NSColor.black.cgColor)
            ctx.setLineJoin(.round)
            fillAndStroke(Self.head, width: 48, in: ctx)
            fillAndStroke(Self.foldedEar, width: 48, in: ctx)
            ctx.setBlendMode(.clear)
            ctx.addPath(Self.blaze)
            ctx.fillPath()
            ctx.fillEllipse(in: CGRect(x: 302, y: 442, width: 116, height: 116))
            ctx.fillEllipse(in: CGRect(x: 606, y: 442, width: 116, height: 116))
            ctx.setBlendMode(.normal)
            fillAndStroke(Self.nose, width: 44, in: ctx)
            ctx.endTransparencyLayer()
            return true
        }
        img.isTemplate = true
        return img
    }

    private static func fillAndStroke(_ path: CGPath, width: CGFloat, in ctx: CGContext) {
        ctx.setLineWidth(width)
        ctx.addPath(path)
        ctx.drawPath(using: .fillStroke)
    }

    private static func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x, y: y) }

    private static let head: CGPath = {
        let path = CGMutablePath()
        path.move(to: p(232, 150))
        path.addLine(to: p(432, 300))
        path.addQuadCurve(to: p(592, 300), control: p(512, 282))
        path.addLine(to: p(712, 176))
        path.addLine(to: p(812, 318))
        path.addCurve(to: p(814, 544), control1: p(822, 400), control2: p(826, 470))
        path.addCurve(to: p(690, 782), control1: p(796, 650), control2: p(744, 716))
        path.addCurve(to: p(512, 884), control1: p(644, 846), control2: p(584, 884))
        path.addCurve(to: p(334, 782), control1: p(440, 884), control2: p(380, 846))
        path.addCurve(to: p(210, 544), control1: p(280, 716), control2: p(228, 650))
        path.addCurve(to: p(232, 150), control1: p(194, 448), control2: p(218, 296))
        path.closeSubpath()
        return path
    }()

    private static let foldedEar: CGPath = {
        let path = CGMutablePath()
        path.addLines(between: [p(712, 176), p(896, 412), p(738, 372)])
        path.closeSubpath()
        return path
    }()

    private static let blaze: CGPath = {
        let path = CGMutablePath()
        path.move(to: p(512, 318))
        path.addCurve(to: p(545, 372), control1: p(534, 318), control2: p(542, 338))
        path.addCurve(to: p(640, 586), control1: p(553, 470), control2: p(580, 530))
        path.addCurve(to: p(644, 790), control1: p(700, 642), control2: p(694, 736))
        path.addCurve(to: p(512, 850), control1: p(606, 830), control2: p(562, 850))
        path.addCurve(to: p(380, 790), control1: p(462, 850), control2: p(418, 830))
        path.addCurve(to: p(384, 586), control1: p(330, 736), control2: p(324, 642))
        path.addCurve(to: p(479, 372), control1: p(444, 530), control2: p(471, 470))
        path.addCurve(to: p(512, 318), control1: p(482, 338), control2: p(490, 318))
        path.closeSubpath()
        return path
    }()

    private static let nose: CGPath = {
        let path = CGMutablePath()
        path.move(to: p(450, 646))
        path.addQuadCurve(to: p(574, 646), control: p(512, 630))
        path.addQuadCurve(to: p(512, 722), control: p(566, 690))
        path.addQuadCurve(to: p(450, 646), control: p(458, 690))
        path.closeSubpath()
        return path
    }()
}
