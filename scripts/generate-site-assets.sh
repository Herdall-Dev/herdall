#!/usr/bin/env bash
# Generates static web icons (48, 180, 192, 512) and 1200x630 Open Graph card
# for herdall.dev using native macOS CoreGraphics + CoreText (zero npm deps).
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

mkdir -p /tmp/herdall-swift-cache
TMPDIR=/tmp swift -module-cache-path /tmp/herdall-swift-cache - "${ROOT_DIR}/site" <<'SWIFT'
import CoreGraphics
import CoreText
import Foundation
import ImageIO
import UniformTypeIdentifiers

let outDir = CommandLine.arguments[1]
let cs = CGColorSpaceCreateDeviceRGB()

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
        if i == 0 { path.move(to: pStart) } else { path.addLine(to: pStart) }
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

func drawBrandMark(in ctx: CGContext, rect: CGRect, cornerRadius: CGFloat, drawBorder: Bool) {
    let clipPath = cornerRadius > 0
        ? CGPath(roundedRect: rect, cornerWidth: cornerRadius, cornerHeight: cornerRadius, transform: nil)
        : CGPath(rect: rect, transform: nil)

    func pt(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
        CGPoint(
            x: rect.minX + (x / 1000.0) * rect.width,
            y: rect.minY + (1.0 - y / 1000.0) * rect.height
        )
    }
    func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { pt(x - 10, y + 10) }

    ctx.saveGState()
    ctx.addPath(clipPath)
    ctx.clip()

    let bgGrad = CGGradient(colorsSpace: cs, colors: [color(0x0E1218), color(0x07090D)] as CFArray, locations: [0, 1])!
    ctx.drawLinearGradient(bgGrad, start: pt(150, 0), end: pt(850, 1000), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])

    let glow = CGGradient(colorsSpace: cs, colors: [color(0x10B981, alpha: 0.16), color(0x10B981, alpha: 0.0)] as CFArray, locations: [0, 1])!
    ctx.drawRadialGradient(glow, startCenter: pt(520, 485), startRadius: 0, endCenter: pt(520, 485), endRadius: rect.width * 0.46, options: [])

    let r = rect.width * 0.020
    let ulOuter = p(165, 312); let ulTip = p(598, 138); let ulMid = p(438, 304); let ulInner = p(336, 392)
    let ulSil = roundedPolygon([ulOuter, ulTip, ulMid, ulInner], radius: r)

    let lrOuter = p(688, 835); let lrTip = p(862, 402); let lrMid = p(696, 562); let lrInner = p(608, 664)
    let lrSil = roundedPolygon([lrOuter, lrTip, lrMid, lrInner], radius: r)

    let tip = p(796, 204); let leftWing = p(214, 490); let notch = p(476, 524); let botWing = p(510, 786)
    let leadSil = roundedPolygon([leftWing, tip, botWing, notch], radius: r)

    drawSplitFacet(
        ctx, silhouette: ulSil,
        halfA: rawPolygon([pt(131, 365), pt(626, 149), ulMid]),
        halfB: rawPolygon([pt(131, 365), ulMid, pt(401, 455), pt(131, 455)]),
        aColors: (0x94A3B8, 0x64748B), bColors: (0x475569, 0x334155),
        aGradPts: (ulTip, ulOuter), bGradPts: (ulTip, ulOuter)
    )
    drawSplitFacet(
        ctx, silhouette: lrSil,
        halfA: rawPolygon([pt(635, 869), pt(851, 374), lrMid, pt(545, 671)]),
        halfB: rawPolygon([pt(635, 869), lrMid, pt(851, 374), pt(851, 869)]),
        aColors: (0x64748B, 0x475569), bColors: (0x334155, 0x1E293B),
        aGradPts: (lrTip, lrOuter), bGradPts: (lrTip, lrOuter)
    )
    drawSplitFacet(
        ctx, silhouette: leadSil,
        halfA: rawPolygon([pt(41, 59), pt(896, 104), pt(221, 779), pt(41, 779)]),
        halfB: rawPolygon([pt(896, 104), pt(941, 59), pt(941, 959), pt(221, 779)]),
        aColors: (0x6EE7B7, 0x34D399), bColors: (0x10B981, 0x059669),
        aGradPts: (tip, leftWing), bGradPts: (tip, botWing)
    )
    ctx.restoreGState()

    if drawBorder {
        ctx.saveGState()
        ctx.addPath(clipPath)
        ctx.setStrokeColor(color(0xFFFFFF, alpha: 0.14))
        ctx.setLineWidth(max(1.0, rect.width * 0.018))
        ctx.strokePath()
        ctx.restoreGState()
    }
}

