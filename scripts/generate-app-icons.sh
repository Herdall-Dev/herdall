#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

MODE="all"
ICNS_OUT=""
if [[ "${1:-}" == "--icns" ]]; then
    MODE="icns"
    ICNS_OUT="${2:?Usage: $0 --icns <output.icns>}"
fi

TMP_ICONSET=""
cleanup() {
    if [[ -n "${TMP_ICONSET}" ]]; then
        rm -rf "${TMP_ICONSET}"
    fi
}
trap cleanup EXIT

if [[ "${MODE}" == "icns" ]]; then
    TMP_ICONSET="$(mktemp -d)"
    ICONSET_DIR="${TMP_ICONSET}/AppIcon.iconset"
    mkdir -p "${ICONSET_DIR}"
else
    ICONSET_DIR=""
fi

swift - "${MODE}" "${ROOT_DIR}" "${ICONSET_DIR}" <<'SWIFT'
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let mode = CommandLine.arguments[1]
let rootDir = CommandLine.arguments[2]
let iconsetDir = CommandLine.arguments[3]
let cs = CGColorSpaceCreateDeviceRGB()

enum IconShape {
    case fullBleedOpaque       // iOS 1024x1024 Default (opaque RGB, no corner alpha)
    case iosDarkTransparent    // iOS 18+ 1024x1024 Dark (transparent RGBA, native dark platter)
    case iosTintedTransparent  // iOS 18+ 1024x1024 Tinted (transparent RGBA, achromatic grayscale)
    case macSquircle           // macOS .icns (inset rounded squircle + specular rim)
    case androidRounded        // Android legacy square launcher icon
    case androidCircle         // Android legacy round launcher icon
}

func color(_ hex: UInt32, alpha: CGFloat = 1.0) -> CGColor {
    let r = CGFloat((hex >> 16) & 0xFF) / 255.0
    let g = CGFloat((hex >> 8) & 0xFF) / 255.0
    let b = CGFloat(hex & 0xFF) / 255.0
    return CGColor(colorSpace: cs, components: [r, g, b, alpha])!
}

func roundedPolygon(_ pts: [CGPoint], radius: CGFloat) -> CGPath {
    let path = CGMutablePath()
    guard pts.count >= 3 else { return path }
    let n = pts.count
    for i in 0..<n {
        let prev = pts[(i - 1 + n) % n]
        let curr = pts[i]
        let next = pts[(i + 1) % n]
        let v1 = CGPoint(x: prev.x - curr.x, y: prev.y - curr.y)
        let v2 = CGPoint(x: next.x - curr.x, y: next.y - curr.y)
        let l1 = hypot(v1.x, v1.y)
        let l2 = hypot(v2.x, v2.y)
        let r = min(radius, min(l1, l2) * 0.34)
        let pStart = CGPoint(x: curr.x + v1.x / l1 * r, y: curr.y + v1.y / l1 * r)
        let pEnd = CGPoint(x: curr.x + v2.x / l2 * r, y: curr.y + v2.y / l2 * r)
        if i == 0 {
            path.move(to: pStart)
        } else {
            path.addLine(to: pStart)
        }
        path.addQuadCurve(to: pEnd, control: curr)
    }
    path.closeSubpath()
    return path
}

func rawPolygon(_ pts: [CGPoint]) -> CGPath {
    let path = CGMutablePath()
    guard let first = pts.first else { return path }
    path.move(to: first)
    for p in pts.dropFirst() { path.addLine(to: p) }
    path.closeSubpath()
    return path
}

