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

# The drawing is scripts/app-icon/icon.svg; this script only sizes and masks it.
swift - "${MODE}" "${ROOT_DIR}" "${ICONSET_DIR}" <<'SWIFT'
import AppKit
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let mode = CommandLine.arguments[1]
let rootDir = CommandLine.arguments[2]
let iconsetDir = CommandLine.arguments[3]
let cs = CGColorSpace(name: CGColorSpace.sRGB)!
let amber = CGColor(colorSpace: cs, components: [251.0 / 255, 191.0 / 255, 36.0 / 255, 1])!

enum IconShape {
    case macSquircle           // macOS .icns (inset rounded square with a soft shadow)
    case androidRounded        // Android legacy square launcher icon
    case androidCircle         // Android legacy round launcher icon
}

func loadArt(viewBox: String) -> NSImage {
    let path = "\(rootDir)/scripts/app-icon/icon.svg"
    let fullSize = "viewBox=\"0 0 1024 1024\""
    guard let svg = try? String(contentsOfFile: path, encoding: .utf8), svg.contains(fullSize),
          let image = NSImage(data: Data(svg.replacingOccurrences(of: fullSize, with: "viewBox=\"\(viewBox)\"").utf8))
    else {
        fputs("ERROR: could not read \(path)\n", stderr)
        exit(1)
    }
    return image
}

let fullArt = loadArt(viewBox: "0 0 1024 1024")
// A wider view for the circle, so it keeps both ears.
let circleArt = loadArt(viewBox: "-75 -95 1191 1191")

func renderIcon(px: Int, shape: IconShape) -> Data? {
    let size = CGFloat(px)
    guard let ctx = CGContext(
        data: nil,
        width: px,
        height: px,
        bitsPerComponent: 8,
        bytesPerRow: px * 4,
        space: cs,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ) else { return nil }
    ctx.setAllowsAntialiasing(true)
    ctx.setShouldAntialias(true)

    let inset = size * (shape == .macSquircle ? 0.085 : 0.04)
    let contentRect = CGRect(x: inset, y: inset, width: size - inset * 2, height: size - inset * 2)
    let clipPath: CGPath
    switch shape {
    case .macSquircle:
        let radius = contentRect.width * 0.225
        clipPath = CGPath(roundedRect: contentRect, cornerWidth: radius, cornerHeight: radius, transform: nil)
    case .androidRounded:
        let radius = contentRect.width * 0.22
        clipPath = CGPath(roundedRect: contentRect, cornerWidth: radius, cornerHeight: radius, transform: nil)
    case .androidCircle:
        clipPath = CGPath(ellipseIn: contentRect, transform: nil)
    }

    // Subtle macOS icon drop shadow outside the rounded square
    if shape == .macSquircle && px >= 64 {
        ctx.saveGState()
        ctx.setShadow(
            offset: CGSize(width: 0, height: -size * 0.018),
            blur: size * 0.036,
            color: CGColor(colorSpace: cs, components: [0, 0, 0, 0.3])!
        )
        ctx.setFillColor(amber)
        ctx.addPath(clipPath)
        ctx.fillPath()
        ctx.restoreGState()
    }

    ctx.saveGState()
    ctx.addPath(clipPath)
    ctx.clip()
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)
    (shape == .androidCircle ? circleArt : fullArt).draw(in: contentRect)
    NSGraphicsContext.restoreGraphicsState()
    ctx.restoreGState()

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
    // The iOS icon is the layered mobile/iosApp/Herdall/AppIcon.icon, edited by hand or in Icon Composer.
    // Android legacy mipmap fallbacks (mdpi -> xxxhdpi)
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