func savePNG(_ image: CGImage, to path: String) {
    let url = URL(fileURLWithPath: path) as CFURL
    guard let dest = CGImageDestinationCreateWithURL(url, UTType.png.identifier as CFString, 1, nil) else {
        fatalError("Failed to create image destination for \(path)")
    }
    CGImageDestinationAddImage(dest, image, nil)
    guard CGImageDestinationFinalize(dest) else {
        fatalError("Failed to write PNG \(path)")
    }
}

func encodePNG(_ image: CGImage) -> Data {
    let data = NSMutableData()
    guard let dest = CGImageDestinationCreateWithData(data as CFMutableData, UTType.png.identifier as CFString, 1, nil) else {
        fatalError("Failed to create in-memory PNG destination")
    }
    CGImageDestinationAddImage(dest, image, nil)
    guard CGImageDestinationFinalize(dest) else {
        fatalError("Failed to finalize in-memory PNG")
    }
    return data as Data
}

func renderIconImage(px: Int, rounded: Bool) -> CGImage {
    let bitmapInfo = rounded ? CGImageAlphaInfo.premultipliedLast.rawValue : CGImageAlphaInfo.noneSkipLast.rawValue
    let ctx = CGContext(data: nil, width: px, height: px, bitsPerComponent: 8, bytesPerRow: px * 4, space: cs, bitmapInfo: bitmapInfo)!
    ctx.setAllowsAntialiasing(true)
    ctx.setShouldAntialias(true)
    let inset: CGFloat = rounded ? CGFloat(px) * 0.025 : 0
    let rect = CGRect(x: inset, y: inset, width: CGFloat(px) - inset * 2, height: CGFloat(px) - inset * 2)
    let cr: CGFloat = rounded ? rect.width * 0.22 : 0
    drawBrandMark(in: ctx, rect: rect, cornerRadius: cr, drawBorder: rounded)
    return ctx.makeImage()!
}

func renderIconFile(px: Int, rounded: Bool, filename: String) {
    savePNG(renderIconImage(px: px, rounded: rounded), to: "\(outDir)/\(filename)")
}

func writeMultiResICO(sizes: [Int], to path: String) {
    let frames: [(size: Int, png: Data)] = sizes.map { ($0, encodePNG(renderIconImage(px: $0, rounded: true))) }
    var out = Data()

    func appendU16LE(_ v: UInt16) {
        var le = v.littleEndian
        withUnsafeBytes(of: &le) { out.append(contentsOf: $0) }
    }
    func appendU32LE(_ v: UInt32) {
        var le = v.littleEndian
        withUnsafeBytes(of: &le) { out.append(contentsOf: $0) }
    }

    // 6-byte ICONDIR header: reserved=0, type=1 (ICO), count=frames.count
    appendU16LE(0)
    appendU16LE(1)
    appendU16LE(UInt16(frames.count))

    // 16-byte ICONDIRENTRY per frame
    var offset = UInt32(6 + frames.count * 16)
    for frame in frames {
        let dim: UInt8 = frame.size >= 256 ? 0 : UInt8(frame.size)
        out.append(dim)            // width
        out.append(dim)            // height
        out.append(0)              // colorCount
        out.append(0)              // reserved
        appendU16LE(1)             // planes
        appendU16LE(32)            // bitCount
        appendU32LE(UInt32(frame.png.count))
        appendU32LE(offset)
        offset += UInt32(frame.png.count)
    }

    for frame in frames {
        out.append(frame.png)
    }

    try! out.write(to: URL(fileURLWithPath: path))
}