func fillLinear(_ ctx: CGContext, path: CGPath, c1: UInt32, c2: UInt32, p1: CGPoint, p2: CGPoint) {
    ctx.saveGState()
    ctx.addPath(path)
    ctx.clip()
    let grad = CGGradient(colorsSpace: cs, colors: [color(c1), color(c2)] as CFArray, locations: [0, 1])!
    ctx.drawLinearGradient(grad, start: p1, end: p2, options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
    ctx.restoreGState()
}

func drawSplitFacet(
    _ ctx: CGContext,
    silhouette: CGPath,
    halfA: CGPath,
    halfB: CGPath,
    aColors: (UInt32, UInt32),
    bColors: (UInt32, UInt32),
    aGradPts: (CGPoint, CGPoint),
    bGradPts: (CGPoint, CGPoint)
) {
    ctx.saveGState()
    ctx.addPath(silhouette)
    ctx.clip()
    fillLinear(ctx, path: halfA, c1: aColors.0, c2: aColors.1, p1: aGradPts.0, p2: aGradPts.1)
    fillLinear(ctx, path: halfB, c1: bColors.0, c2: bColors.1, p1: bGradPts.0, p2: bGradPts.1)
    ctx.restoreGState()
}

func renderIcon(px: Int, shape: IconShape) -> Data? {
    let size = CGFloat(px)
    let hasAlpha = (shape != .fullBleedOpaque)
    let bitmapInfo = hasAlpha
        ? CGImageAlphaInfo.premultipliedLast.rawValue
        : CGImageAlphaInfo.noneSkipLast.rawValue
    guard let ctx = CGContext(
        data: nil,
        width: px,
        height: px,
        bitsPerComponent: 8,
        bytesPerRow: px * 4,
        space: cs,
        bitmapInfo: bitmapInfo
    ) else { return nil }
    ctx.setAllowsAntialiasing(true)
    ctx.setShouldAntialias(true)

    let clipPath: CGPath
    let contentRect: CGRect
    switch shape {
    case .fullBleedOpaque, .iosDarkTransparent, .iosTintedTransparent:
        contentRect = CGRect(x: 0, y: 0, width: size, height: size)
        clipPath = CGPath(rect: contentRect, transform: nil)
    case .macSquircle:
        let inset = size * 0.085
        contentRect = CGRect(x: inset, y: inset, width: size - inset * 2, height: size - inset * 2)
        let radius = contentRect.width * 0.225
        clipPath = CGPath(roundedRect: contentRect, cornerWidth: radius, cornerHeight: radius, transform: nil)
    case .androidRounded:
        let inset = size * 0.04
        contentRect = CGRect(x: inset, y: inset, width: size - inset * 2, height: size - inset * 2)
        let radius = contentRect.width * 0.22
        clipPath = CGPath(roundedRect: contentRect, cornerWidth: radius, cornerHeight: radius, transform: nil)
    case .androidCircle:
        let inset = size * 0.04
        contentRect = CGRect(x: inset, y: inset, width: size - inset * 2, height: size - inset * 2)
        clipPath = CGPath(ellipseIn: contentRect, transform: nil)
    }

    // Subtle macOS icon drop shadow outside the squircle
    if shape == .macSquircle && px >= 64 {
        ctx.saveGState()
        ctx.setShadow(
            offset: CGSize(width: 0, height: -size * 0.018),
            blur: size * 0.036,
            color: color(0x000000, alpha: 0.42)
        )
        ctx.setFillColor(color(0x07090D))
        ctx.addPath(clipPath)
        ctx.fillPath()
        ctx.restoreGState()
    }

    // Map normalized 0..1000 top-down coordinates cleanly into contentRect
    let glyphScale: CGFloat
    switch shape {
    case .androidCircle:
        glyphScale = 0.90
    case .iosDarkTransparent, .iosTintedTransparent:
        glyphScale = 0.96
    case .fullBleedOpaque, .macSquircle, .androidRounded:
        glyphScale = 1.0
    }
    func pt(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
        let nx = 500.0 + (x - 500.0) * glyphScale
        let ny = 500.0 + (y - 500.0) * glyphScale
        return CGPoint(
            x: contentRect.minX + (nx / 1000.0) * contentRect.width,
            y: contentRect.minY + (1.0 - ny / 1000.0) * contentRect.height
        )
    }
    func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { pt(x - 10, y + 10) }

    ctx.saveGState()
    ctx.addPath(clipPath)
    ctx.clip()

    let isTransparentIos = (shape == .iosDarkTransparent || shape == .iosTintedTransparent)

    if !isTransparentIos {
        // 1. Deep Obsidian-Carbon matte gradient (#0E1218 -> #07090D)
        let bgGrad = CGGradient(
            colorsSpace: cs,
            colors: [color(0x0E1218), color(0x07090D)] as CFArray,
            locations: [0.0, 1.0]
        )!
        ctx.drawLinearGradient(bgGrad, start: pt(150, 0), end: pt(850, 1000), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])

        // 2. Restrained emerald telemetry ambient glow behind formation
        let glow = CGGradient(
            colorsSpace: cs,
            colors: [color(0x10B981, alpha: 0.14), color(0x10B981, alpha: 0.0)] as CFArray,
            locations: [0.0, 1.0]
        )!
        ctx.drawRadialGradient(
            glow,
            startCenter: pt(520, 485),
            startRadius: 0,
            endCenter: pt(520, 485),
            endRadius: contentRect.width * 0.46,
            options: []
        )
    }

    // 3. Herdall B1 "Faceted Flat Prism" Vanguard Fleet geometry
    let r = contentRect.width * 0.020 * glyphScale

    // Upper-left escort wing
    let ulOuter = p(165, 312)
    let ulTip = p(598, 138)
    let ulMid = p(438, 304)
    let ulInner = p(336, 392)
    let ulSil = roundedPolygon([ulOuter, ulTip, ulMid, ulInner], radius: r)

    // Lower-right escort wing
    let lrOuter = p(688, 835)
    let lrTip = p(862, 402)
    let lrMid = p(696, 562)
    let lrInner = p(608, 664)
    let lrSil = roundedPolygon([lrOuter, lrTip, lrMid, lrInner], radius: r)

    // Lead emerald vanguard delta
    let tip = p(796, 204)
    let leftWing = p(214, 490)
    let notch = p(476, 524)
    let botWing = p(510, 786)
    let leadSil = roundedPolygon([leftWing, tip, botWing, notch], radius: r)

    let ulA: (UInt32, UInt32)
    let ulB: (UInt32, UInt32)
    let lrA: (UInt32, UInt32)
    let lrB: (UInt32, UInt32)
    let leadA: (UInt32, UInt32)
    let leadB: (UInt32, UInt32)

    switch shape {
    case .iosDarkTransparent:
        // Brightened lead delta + lifted escort wings (>= 5.5:1 on Apple's native dark glass platter)
        ulA = (0xCBD5E1, 0x94A3B8)
        ulB = (0x64748B, 0x475569)
        lrA = (0x94A3B8, 0x64748B)
        lrB = (0x475569, 0x334155)
        leadA = (0xA7F3D0, 0x34D399)
        leadB = (0x10B981, 0x059669)
    case .iosTintedTransparent:
        // Pure achromatic grayscale (R == G == B) for iOS 18+ Tinted Home Screen & Lock Screen
        ulA = (0xA3A3A3, 0x8C8C8C)
        ulB = (0x737373, 0x5E5E5E)
        lrA = (0x8F8F8F, 0x787878)
        lrB = (0x616161, 0x4D4D4D)
        leadA = (0xFFFFFF, 0xEBEBEB)
        leadB = (0xD4D4D4, 0xB8B8B8)
    case .fullBleedOpaque, .macSquircle, .androidRounded, .androidCircle:
        // Standard obsidian palette with lifted lower-right wing contrast for crisp 29-40pt legibility
        ulA = (0x94A3B8, 0x64748B)
        ulB = (0x475569, 0x334155)
        lrA = (0x64748B, 0x475569)
        lrB = (0x475569, 0x334155)
        leadA = (0x6EE7B7, 0x34D399)
        leadB = (0x10B981, 0x059669)
    }

    drawSplitFacet(
        ctx,
        silhouette: ulSil,
        halfA: rawPolygon([p(100, 340), p(650, 100), ulMid, p(100, 340)]),
        halfB: rawPolygon([p(100, 340), ulMid, p(400, 440), p(100, 440)]),
        aColors: ulA,
        bColors: ulB,
        aGradPts: (ulTip, ulOuter),
        bGradPts: (ulMid, ulOuter)
    )
    drawSplitFacet(
        ctx,
        silhouette: lrSil,
        halfA: rawPolygon([p(660, 900), p(900, 350), lrMid, p(560, 680)]),
        halfB: rawPolygon([p(660, 900), lrMid, p(900, 350), p(900, 900)]),
        aColors: lrA,
        bColors: lrB,
        aGradPts: (lrTip, lrOuter),
        bGradPts: (lrTip, lrOuter)
    )

    let axisTopRight = p(950, 50)
    let axisBotLeft = p(200, 800)
    let leadUpperClip = rawPolygon([p(0, 0), axisTopRight, axisBotLeft, p(0, 800)])
    let leadLowerClip = rawPolygon([axisTopRight, p(1000, 0), p(1000, 1000), axisBotLeft])
    drawSplitFacet(
        ctx,
        silhouette: leadSil,
        halfA: leadUpperClip,
        halfB: leadLowerClip,
        aColors: leadA,
        bColors: leadB,
        aGradPts: (tip, leftWing),
        bGradPts: (tip, botWing)
    )

    ctx.restoreGState()

    // 4. Crisp specular rim for inset non-iOS shapes (macOS squircle, Android legacy mipmaps)
    if shape == .macSquircle || shape == .androidRounded || shape == .androidCircle {
        ctx.addPath(clipPath)
        ctx.setStrokeColor(color(0xFFFFFF, alpha: 0.14))
        ctx.setLineWidth(max(1.0, size * 0.012))
        ctx.strokePath()
    }

    guard let cgImage = ctx.makeImage() else { return nil }
    let data = NSMutableData()
    guard let dest = CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil) else {
        return nil
    }
    CGImageDestinationAddImage(dest, cgImage, nil)
    guard CGImageDestinationFinalize(dest) else { return nil }
    return data as Data
}

