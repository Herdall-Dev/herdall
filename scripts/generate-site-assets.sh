#!/usr/bin/env bash
# Generates static web icons (48, 180, 192, 512) and 1200x630 Open Graph card
# for herdall.dev using native macOS CoreGraphics + CoreText (zero npm deps).
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

mkdir -p /tmp/herdall-swift-cache
TMPDIR=/tmp swift -module-cache-path /tmp/herdall-swift-cache - "${ROOT_DIR}/site" <<'SWIFT'
import AppKit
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

// 2. 1200x630 Open Graph card: the site's headline and agent row on amber
let W = 1200, H = 630
let ink = color(0x12161A)
let og = CGContext(data: nil, width: W, height: H, bitsPerComponent: 8, bytesPerRow: W * 4, space: cs, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
og.setAllowsAntialiasing(true)
og.setShouldAntialias(true)
og.setFillColor(color(0xFBBF24))
og.fill(CGRect(x: 0, y: 0, width: W, height: H))

let fontURL = URL(fileURLWithPath: "\(outDir)/fonts/schibsted-grotesk.woff2") as CFURL
guard let siteFont = (CTFontManagerCreateFontDescriptorsFromURL(fontURL) as? [CTFontDescriptor])?.first else {
    fatalError("Could not read the site font")
}

func drawText(_ text: String, x: CGFloat, baselineFromTop: CGFloat, size: CGFloat, weight: Int, tracking: CGFloat = 0) {
    let wght = 0x77676874 // 'wght'
    let descriptor = CTFontDescriptorCreateCopyWithAttributes(siteFont, [kCTFontVariationAttribute: [wght: weight]] as CFDictionary)
    let attrs: [NSAttributedString.Key: Any] = [
        kCTFontAttributeName as NSAttributedString.Key: CTFontCreateWithFontDescriptor(descriptor, size, nil),
        kCTForegroundColorAttributeName as NSAttributedString.Key: ink,
        kCTKernAttributeName as NSAttributedString.Key: size * tracking
    ]
    og.textMatrix = .identity
    og.textPosition = CGPoint(x: x, y: CGFloat(H) - baselineFromTop)
    CTLineDraw(CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: attrs)), og)
}

drawBrandMark(in: og, rect: CGRect(x: 64, y: CGFloat(H) - 52 - 52, width: 52, height: 52), cornerRadius: 12, drawBorder: false)
drawText("Herdall", x: 130, baselineFromTop: 90, size: 34, weight: 700, tracking: -0.02)

drawText("Know which agent", x: 60, baselineFromTop: 252, size: 124, weight: 700, tracking: -0.045)
drawText("is waiting on you.", x: 60, baselineFromTop: 372, size: 124, weight: 700, tracking: -0.045)

// The agent row from the site's hero: same icons, and a dark tile for the one that is waiting
let page = try! String(contentsOfFile: "\(outDir)/index.html", encoding: .utf8)
let row = page.components(separatedBy: "<ul class=\"flock\">")[1].components(separatedBy: "</ul>")[0]
let icons = row.components(separatedBy: "<li").dropFirst().map { item in
    item.components(separatedBy: " d=\"").dropFirst().map { $0.components(separatedBy: "\"")[0] }
}
guard icons.count == 9, icons.allSatisfy({ !$0.isEmpty }) else { fatalError("Expected nine agent icons in index.html") }

// CoreSVG misreads arc flags written without spaces ("0 01-4.45"), so spell the arcs out.
func spacedArcs(_ d: String) -> String {
    let number = "[-+]?(?:\\d+\\.?\\d*|\\.\\d+)"
    let arc = try! NSRegularExpression(pattern: "(\(number))[\\s,]*(\(number))[\\s,]*(\(number))[\\s,]*([01])[\\s,]*([01])[\\s,]*(\(number))[\\s,]*(\(number))")
    let command = try! NSRegularExpression(pattern: "[aA][^a-zA-Z]*")
    var out = d
    for match in command.matches(in: d, range: NSRange(d.startIndex..., in: d)).reversed() {
        let range = Range(match.range, in: d)!
        let segment = String(d[range])
        let spaced = arc.stringByReplacingMatches(in: segment, range: NSRange(segment.startIndex..., in: segment), withTemplate: "$1 $2 $3 $4 $5 $6 $7 ")
        out.replaceSubrange(Range(match.range, in: out)!, with: spaced)
    }
    return out
}

for (i, paths) in icons.enumerated() {
    let waiting = i == 0
    let tile: CGFloat = 88
    let rect = CGRect(x: 64 + CGFloat(i) * 123, y: CGFloat(H) - 432 - tile, width: tile, height: tile)
    og.addPath(CGPath(roundedRect: rect, cornerWidth: 20, cornerHeight: 20, transform: nil))
    og.setFillColor(waiting ? ink : color(0x12161A, alpha: 0.1))
    og.fillPath()
    let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24' fill='\(waiting ? "#fbbf24" : "#12161a")' fill-rule='evenodd'>"
        + paths.map { "<path d='\(spacedArcs($0))'/>" }.joined() + "</svg>"
    guard let icon = NSImage(data: Data(svg.utf8)) else { fatalError("Could not draw agent icon \(i)") }
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: og, flipped: false)
    icon.draw(in: rect.insetBy(dx: 18, dy: 18))
    NSGraphicsContext.restoreGraphicsState()
}

drawText("Claude Code, Codex, Gemini CLI and six more. Free and open source.", x: 64, baselineFromTop: 582, size: 29, weight: 500)

savePNG(og.makeImage()!, to: "\(outDir)/og-image.png")
print("Generated site icons and og-image.png successfully.")
SWIFT