// 1. Site icons (ICO 16/32/48, 48px SERP favicon, 180px Apple Touch, 192px & 512px manifest)
writeMultiResICO(sizes: [16, 32, 48], to: "\(outDir)/favicon.ico")
renderIconFile(px: 48, rounded: true, filename: "favicon-48x48.png")
renderIconFile(px: 180, rounded: false, filename: "apple-touch-icon.png")
renderIconFile(px: 192, rounded: true, filename: "icon-192.png")
renderIconFile(px: 512, rounded: true, filename: "icon-512.png")

// 2. 1200x630 Open Graph Social Card
let W = 1200, H = 630
let og = CGContext(data: nil, width: W, height: H, bitsPerComponent: 8, bytesPerRow: W * 4, space: cs, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
og.setAllowsAntialiasing(true)
og.setShouldAntialias(true)
og.setShouldSmoothFonts(true)

// Background obsidian base
og.setFillColor(color(0x07090E))
og.fill(CGRect(x: 0, y: 0, width: W, height: H))

// Ambient emerald + sky radial glows (matching site --hero-glow-dark)
let emeraldGlow = CGGradient(colorsSpace: cs, colors: [color(0x34D399, alpha: 0.15), color(0x34D399, alpha: 0.0)] as CFArray, locations: [0, 1])!
og.drawRadialGradient(emeraldGlow, startCenter: CGPoint(x: 920, y: 500), startRadius: 0, endCenter: CGPoint(x: 920, y: 500), endRadius: 480, options: [])
let skyGlow = CGGradient(colorsSpace: cs, colors: [color(0x38BDF8, alpha: 0.11), color(0x38BDF8, alpha: 0.0)] as CFArray, locations: [0, 1])!
og.drawRadialGradient(skyGlow, startCenter: CGPoint(x: 240, y: 540), startRadius: 0, endCenter: CGPoint(x: 240, y: 540), endRadius: 420, options: [])

// Subtle instrument grid lines
og.saveGState()
og.setStrokeColor(color(0xFFFFFF, alpha: 0.03))
og.setLineWidth(1)
for gx in stride(from: 60, to: W, by: 60) {
    og.move(to: CGPoint(x: gx, y: 0)); og.addLine(to: CGPoint(x: gx, y: H))
}
for gy in stride(from: 60, to: H, by: 60) {
    og.move(to: CGPoint(x: 0, y: gy)); og.addLine(to: CGPoint(x: W, y: gy))
}
og.strokePath()
og.restoreGState()

func drawText(_ text: String, x: CGFloat, yFromTop: CGFloat, size: CGFloat, weight: CGFloat, hex: UInt32, mono: Bool = false) {
    let fontName: CFString = mono
        ? (weight >= 0.3 ? "Menlo-Bold" : "Menlo-Regular") as CFString
        : (weight >= 0.4 ? "HelveticaNeue-Bold" : (weight >= 0.15 ? "HelveticaNeue-Medium" : "HelveticaNeue")) as CFString
    let font = CTFontCreateWithName(fontName, size, nil)
    let attrs: [NSAttributedString.Key: Any] = [
        kCTFontAttributeName as NSAttributedString.Key: font,
        kCTForegroundColorAttributeName as NSAttributedString.Key: color(hex)
    ]
    let attrStr = NSAttributedString(string: text, attributes: attrs)
    let line = CTLineCreateWithAttributedString(attrStr)
    og.saveGState()
    og.textMatrix = .identity
    og.textPosition = CGPoint(x: x, y: CGFloat(H) - yFromTop - size * 0.85)
    CTLineDraw(line, og)
    og.restoreGState()
}

func fillRoundedRect(_ rectFromTop: CGRect, radius: CGFloat, fillHex: UInt32, fillAlpha: CGFloat = 1.0, strokeHex: UInt32? = nil, strokeAlpha: CGFloat = 1.0, lineWidth: CGFloat = 1.0) {
    let cgRect = CGRect(x: rectFromTop.minX, y: CGFloat(H) - rectFromTop.maxY, width: rectFromTop.width, height: rectFromTop.height)
    let path = CGPath(roundedRect: cgRect, cornerWidth: radius, cornerHeight: radius, transform: nil)
    og.saveGState()
    og.addPath(path)
    og.setFillColor(color(fillHex, alpha: fillAlpha))
    og.fillPath()
    if let sh = strokeHex {
        og.addPath(path)
        og.setStrokeColor(color(sh, alpha: strokeAlpha))
        og.setLineWidth(lineWidth)
        og.strokePath()
    }
    og.restoreGState()
}

// Left Column: Brand mark + Wordmark
let markRect = CGRect(x: 68, y: CGFloat(H) - 68 - 54, width: 54, height: 54)
drawBrandMark(in: og, rect: markRect, cornerRadius: 12, drawBorder: true)
drawText("Herdall", x: 138, yFromTop: 77, size: 34, weight: 0.5, hex: 0xF1F5F9)

// Eyebrow pill
fillRoundedRect(CGRect(x: 68, y: 156, width: 326, height: 34), radius: 17, fillHex: 0x34D399, fillAlpha: 0.14, strokeHex: 0x34D399, strokeAlpha: 0.35)
og.setFillColor(color(0x34D399))
og.fillEllipse(in: CGRect(x: 84, y: CGFloat(H) - 177, width: 8, height: 8))
drawText("LOCAL-FIRST · END-TO-END ENCRYPTED", x: 102, yFromTop: 165, size: 13, weight: 0.4, hex: 0x34D399, mono: true)

// Headline
drawText("Mission control for", x: 68, yFromTop: 218, size: 54, weight: 0.5, hex: 0xF1F5F9)
drawText("coding agents.", x: 68, yFromTop: 282, size: 54, weight: 0.5, hex: 0x34D399)

// Subhead
drawText("Live runs, quota runways, 1-tap Baton Pass handoffs", x: 68, yFromTop: 368, size: 22, weight: 0.1, hex: 0x94A3B8)
drawText("& opt-in approvals on macOS, Linux, iPhone & Android.", x: 68, yFromTop: 400, size: 22, weight: 0.1, hex: 0x94A3B8)

// Agent tags row
let tags = ["Claude Code", "Codex CLI", "Antigravity", "Gemini CLI", "+5 more"]
var tx: CGFloat = 68
for t in tags {
    let tw = CGFloat(t.count) * 8.4 + 24
    fillRoundedRect(CGRect(x: tx, y: 462, width: tw, height: 32), radius: 16, fillHex: 0x141A26, strokeHex: 0xFFFFFF, strokeAlpha: 0.14)
    drawText(t, x: tx + 12, yFromTop: 470, size: 13.5, weight: 0.2, hex: 0xCBD5E1, mono: true)
    tx += tw + 10
}

// Footer domain & open source line
drawText("herdall.dev   ·   MIT Open Source   ·   0 Accounts", x: 68, yFromTop: 552, size: 15, weight: 0.2, hex: 0x64748B, mono: true)

// Right Column: Instrument HUD Card
fillRoundedRect(CGRect(x: 716, y: 76, width: 416, height: 478), radius: 22, fillHex: 0x0E121B, strokeHex: 0xFFFFFF, strokeAlpha: 0.14, lineWidth: 1.2)

// Top bar inside card
og.setFillColor(color(0x34D399))
og.fillEllipse(in: CGRect(x: 744, y: CGFloat(H) - 114, width: 9, height: 9))
drawText("MacBook Pro · Linux VPS", x: 762, yFromTop: 100, size: 13.5, weight: 0.2, hex: 0x94A3B8, mono: true)
fillRoundedRect(CGRect(x: 1004, y: 94, width: 102, height: 28), radius: 8, fillHex: 0x38BDF8, fillAlpha: 0.16)
drawText("5G E2EE", x: 1022, yFromTop: 100, size: 13, weight: 0.4, hex: 0x38BDF8, mono: true)

// Timer + status pill
drawText("06:36", x: 744, yFromTop: 152, size: 52, weight: 0.5, hex: 0xF1F5F9, mono: true)
fillRoundedRect(CGRect(x: 984, y: 166, width: 122, height: 30), radius: 8, fillHex: 0x34D399, fillAlpha: 0.15)
drawText("Build active", x: 998, yFromTop: 173, size: 13, weight: 0.4, hex: 0x34D399, mono: true)
drawText("herdall", x: 744, yFromTop: 222, size: 23, weight: 0.5, hex: 0xF1F5F9)
drawText("Claude Code · main · 2 subagents", x: 744, yFromTop: 254, size: 15, weight: 0.1, hex: 0x94A3B8)

// Phase strip
let phases = [("Read", true), ("Edit", true), ("Build", true), ("Done", false)]
for (i, ph) in phases.enumerated() {
    let px = 744 + CGFloat(i) * 92
    fillRoundedRect(CGRect(x: px, y: 294, width: 82, height: 6), radius: 3, fillHex: ph.1 ? 0x34D399 : 0x1E293B)
    drawText(ph.0, x: px, yFromTop: 307, size: 13, weight: ph.0 == "Build" ? 0.4 : 0.1, hex: ph.0 == "Build" ? 0xF1F5F9 : 0x94A3B8)
}

// Runway card inside HUD
fillRoundedRect(CGRect(x: 744, y: 344, width: 360, height: 112), radius: 14, fillHex: 0x141A26, strokeHex: 0xFFFFFF, strokeAlpha: 0.08)
drawText("5H BURST", x: 762, yFromTop: 362, size: 12, weight: 0.4, hex: 0x94A3B8, mono: true)
drawText("92% · 14m left", x: 970, yFromTop: 362, size: 12.5, weight: 0.4, hex: 0xFBBF24, mono: true)
fillRoundedRect(CGRect(x: 762, y: 384, width: 324, height: 8), radius: 4, fillHex: 0x0E121B)
fillRoundedRect(CGRect(x: 762, y: 384, width: 298, height: 8), radius: 4, fillHex: 0xFBBF24)

drawText("7D WEEKLY", x: 762, yFromTop: 408, size: 12, weight: 0.4, hex: 0x94A3B8, mono: true)
drawText("38% · 4d left", x: 978, yFromTop: 408, size: 12.5, weight: 0.4, hex: 0xF1F5F9, mono: true)
fillRoundedRect(CGRect(x: 762, y: 430, width: 324, height: 8), radius: 4, fillHex: 0x0E121B)
fillRoundedRect(CGRect(x: 762, y: 430, width: 123, height: 8), radius: 4, fillHex: 0x38BDF8)

// Baton pass CTA strip inside HUD
fillRoundedRect(CGRect(x: 744, y: 476, width: 360, height: 50), radius: 12, fillHex: 0x34D399, fillAlpha: 0.14, strokeHex: 0x34D399, strokeAlpha: 0.45)
drawText("Baton Pass  →  Codex CLI · Gemini CLI", x: 766, yFromTop: 492, size: 14.5, weight: 0.4, hex: 0x34D399, mono: true)

savePNG(og.makeImage()!, to: "\(outDir)/og-image.png")
print("Generated site icons and og-image.png successfully.")
SWIFT
