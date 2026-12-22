import CoreGraphics
import Foundation
import HerdallMacCore
import ImageIO
import XCTest

final class AgentBrandGlyphCoreTests: XCTestCase {
    private static let pngSignature: [UInt8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]

    private func decodeRgba(_ data: Data) -> (width: Int, height: Int, pixels: [UInt8])? {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil),
              let img = CGImageSourceCreateImageAtIndex(src, 0, nil)
        else {
            return nil
        }
        let w = img.width
        let h = img.height
        var buf = [UInt8](repeating: 0, count: w * h * 4)
        let cs = CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB()
        guard let ctx = CGContext(
            data: &buf,
            width: w,
            height: h,
            bitsPerComponent: 8,
            bytesPerRow: w * 4,
            space: cs,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            return nil
        }
        ctx.draw(img, in: CGRect(x: 0, y: 0, width: w, height: h))
        return (w, h, buf)
    }

    func testRenderBadgePngProducesValidPngForAllNineBrands() throws {
        XCTAssertEqual(AgentBrandGlyph.allCases.count, 9)

        for glyph in AgentBrandGlyph.allCases {
            // 128x128 rounded badge (macOS / iOS UNNotificationAttachment)
            let png128 = try XCTUnwrap(
                glyph.renderBadgePng(size: 128, roundedCorners: true),
                "renderBadgePng(128, rounded) returned nil for \(glyph)"
            )
            XCTAssertGreaterThan(png128.count, 100, "PNG data unexpectedly tiny for \(glyph)")
            XCTAssertEqual(Array(png128.prefix(8)), Self.pngSignature, "Invalid PNG magic for \(glyph)")

            let dec128 = try XCTUnwrap(decodeRgba(png128), "Failed to decode 128px PNG for \(glyph)")
            XCTAssertEqual(dec128.width, 128)
            XCTAssertEqual(dec128.height, 128)
            // Rounded corners leave (0, 0) fully transparent
            XCTAssertEqual(dec128.pixels[3], 0, "Expected transparent corner on rounded badge for \(glyph)")

            // 256x256 square badge (non-rounded)
            let png256 = try XCTUnwrap(
                glyph.renderBadgePng(size: 256, roundedCorners: false),
                "renderBadgePng(256, square) returned nil for \(glyph)"
            )
            XCTAssertGreaterThan(png256.count, 100)
            XCTAssertEqual(Array(png256.prefix(8)), Self.pngSignature)

            let dec256 = try XCTUnwrap(decodeRgba(png256), "Failed to decode 256px PNG for \(glyph)")
            XCTAssertEqual(dec256.width, 256)
            XCTAssertEqual(dec256.height, 256)
            // Square badge has opaque corner pixel
            XCTAssertEqual(dec256.pixels[3], 255, "Expected opaque corner on square badge for \(glyph)")
        }
    }

    func testRenderBadgePngBoundsAndDegenerateRectGuards() throws {
        XCTAssertNil(AgentBrandGlyph.claude.renderBadgePng(size: 0))
        XCTAssertNil(AgentBrandGlyph.claude.renderBadgePng(size: -1))
        XCTAssertNil(AgentBrandGlyph.claude.renderBadgePng(size: 5000))

        let tinyPng = try XCTUnwrap(AgentBrandGlyph.claude.renderBadgePng(size: 1, roundedCorners: true))
        XCTAssertEqual(Array(tinyPng.prefix(8)), Self.pngSignature)
        let decodedTiny = try XCTUnwrap(decodeRgba(tinyPng))
        XCTAssertEqual(decodedTiny.width, 1)
        XCTAssertEqual(decodedTiny.height, 1)

        XCTAssertTrue(AgentBrandGlyph.cline.cgPaths(in: .zero).isEmpty)
        XCTAssertTrue(AgentBrandGlyph.cline.cgPaths(in: CGRect(x: 0, y: 0, width: -12, height: 12)).isEmpty)
        XCTAssertTrue(AgentBrandGlyph.cline.cgPaths(in: CGRect(x: 0, y: 0, width: CGFloat.nan, height: 12)).isEmpty)
        XCTAssertTrue(AgentBrandGlyph.cline.cgPaths(in: CGRect(x: 0, y: 0, width: 12, height: CGFloat.infinity)).isEmpty)
    }

    func testEvenOddCutoutMultiLayerClineAndYFlipOrientationArePreserved() throws {
        // 1. OpenCode is a hollow rectangle (outer 4..20 x 2..22, inner cutout 8..16 x 6..18).
        // Under .evenOdd fill, the exact center (128, 128) stays dark obsidian, while the left bar is bright violet (#B59BFA).
        let openCodeData = try XCTUnwrap(AgentBrandGlyph.opencode.renderBadgePng(size: 256, roundedCorners: false))
        let oc = try XCTUnwrap(decodeRgba(openCodeData))
        let centerIdx = (128 * 256 + 128) * 4
        let centerB = oc.pixels[centerIdx + 2]
        // Left bar is around x = 6/24 of 52% centered rect: 256 * (0.24 + 0.52 * 6/24) = ~95
        let barIdx = (128 * 256 + 95) * 4
        let barB = oc.pixels[barIdx + 2]
        XCTAssertLessThan(centerB, 100, "OpenCode center hole must remain dark under even-odd fill")
        XCTAssertGreaterThan(barB, 210, "OpenCode left frame bar must be filled with #B59BFA")

        // 2. Antigravity has a solid peak near TOP (y = 6/24) and open arch near BOTTOM (y = 21/24).
        // In CGContext-decoded top-down buffer, row y=0 is TOP of the PNG.
        // If Y-axis flip works properly, top-center (x=128, y=95) is bright sky (#38BDF8),
        // while bottom-center (x=128, y=178) is dark obsidian!
        let agData = try XCTUnwrap(AgentBrandGlyph.antigravity.renderBadgePng(size: 256, roundedCorners: false))
        let ag = try XCTUnwrap(decodeRgba(agData))
        let topIdx = (95 * 256 + 128) * 4
        let botIdx = (178 * 256 + 128) * 4
        XCTAssertGreaterThan(ag.pixels[topIdx + 2], 210, "Antigravity peak must be near top (Y-flip correct)")
        XCTAssertLessThan(ag.pixels[botIdx + 2], 100, "Antigravity arch opening must be near bottom (Y-flip correct)")

        // 3. Multi-layer Cline has 2 layers (head+eyes cutout + top antenna dot) and renders both cleanly.
        let clinePaths = AgentBrandGlyph.cline.cgPaths(in: CGRect(x: 0, y: 0, width: 64, height: 64))
        XCTAssertEqual(AgentBrandGlyph.cline.layerCount, 2)
        XCTAssertEqual(clinePaths.count, 2)
        let clineData = try XCTUnwrap(AgentBrandGlyph.cline.renderBadgePng(size: 256, roundedCorners: false))
        let cl = try XCTUnwrap(decodeRgba(clineData))
        // Top antenna dot centered at (12.054, 2.779) -> y = 256 * (0.24 + 0.52 * 2.779/24) = ~77 -> bright amber (#FBBF24)
        let antennaIdx = (77 * 256 + 128) * 4
        XCTAssertGreaterThan(cl.pixels[antennaIdx], 210, "Cline top antenna dot layer must render in amber")
        // Left eye cutout centered at (8.265, 13.87) -> x = 256 * (0.24 + 0.52 * 8.265/24) = ~107, y = ~138 -> dark cutout
        let leftEyeIdx = (138 * 256 + 107) * 4
        XCTAssertLessThan(cl.pixels[leftEyeIdx], 100, "Cline left eye cutout must stay dark under even-odd fill")
    }

    func testResolveAndShortTagDistinguishCursorVsGrokBuildAndCustom() {
        XCTAssertEqual(
            AgentBrandGlyph.resolve(agentRaw: "grok", surfaceRaw: "ide", harnessName: "Cursor"),
            .cursor
        )
        XCTAssertEqual(
            AgentBrandGlyph.resolve(agentRaw: "grok", surfaceRaw: "desktop", harnessName: nil),
            .cursor
        )
        XCTAssertEqual(
            AgentBrandGlyph.resolve(agentRaw: "grok", surfaceRaw: "cli", harnessName: nil),
            .grok
        )
        XCTAssertEqual(
            AgentBrandGlyph.resolve(agentRaw: "grok", surfaceRaw: "ide", harnessName: "Grok Build"),
            .grok
        )
        XCTAssertEqual(AgentBrandGlyph.resolve(agentRaw: "antigravity"), .antigravity)
        XCTAssertEqual(AgentBrandGlyph.resolve(agentRaw: "claude"), .claude)
        XCTAssertEqual(AgentBrandGlyph.resolve(agentRaw: "codex"), .codex)
        XCTAssertEqual(AgentBrandGlyph.resolve(agentRaw: "gemini"), .gemini)
        XCTAssertEqual(AgentBrandGlyph.resolve(agentRaw: "opencode"), .opencode)
        XCTAssertEqual(AgentBrandGlyph.resolve(agentRaw: "windsurf"), .windsurf)
        XCTAssertEqual(AgentBrandGlyph.resolve(agentRaw: "cline"), .cline)
        XCTAssertNil(AgentBrandGlyph.resolve(agentRaw: "custom"))

        XCTAssertEqual(AgentBrandGlyph.fromShortTag("GK", harnessName: "Cursor"), .cursor)
        XCTAssertEqual(AgentBrandGlyph.fromShortTag("GK", harnessName: "Grok Build"), .grok)
        XCTAssertEqual(AgentBrandGlyph.fromShortTag("CL"), .claude)
        XCTAssertNil(AgentBrandGlyph.fromShortTag("RN"))
    }
}