func writePNG(_ data: Data?, to path: String) {
    guard let data else {
        fputs("ERROR: failed to render \(path)\n", stderr)
        exit(1)
    }
    let url = URL(fileURLWithPath: path)
    try! FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
    try! data.write(to: url)
}

if mode == "icns" {
    let macSpecs: [(Int, String)] = [
        (16, "icon_16x16.png"),
        (32, "icon_16x16@2x.png"),
        (32, "icon_32x32.png"),
        (64, "icon_32x32@2x.png"),
        (128, "icon_128x128.png"),
        (256, "icon_128x128@2x.png"),
        (256, "icon_256x256.png"),
        (512, "icon_256x256@2x.png"),
        (512, "icon_512x512.png"),
        (1024, "icon_512x512@2x.png"),
    ]
    for (px, name) in macSpecs {
        writePNG(renderIcon(px: px, shape: .macSquircle), to: "\(iconsetDir)/\(name)")
    }
} else {
    // 1. iOS Universal 1024x1024 App Store & iOS 18+ Dark / Tinted Icons
    let iosIconSet = "\(rootDir)/mobile/iosApp/Herdall/Assets.xcassets/AppIcon.appiconset"
    let iosIcon = "\(iosIconSet)/AppIcon-1024.png"
    let iosDarkIcon = "\(iosIconSet)/AppIcon-Dark-1024.png"
    let iosTintedIcon = "\(iosIconSet)/AppIcon-Tinted-1024.png"
    writePNG(renderIcon(px: 1024, shape: .fullBleedOpaque), to: iosIcon)
    writePNG(renderIcon(px: 1024, shape: .iosDarkTransparent), to: iosDarkIcon)
    writePNG(renderIcon(px: 1024, shape: .iosTintedTransparent), to: iosTintedIcon)
    print("Generated iOS AppIcons: \(iosIcon), \(iosDarkIcon), \(iosTintedIcon)")

    // 2. Android legacy mipmap fallbacks (mdpi -> xxxhdpi)
    let androidDensities: [(String, Int)] = [
        ("mipmap-mdpi", 48),
        ("mipmap-hdpi", 72),
        ("mipmap-xhdpi", 96),
        ("mipmap-xxhdpi", 144),
        ("mipmap-xxxhdpi", 192),
    ]
    for (bucket, px) in androidDensities {
        let base = "\(rootDir)/mobile/androidApp/src/main/res/\(bucket)"
        writePNG(renderIcon(px: px, shape: .androidRounded), to: "\(base)/ic_launcher.png")
        writePNG(renderIcon(px: px, shape: .androidCircle), to: "\(base)/ic_launcher_round.png")
    }
    print("Generated Android mipmap launcher PNGs (mdpi..xxxhdpi)")
}
SWIFT

if [[ "${MODE}" == "icns" ]]; then
    mkdir -p "$(dirname "${ICNS_OUT}")"
    iconutil -c icns "${ICONSET_DIR}" -o "${ICNS_OUT}"
    echo "Generated macOS icns: ${ICNS_OUT}"
fi
