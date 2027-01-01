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
let cs = CGColorSpace(name: CGColorSpace.sRGB)!

func color(_ hex: UInt32, alpha: CGFloat = 1.0) -> CGColor {
    let r = CGFloat((hex >> 16) & 0xFF) / 255.0
    let g = CGFloat((hex >> 8) & 0xFF) / 255.0
    let b = CGFloat(hex & 0xFF) / 255.0
    return CGColor(colorSpace: cs, components: [r, g, b, alpha])!
}

guard let art = NSImage(contentsOfFile: "\(outDir)/../scripts/app-icon/icon.svg") else {
    fatalError("Could not read scripts/app-icon/icon.svg")
}

func drawBrandMark(in ctx: CGContext, rect: CGRect, cornerRadius: CGFloat) {
    ctx.saveGState()
    if cornerRadius > 0 {
        ctx.addPath(CGPath(roundedRect: rect, cornerWidth: cornerRadius, cornerHeight: cornerRadius, transform: nil))
        ctx.clip()
    }
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)
    art.draw(in: rect)
    NSGraphicsContext.restoreGraphicsState()
    ctx.restoreGState()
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
    let rect = CGRect(x: 0, y: 0, width: px, height: px)
    let cr: CGFloat = rounded ? rect.width * 0.22 : 0
    drawBrandMark(in: ctx, rect: rect, cornerRadius: cr)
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

drawBrandMark(in: og, rect: CGRect(x: 64, y: CGFloat(H) - 52 - 52, width: 52, height: 52), cornerRadius: 12)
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
