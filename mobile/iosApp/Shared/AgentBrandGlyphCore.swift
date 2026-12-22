// Pure CoreGraphics brand glyph vectors & badge PNG renderer (zero SwiftUI/UIKit linkage for NSE jetsam safety).
// Vector paths derived from MIT-licensed @lobehub/icons-static-svg (24x24 viewBox, even-odd per-layer fill).
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

public enum AgentBrandGlyph: String, CaseIterable, Hashable, Sendable {
    case antigravity
    case claude
    case cursor
    case grok
    case codex
    case gemini
    case opencode
    case windsurf
    case cline

    /// Maps an AgentKind raw value + optional surface/harness context to its brand glyph.
    /// Returns `nil` for custom runs so custom harnesses keep their custom short badge.
    public static func resolve(
        agentRaw: String,
        surfaceRaw: String? = nil,
        harnessName: String? = nil
    ) -> AgentBrandGlyph? {
        switch agentRaw.lowercased() {
        case "antigravity": return .antigravity
        case "claude": return .claude
        case "grok":
            if let h = harnessName?.lowercased() {
                if h.contains("cursor") { return .cursor }
                if h.contains("grok") && !h.contains("cursor") { return .grok }
            }
            if surfaceRaw?.lowercased() == "cli" { return .grok }
            return .cursor
        case "codex": return .codex
        case "gemini": return .gemini
        case "opencode": return .opencode
        case "windsurf": return .windsurf
        case "cline": return .cline
        default: return nil
        }
    }

    /// Maps a 2-letter short tag (used in Live Activity ContentState) to its brand glyph.
    public static func fromShortTag(_ tag: String, harnessName: String? = nil) -> AgentBrandGlyph? {
        switch tag.uppercased() {
        case "AG": return .antigravity
        case "CL": return .claude
        case "GK":
            if let h = harnessName?.lowercased(), h.contains("cursor") { return .cursor }
            return .grok
        case "CX": return .codex
        case "GM": return .gemini
        case "OC": return .opencode
        case "WS": return .windsurf
        case "CN": return .cline
        default: return nil
        }
    }

    /// Dark-palette WCAG AA (>= 7.6:1 on obsidian badge) brand accent hex color.
    public var accentHex: UInt32 {
        switch self {
        case .antigravity, .gemini:
            return 0x38BDF8
        case .claude:
            return 0xE89274
        case .grok, .cursor, .opencode:
            return 0xB59BFA
        case .codex, .windsurf:
            return 0x34D399
        case .cline:
            return 0xFBBF24
        }
    }

    /// Normalized sRGB components in [0, 1] for `accentHex`.
    public var accentRGB: (r: CGFloat, g: CGFloat, b: CGFloat) {
        let hex = accentHex
        return (
            r: CGFloat((hex >> 16) & 0xFF) / 255.0,
            g: CGFloat((hex >> 8) & 0xFF) / 255.0,
            b: CGFloat(hex & 0xFF) / 255.0
        )
    }

    public var layerCount: Int {
        switch self {
        case .cline: return 2
        default: return 1
        }
    }

    /// Builds CoreGraphics paths in top-down coordinates mapped into `rect` (24x24 viewBox).
    public func cgPaths(in rect: CGRect) -> [CGPath] {
        guard rect.origin.x.isFinite,
              rect.origin.y.isFinite,
              rect.size.width.isFinite,
              rect.size.height.isFinite,
              rect.size.width > 0,
              rect.size.height > 0
        else {
            return []
        }
        let side = min(rect.size.width, rect.size.height)
        let s = side / 24.0
        let ox = rect.minX + (rect.width - side) / 2.0
        let oy = rect.minY + (rect.height - side) / 2.0
        @inline(__always) func pt(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
            CGPoint(x: ox + x * s, y: oy + y * s)
        }

        switch self {
        case .antigravity:
            return [
            {
                let p = CGMutablePath()
                p.move(to: pt(21.751, 22.607))
                p.addCurve(to: pt(23.259, 21.099), control1: pt(23.091, 23.612), control2: pt(25.101, 22.942))
                p.addCurve(to: pt(12.037, 1), control1: pt(17.73, 15.74), control2: pt(18.904, 1))
                p.addCurve(to: pt(0.815, 21.1), control1: pt(5.17, 1), control2: pt(6.342, 15.74))
                p.addCurve(to: pt(2.322, 22.606), control1: pt(-1.195, 23.109), control2: pt(0.982, 23.611))
                p.addCurve(to: pt(12.037, 12.892), control1: pt(7.514, 19.089), control2: pt(7.179, 12.892))
                p.addCurve(to: pt(21.751, 22.607), control1: pt(16.894, 12.892), control2: pt(16.559, 19.089))
                p.closeSubpath()
                return p
            }()
            ]
        case .claude:
            return [
            {
                let p = CGMutablePath()
                p.move(to: pt(4.709, 15.955))
                p.addLine(to: pt(9.429, 13.308))
                p.addLine(to: pt(9.509, 13.078))
                p.addLine(to: pt(9.429, 12.95))
                p.addLine(to: pt(9.2, 12.95))
                p.addLine(to: pt(8.41, 12.902))
                p.addLine(to: pt(5.712, 12.829))
                p.addLine(to: pt(3.373, 12.732))
                p.addLine(to: pt(1.107, 12.61))
                p.addLine(to: pt(0.536, 12.489))
                p.addLine(to: pt(0, 11.784))
                p.addLine(to: pt(0.055, 11.432))
                p.addLine(to: pt(0.535, 11.111))
                p.addLine(to: pt(1.221, 11.171))
                p.addLine(to: pt(2.741, 11.274))
                p.addLine(to: pt(5.019, 11.432))
                p.addLine(to: pt(6.671, 11.529))
                p.addLine(to: pt(9.12, 11.784))
                p.addLine(to: pt(9.509, 11.784))
                p.addLine(to: pt(9.564, 11.627))
                p.addLine(to: pt(9.43, 11.529))
                p.addLine(to: pt(9.327, 11.432))
                p.addLine(to: pt(6.969, 9.836))
                p.addLine(to: pt(4.417, 8.148))
                p.addLine(to: pt(3.081, 7.176))
                p.addLine(to: pt(2.357, 6.685))
                p.addLine(to: pt(1.993, 6.223))
                p.addLine(to: pt(1.835, 5.215))
                p.addLine(to: pt(2.491, 4.493))
                p.addLine(to: pt(3.372, 4.553))
                p.addLine(to: pt(3.597, 4.614))
                p.addLine(to: pt(4.49, 5.3))
                p.addLine(to: pt(6.398, 6.776))
                p.addLine(to: pt(8.889, 8.609))
                p.addLine(to: pt(9.254, 8.913))
                p.addLine(to: pt(9.399, 8.81))
                p.addLine(to: pt(9.418, 8.737))
                p.addLine(to: pt(9.254, 8.463))
                p.addLine(to: pt(7.899, 6.017))
                p.addLine(to: pt(6.453, 3.527))
                p.addLine(to: pt(5.809, 2.495))
                p.addLine(to: pt(5.639, 1.876))
                p.addCurve(to: pt(5.535, 1.147), control1: pt(5.574, 1.638), control2: pt(5.539, 1.393))
                p.addLine(to: pt(6.283, 0.134))
                p.addLine(to: pt(6.696, 0))
                p.addLine(to: pt(7.692, 0.134))
                p.addLine(to: pt(8.112, 0.498))
                p.addLine(to: pt(8.732, 1.912))
                p.addLine(to: pt(9.734, 4.141))
                p.addLine(to: pt(11.289, 7.171))
                p.addLine(to: pt(11.745, 8.069))
                p.addLine(to: pt(11.988, 8.901))
                p.addLine(to: pt(12.079, 9.156))
                p.addLine(to: pt(12.237, 9.156))
                p.addLine(to: pt(12.237, 9.01))
                p.addLine(to: pt(12.365, 7.304))
                p.addLine(to: pt(12.602, 5.209))
                p.addLine(to: pt(12.832, 2.514))
                p.addLine(to: pt(12.912, 1.754))
                p.addLine(to: pt(13.288, 0.844))
                p.addLine(to: pt(14.035, 0.352))
                p.addLine(to: pt(14.619, 0.632))
                p.addLine(to: pt(15.099, 1.317))
                p.addLine(to: pt(15.032, 1.761))
                p.addLine(to: pt(14.746, 3.612))
                p.addLine(to: pt(14.187, 6.515))
                p.addLine(to: pt(13.823, 8.457))
                p.addLine(to: pt(14.035, 8.457))
                p.addLine(to: pt(14.278, 8.215))
                p.addLine(to: pt(15.263, 6.909))
                p.addLine(to: pt(16.915, 4.845))
                p.addLine(to: pt(17.645, 4.025))
                p.addLine(to: pt(18.495, 3.121))
                p.addLine(to: pt(19.042, 2.69))
                p.addLine(to: pt(20.075, 2.69))
                p.addLine(to: pt(20.835, 3.819))
                p.addLine(to: pt(20.495, 4.985))
                p.addLine(to: pt(19.431, 6.332))
                p.addLine(to: pt(18.55, 7.474))
                p.addLine(to: pt(17.286, 9.174))
                p.addLine(to: pt(16.496, 10.534))
                p.addLine(to: pt(16.569, 10.644))
                p.addLine(to: pt(16.757, 10.624))
                p.addLine(to: pt(19.613, 10.018))
                p.addLine(to: pt(21.156, 9.738))
                p.addLine(to: pt(22.997, 9.423))
                p.addLine(to: pt(23.83, 9.811))
                p.addLine(to: pt(23.921, 10.206))
                p.addLine(to: pt(23.593, 11.013))
                p.addLine(to: pt(21.624, 11.499))
                p.addLine(to: pt(19.315, 11.961))
                p.addLine(to: pt(15.876, 12.774))
                p.addLine(to: pt(15.834, 12.804))
                p.addLine(to: pt(15.883, 12.865))
                p.addLine(to: pt(17.432, 13.011))
                p.addLine(to: pt(18.094, 13.047))
                p.addLine(to: pt(19.716, 13.047))
                p.addLine(to: pt(22.736, 13.272))
                p.addLine(to: pt(23.526, 13.794))
                p.addLine(to: pt(24, 14.432))
                p.addLine(to: pt(23.921, 14.917))
                p.addLine(to: pt(22.706, 15.537))
                p.addLine(to: pt(21.066, 15.148))
                p.addLine(to: pt(17.237, 14.238))
                p.addLine(to: pt(15.925, 13.909))
                p.addLine(to: pt(15.743, 13.909))
                p.addLine(to: pt(15.743, 14.019))
                p.addLine(to: pt(16.836, 15.087))
                p.addLine(to: pt(18.842, 16.897))
                p.addLine(to: pt(21.351, 19.227))
                p.addLine(to: pt(21.478, 19.805))
                p.addLine(to: pt(21.156, 20.26))
                p.addLine(to: pt(20.816, 20.211))
                p.addLine(to: pt(18.611, 18.554))
                p.addLine(to: pt(17.76, 17.807))
                p.addLine(to: pt(15.834, 16.187))
                p.addLine(to: pt(15.706, 16.187))
                p.addLine(to: pt(15.706, 16.357))
                p.addLine(to: pt(16.15, 17.006))
                p.addLine(to: pt(18.495, 20.527))
                p.addLine(to: pt(18.617, 21.607))
                p.addLine(to: pt(18.447, 21.96))
                p.addLine(to: pt(17.839, 22.173))
                p.addLine(to: pt(17.171, 22.051))
                p.addLine(to: pt(15.797, 20.126))
                p.addLine(to: pt(14.382, 17.959))
                p.addLine(to: pt(13.239, 16.016))
                p.addLine(to: pt(13.099, 16.096))
                p.addLine(to: pt(12.425, 23.35))
                p.addLine(to: pt(12.109, 23.72))
                p.addLine(to: pt(11.38, 24))
                p.addLine(to: pt(10.773, 23.539))
                p.addLine(to: pt(10.451, 22.792))
                p.addLine(to: pt(10.773, 21.316))
                p.addLine(to: pt(11.162, 19.392))
                p.addLine(to: pt(11.477, 17.862))
                p.addLine(to: pt(11.763, 15.962))
                p.addLine(to: pt(11.933, 15.33))
                p.addLine(to: pt(11.921, 15.288))
                p.addLine(to: pt(11.781, 15.306))
                p.addLine(to: pt(10.347, 17.273))
                p.addLine(to: pt(8.167, 20.218))
                p.addLine(to: pt(6.441, 22.063))
                p.addLine(to: pt(6.027, 22.227))
                p.addLine(to: pt(5.31, 21.857))
                p.addLine(to: pt(5.377, 21.195))
                p.addLine(to: pt(5.778, 20.606))
                p.addLine(to: pt(8.166, 17.57))
                p.addLine(to: pt(9.606, 15.688))
                p.addLine(to: pt(10.536, 14.602))
                p.addLine(to: pt(10.53, 14.444))
                p.addLine(to: pt(10.475, 14.444))
                p.addLine(to: pt(4.132, 18.56))
                p.addLine(to: pt(3.002, 18.706))
                p.addLine(to: pt(2.515, 18.25))
                p.addLine(to: pt(2.576, 17.504))
                p.addLine(to: pt(2.807, 17.261))
                p.addLine(to: pt(4.715, 15.949))
                p.addLine(to: pt(4.709, 15.955))
                p.closeSubpath()
                return p
            }()
            ]
        case .cursor:
            return [
            {
                let p = CGMutablePath()
                p.move(to: pt(22.106, 5.68))
                p.addLine(to: pt(12.5, 0.135))
                p.addCurve(to: pt(11.502, 0.135), control1: pt(12.191, -0.043), control2: pt(11.811, -0.043))
                p.addLine(to: pt(1.893, 5.68))
                p.addCurve(to: pt(1.474, 6.406), control1: pt(1.634, 5.83), control2: pt(1.474, 6.107))
                p.addLine(to: pt(1.474, 17.592))
                p.addCurve(to: pt(1.894, 18.319), control1: pt(1.474, 17.892), control2: pt(1.634, 18.169))
                p.addLine(to: pt(11.501, 23.866))
                p.addCurve(to: pt(12.499, 23.866), control1: pt(11.81, 24.044), control2: pt(12.19, 24.044))
                p.addLine(to: pt(22.107, 18.319))
                p.addCurve(to: pt(22.527, 17.592), control1: pt(22.367, 18.169), control2: pt(22.527, 17.892))
                p.addLine(to: pt(22.527, 6.407))
                p.addCurve(to: pt(22.107, 5.681), control1: pt(22.526, 6.107), control2: pt(22.366, 5.831))
                p.closeSubpath()
                p.move(to: pt(21.503, 6.856))
                p.addLine(to: pt(12.228, 22.92))
                p.addCurve(to: pt(12, 22.859), control1: pt(12.165, 23.028), control2: pt(12, 22.984))
                p.addLine(to: pt(12, 12.34))
                p.addCurve(to: pt(11.705, 11.83), control1: pt(12, 12.13), control2: pt(11.887, 11.935))
                p.addLine(to: pt(2.595, 6.57))
                p.addCurve(to: pt(2.657, 6.342), control1: pt(2.488, 6.508), control2: pt(2.532, 6.342))
                p.addLine(to: pt(21.207, 6.342))
                p.addCurve(to: pt(21.503, 6.856), control1: pt(21.471, 6.342), control2: pt(21.635, 6.628))
                p.closeSubpath()
                return p
            }()
            ]
        case .grok:
            return [
            {
                let p = CGMutablePath()
                p.move(to: pt(9.27, 15.29))
                p.addLine(to: pt(17.248, 9.393))
                p.addCurve(to: pt(18.385, 9.665), control1: pt(17.639, 9.103), control2: pt(18.198, 9.216))
                p.addCurve(to: pt(16.975, 16.834), control1: pt(19.365, 12.034), control2: pt(18.927, 14.88))
                p.addCurve(to: pt(9.826, 18.24), control1: pt(15.024, 18.788), control2: pt(12.308, 19.216))
                p.addLine(to: pt(7.115, 19.497))
                p.addCurve(to: pt(18.677, 18.544), control1: pt(11.004, 22.158), control2: pt(15.726, 21.5))
                p.addCurve(to: pt(21.065, 10.124), control1: pt(21.018, 16.2), control2: pt(21.743, 13.005))
                p.addLine(to: pt(21.071, 10.131))
                p.addCurve(to: pt(23.821, 0.748), control1: pt(20.088, 5.899), control2: pt(21.313, 4.207))
                p.addCurve(to: pt(24, 0.5), control1: pt(23.881, 0.666), control2: pt(23.941, 0.584))
                p.addLine(to: pt(20.699, 3.805))
                p.addLine(to: pt(20.699, 3.795))
                p.addLine(to: pt(9.267, 15.292))
                p.move(to: pt(7.623, 16.723))
                p.addCurve(to: pt(7.694, 7.539), control1: pt(4.831, 14.053), control2: pt(5.313, 9.922))
                p.addCurve(to: pt(14.86, 6.114), control1: pt(9.455, 5.776), control2: pt(12.341, 5.056))
                p.addLine(to: pt(17.565, 4.864))
                p.addCurve(to: pt(15.736, 3.864), control1: pt(17.003, 4.45), control2: pt(16.388, 4.114))
                p.addCurve(to: pt(5.984, 5.83), control1: pt(12.386, 2.493), control2: pt(8.541, 3.268))
                p.addCurve(to: pt(4.022, 15.594), control1: pt(3.451, 8.366), control2: pt(2.654, 12.266))
                p.addCurve(to: pt(1.682, 21.616), control1: pt(5.044, 18.081), control2: pt(3.369, 19.84))
                p.addCurve(to: pt(0, 23.541), control1: pt(1.083, 22.246), control2: pt(0.483, 22.875))
                p.addLine(to: pt(7.62, 16.726))
                return p
            }()
            ]
        case .codex:
            return [
            {
                let p = CGMutablePath()
                p.move(to: pt(9.205, 8.658))
                p.addLine(to: pt(9.205, 6.398))
                p.addCurve(to: pt(9.443, 5.97), control1: pt(9.205, 6.208), control2: pt(9.277, 6.065))
                p.addLine(to: pt(13.986, 3.354))
                p.addCurve(to: pt(16.103, 2.831), control1: pt(14.605, 2.997), control2: pt(15.342, 2.831))
                p.addCurve(to: pt(20.765, 7.397), control1: pt(18.957, 2.831), control2: pt(20.765, 5.043))
                p.addCurve(to: pt(20.741, 7.944), control1: pt(20.765, 7.564), control2: pt(20.765, 7.754))
                p.addLine(to: pt(16.031, 5.185))
                p.addCurve(to: pt(15.175, 5.185), control1: pt(15.77, 5.019), control2: pt(15.436, 5.019))
                p.addLine(to: pt(9.205, 8.658))
                p.closeSubpath()
                p.move(to: pt(19.814, 17.458))
                p.addLine(to: pt(19.814, 12.06))
                p.addCurve(to: pt(19.385, 11.323), control1: pt(19.814, 11.727), control2: pt(19.671, 11.49))
                p.addLine(to: pt(13.415, 7.85))
                p.addLine(to: pt(15.365, 6.732))
                p.addCurve(to: pt(15.841, 6.732), control1: pt(15.509, 6.637), control2: pt(15.697, 6.637))
                p.addLine(to: pt(20.384, 9.349))
                p.addCurve(to: pt(22.573, 13.297), control1: pt(21.693, 10.109), control2: pt(22.573, 11.727))
                p.addCurve(to: pt(19.813, 17.46), control1: pt(22.573, 15.105), control2: pt(21.503, 16.77))
                p.closeSubpath()
                p.move(to: pt(7.802, 12.703))
                p.addLine(to: pt(5.852, 11.561))
                p.addCurve(to: pt(5.613, 11.133), control1: pt(5.685, 11.466), control2: pt(5.613, 11.323))
                p.addLine(to: pt(5.613, 5.899))
                p.addCurve(to: pt(10.204, 1.427), control1: pt(5.613, 3.354), control2: pt(7.563, 1.427))
                p.addCurve(to: pt(12.916, 2.355), control1: pt(11.204, 1.427), control2: pt(12.131, 1.76))
                p.addLine(to: pt(8.23, 5.067))
                p.addCurve(to: pt(7.802, 5.804), control1: pt(7.945, 5.233), control2: pt(7.802, 5.471))
                p.addLine(to: pt(7.802, 12.702))
                p.closeSubpath()
                p.move(to: pt(12, 15.128))
                p.addLine(to: pt(9.205, 13.558))
                p.addLine(to: pt(9.205, 10.228))
                p.addLine(to: pt(12, 8.658))
                p.addLine(to: pt(14.795, 10.228))
                p.addLine(to: pt(14.795, 13.558))
                p.addLine(to: pt(12, 15.128))
                p.closeSubpath()
                p.move(to: pt(13.796, 22.358))
                p.addCurve(to: pt(11.084, 21.431), control1: pt(12.796, 22.358), control2: pt(11.869, 22.026))
                p.addLine(to: pt(15.77, 18.719))
                p.addCurve(to: pt(16.198, 17.982), control1: pt(16.055, 18.553), control2: pt(16.198, 18.315))
                p.addLine(to: pt(16.198, 11.084))
                p.addLine(to: pt(18.172, 12.226))
                p.addCurve(to: pt(18.41, 12.654), control1: pt(18.339, 12.321), control2: pt(18.41, 12.464))
                p.addLine(to: pt(18.41, 17.887))
                p.addCurve(to: pt(13.796, 22.359), control1: pt(18.41, 20.432), control2: pt(16.436, 22.359))
                p.closeSubpath()
                p.move(to: pt(8.159, 17.055))
                p.addLine(to: pt(3.615, 14.438))
                p.addCurve(to: pt(1.427, 10.49), control1: pt(2.307, 13.677), control2: pt(1.427, 12.06))
                p.addCurve(to: pt(4.21, 6.327), control1: pt(1.421, 8.665), control2: pt(2.521, 7.019))
                p.addLine(to: pt(4.21, 11.75))
                p.addCurve(to: pt(4.638, 12.488), control1: pt(4.21, 12.083), control2: pt(4.353, 12.321))
                p.addLine(to: pt(10.585, 15.937))
                p.addLine(to: pt(8.635, 17.055))
                p.addCurve(to: pt(8.159, 17.055), control1: pt(8.491, 17.15), control2: pt(8.303, 17.15))
                p.closeSubpath()
                p.move(to: pt(7.897, 20.955))
                p.addCurve(to: pt(3.235, 16.436), control1: pt(5.209, 20.955), control2: pt(3.235, 18.934))
                p.addCurve(to: pt(3.282, 15.866), control1: pt(3.235, 16.246), control2: pt(3.259, 16.056))
                p.addLine(to: pt(7.968, 18.576))
                p.addCurve(to: pt(8.824, 18.576), control1: pt(8.254, 18.743), control2: pt(8.539, 18.743))
                p.addLine(to: pt(14.794, 15.128))
                p.addLine(to: pt(14.794, 17.388))
                p.addCurve(to: pt(14.557, 17.816), control1: pt(14.794, 17.578), control2: pt(14.724, 17.721))
                p.addLine(to: pt(10.014, 20.432))
                p.addCurve(to: pt(7.897, 20.955), control1: pt(9.395, 20.789), control2: pt(8.658, 20.955))
                p.closeSubpath()
                p.move(to: pt(13.796, 23.785))
                p.addCurve(to: pt(19.623, 19.029), control1: pt(16.622, 23.785), control2: pt(19.057, 21.797))
                p.addCurve(to: pt(24, 13.296), control1: pt(22.287, 18.339), control2: pt(24, 15.84))
                p.addCurve(to: pt(22.002, 8.848), control1: pt(24, 11.631), control2: pt(23.287, 10.014))
                p.addCurve(to: pt(22.192, 7.35), control1: pt(22.121, 8.348), control2: pt(22.192, 7.849))
                p.addCurve(to: pt(16.246, 1.403), control1: pt(22.192, 3.949), control2: pt(19.433, 1.403))
                p.addCurve(to: pt(14.366, 1.713), control1: pt(15.604, 1.403), control2: pt(14.986, 1.498))
                p.addCurve(to: pt(10.205, 0), control1: pt(13.256, 0.62), control2: pt(11.763, 0.006))
                p.addCurve(to: pt(4.378, 4.757), control1: pt(7.379, 0), control2: pt(4.943, 1.988))
                p.addCurve(to: pt(0, 10.49), control1: pt(1.713, 5.447), control2: pt(0, 7.945))
                p.addCurve(to: pt(1.998, 14.938), control1: pt(0, 12.156), control2: pt(0.713, 13.773))
                p.addCurve(to: pt(1.808, 16.437), control1: pt(1.879, 15.438), control2: pt(1.808, 15.938))
                p.addCurve(to: pt(7.754, 22.383), control1: pt(1.808, 19.838), control2: pt(4.567, 22.383))
                p.addCurve(to: pt(9.634, 22.074), control1: pt(8.396, 22.383), control2: pt(9.014, 22.288))
                p.addCurve(to: pt(13.796, 23.787), control1: pt(10.744, 23.167), control2: pt(12.238, 23.782))
                p.closeSubpath()
                return p
            }()
            ]
        case .gemini:
            return [
            {
                let p = CGMutablePath()
                p.move(to: pt(20.616, 10.835))
                p.addCurve(to: pt(16.166, 7.834), control1: pt(18.955, 10.128), control2: pt(17.444, 9.109))
                p.addCurve(to: pt(12.488, 1.382), control1: pt(14.386, 6.05), control2: pt(13.116, 3.822))
                p.addCurve(to: pt(12, 1.003), control1: pt(12.431, 1.159), control2: pt(12.231, 1.003))
                p.addCurve(to: pt(11.513, 1.382), control1: pt(11.77, 1.003), control2: pt(11.57, 1.159))
                p.addCurve(to: pt(7.834, 7.834), control1: pt(10.884, 3.822), control2: pt(9.614, 6.05))
                p.addCurve(to: pt(3.384, 10.835), control1: pt(6.556, 9.109), control2: pt(5.045, 10.128))
                p.addCurve(to: pt(1.382, 11.513), control1: pt(2.734, 11.115), control2: pt(2.066, 11.34))
                p.addCurve(to: pt(1, 12.001), control1: pt(1.158, 11.568), control2: pt(1, 11.769))
                p.addCurve(to: pt(1.382, 12.488), control1: pt(1, 12.232), control2: pt(1.158, 12.433))
                p.addCurve(to: pt(3.384, 13.165), control1: pt(2.066, 12.66), control2: pt(2.732, 12.885))
                p.addCurve(to: pt(7.834, 16.166), control1: pt(5.045, 13.872), control2: pt(6.556, 14.891))
                p.addCurve(to: pt(11.513, 22.619), control1: pt(9.615, 17.95), control2: pt(10.885, 20.178))
                p.addCurve(to: pt(12, 23.001), control1: pt(11.568, 22.843), control2: pt(11.769, 23.001))
                p.addCurve(to: pt(12.488, 22.619), control1: pt(12.232, 23.001), control2: pt(12.433, 22.843))
                p.addCurve(to: pt(13.165, 20.616), control1: pt(12.66, 21.934), control2: pt(12.885, 21.268))
                p.addCurve(to: pt(16.166, 16.166), control1: pt(13.872, 18.955), control2: pt(14.891, 17.444))
                p.addCurve(to: pt(22.619, 12.488), control1: pt(17.95, 14.386), control2: pt(20.178, 13.116))
                p.addCurve(to: pt(22.998, 12), control1: pt(22.842, 12.431), control2: pt(22.998, 12.231))
                p.addCurve(to: pt(22.619, 11.513), control1: pt(22.998, 11.77), control2: pt(22.842, 11.57))
                p.addCurve(to: pt(20.616, 10.835), control1: pt(21.934, 11.341), control2: pt(21.265, 11.114))
                p.closeSubpath()
                return p
            }()
            ]
        case .opencode:
            return [
            {
                let p = CGMutablePath()
                p.move(to: pt(16, 6))
                p.addLine(to: pt(8, 6))
                p.addLine(to: pt(8, 18))
                p.addLine(to: pt(16, 18))
                p.addLine(to: pt(16, 6))
                p.closeSubpath()
                p.move(to: pt(20, 22))
                p.addLine(to: pt(4, 22))
                p.addLine(to: pt(4, 2))
                p.addLine(to: pt(20, 2))
                p.addLine(to: pt(20, 22))
                p.closeSubpath()
                return p
            }()
            ]
        case .windsurf:
            return [
            {
                let p = CGMutablePath()
                p.move(to: pt(23.78, 5.004))
                p.addLine(to: pt(23.552, 5.004))
                p.addCurve(to: pt(22.007, 5.65), control1: pt(22.972, 5.006), control2: pt(22.416, 5.238))
                p.addCurve(to: pt(21.372, 7.2), control1: pt(21.598, 6.062), control2: pt(21.37, 6.62))
                p.addLine(to: pt(21.372, 12.112))
                p.addCurve(to: pt(19.612, 13.887), control1: pt(21.372, 13.092), control2: pt(20.568, 13.887))
                p.addCurve(to: pt(18.14, 13.114), control1: pt(19.025, 13.882), control2: pt(18.477, 13.594))
                p.addLine(to: pt(13.168, 5.95))
                p.addCurve(to: pt(11.358, 5), control1: pt(12.758, 5.355), control2: pt(12.081, 5))
                p.addCurve(to: pt(9.204, 7.173), control1: pt(10.224, 5), control2: pt(9.204, 5.972))
                p.addLine(to: pt(9.204, 12.113))
                p.addCurve(to: pt(7.444, 13.888), control1: pt(9.204, 13.093), control2: pt(8.407, 13.888))
                p.addCurve(to: pt(5.972, 13.115), control1: pt(6.874, 13.888), control2: pt(6.308, 13.599))
                p.addLine(to: pt(0.408, 5.098))
                p.addCurve(to: pt(0, 5.228), control1: pt(0.282, 4.918), control2: pt(0, 5.007))
                p.addLine(to: pt(0, 9.512))
                p.addCurve(to: pt(0.188, 10.116), control1: pt(0, 9.728), control2: pt(0.066, 9.938))
                p.addLine(to: pt(5.663, 18.005))
                p.addCurve(to: pt(7.014, 18.943), control1: pt(5.987, 18.471), control2: pt(6.463, 18.817))
                p.addCurve(to: pt(9.659, 16.826), control1: pt(8.391, 19.259), control2: pt(9.659, 18.189))
                p.addLine(to: pt(9.659, 11.89))
                p.addCurve(to: pt(11.419, 10.115), control1: pt(9.659, 10.91), control2: pt(10.446, 10.115))
                p.addLine(to: pt(11.421, 10.115))
                p.addCurve(to: pt(12.893, 10.888), control1: pt(12.007, 10.115), control2: pt(12.556, 10.403))
                p.addLine(to: pt(17.865, 18.051))
                p.addCurve(to: pt(19.675, 19.001), control1: pt(18.27, 18.653), control2: pt(18.95, 19.01))
                p.addCurve(to: pt(21.826, 16.828), control1: pt(20.833, 19.001), control2: pt(21.826, 18.028))
                p.addLine(to: pt(21.826, 11.889))
                p.addCurve(to: pt(23.586, 10.114), control1: pt(21.826, 10.909), control2: pt(22.613, 10.114))
                p.addLine(to: pt(23.78, 10.114))
                p.addCurve(to: pt(24, 9.892), control1: pt(23.902, 10.114), control2: pt(24, 10.014))
                p.addLine(to: pt(24, 5.225))
                p.addCurve(to: pt(23.936, 5.068), control1: pt(24, 5.166), control2: pt(23.977, 5.11))
                p.addCurve(to: pt(23.78, 5.003), control1: pt(23.895, 5.027), control2: pt(23.839, 5.003))
                p.closeSubpath()
                return p
            }()
            ]
        case .cline:
            return [
            {
                let p = CGMutablePath()
                p.move(to: pt(17.035, 3.991))
                p.addCurve(to: pt(22.015, 8.994), control1: pt(19.785, 3.991), control2: pt(22.015, 6.231))
                p.addLine(to: pt(22.015, 10.661))
                p.addLine(to: pt(23.465, 13.557))
                p.addCurve(to: pt(23.463, 14.466), control1: pt(23.608, 13.843), control2: pt(23.608, 14.18))
                p.addLine(to: pt(22.015, 17.33))
                p.addLine(to: pt(22.015, 18.998))
                p.addCurve(to: pt(17.035, 24), control1: pt(22.015, 21.76), control2: pt(19.785, 24))
                p.addLine(to: pt(7.074, 24))
                p.addCurve(to: pt(2.094, 18.998), control1: pt(4.323, 24), control2: pt(2.094, 21.76))
                p.addLine(to: pt(2.094, 17.33))
                p.addLine(to: pt(0.614, 14.475))
                p.addCurve(to: pt(0.611, 13.548), control1: pt(0.463, 14.185), control2: pt(0.462, 13.839))
                p.addLine(to: pt(2.093, 10.661))
                p.addLine(to: pt(2.093, 8.994))
                p.addCurve(to: pt(7.073, 3.991), control1: pt(2.093, 6.231), control2: pt(4.323, 3.991))
                p.addLine(to: pt(17.035, 3.991))
                p.closeSubpath()
                p.move(to: pt(8.265, 9.6))
                p.addCurve(to: pt(5.991, 11.874), control1: pt(7.009, 9.6), control2: pt(5.991, 10.618))
                p.addLine(to: pt(5.991, 15.916))
                p.addCurve(to: pt(8.264, 18.142), control1: pt(6.017, 17.153), control2: pt(7.027, 18.142))
                p.addCurve(to: pt(10.538, 15.916), control1: pt(9.502, 18.142), control2: pt(10.512, 17.153))
                p.addLine(to: pt(10.538, 11.874))
                p.addCurve(to: pt(8.265, 9.6), control1: pt(10.538, 10.618), control2: pt(9.521, 9.601))
                p.closeSubpath()
                p.move(to: pt(15.591, 9.6))
                p.addCurve(to: pt(13.317, 11.874), control1: pt(14.335, 9.6), control2: pt(13.317, 10.618))
                p.addLine(to: pt(13.317, 15.916))
                p.addCurve(to: pt(15.591, 18.19), control1: pt(13.317, 17.172), control2: pt(14.335, 18.19))
                p.addCurve(to: pt(17.865, 15.916), control1: pt(16.847, 18.19), control2: pt(17.865, 17.172))
                p.addLine(to: pt(17.865, 11.874))
                p.addCurve(to: pt(17.199, 10.266), control1: pt(17.865, 11.271), control2: pt(17.625, 10.692))
                p.addCurve(to: pt(15.59, 9.6), control1: pt(16.772, 9.839), control2: pt(16.193, 9.6))
                p.closeSubpath()
                return p
            }(),
            {
                let p = CGMutablePath()
                p.move(to: pt(12.054, 5.558))
                p.addCurve(to: pt(14.833, 2.779), control1: pt(13.589, 5.558), control2: pt(14.833, 4.314))
                p.addCurve(to: pt(12.054, 0), control1: pt(14.833, 1.244), control2: pt(13.589, 0))
                p.addCurve(to: pt(9.275, 2.779), control1: pt(10.519, 0), control2: pt(9.275, 1.244))
                p.addCurve(to: pt(12.054, 5.558), control1: pt(9.275, 4.314), control2: pt(10.519, 5.558))
                p.closeSubpath()
                return p
            }()
            ]
        }
    }

    /// Renders a crisp RGBA obsidian badge PNG with brand accent wash, 1px specular rim,
    /// Y-flipped top-down vector projection, and per-layer even-odd fill (keeping cutouts open).
    public func renderBadgePng(size: Int = 128, roundedCorners: Bool = true) -> Data? {
        guard size > 0, size <= 4096 else { return nil }
        let px = CGFloat(size)
        let cs = CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB()

        func makeColor(_ hex: UInt32, alpha: CGFloat = 1.0) -> CGColor? {
            let r = CGFloat((hex >> 16) & 0xFF) / 255.0
            let g = CGFloat((hex >> 8) & 0xFF) / 255.0
            let b = CGFloat(hex & 0xFF) / 255.0
            return CGColor(colorSpace: cs, components: [r, g, b, alpha])
        }

        guard let bgTop = makeColor(0x181E27),
              let bgBottom = makeColor(0x0E1218),
              let accentWashStart = makeColor(accentHex, alpha: 0.18),
              let accentWashEnd = makeColor(accentHex, alpha: 0.0),
              let glyphFill = makeColor(accentHex, alpha: 1.0),
              let rimStroke = makeColor(0xFFFFFF, alpha: 0.14),
              let bgGrad = CGGradient(
                  colorsSpace: cs,
                  colors: [bgTop, bgBottom] as CFArray,
                  locations: [0.0, 1.0]
              ),
              let accentWash = CGGradient(
                  colorsSpace: cs,
                  colors: [accentWashStart, accentWashEnd] as CFArray,
                  locations: [0.0, 1.0]
              ),
              let ctx = CGContext(
                  data: nil,
                  width: size,
                  height: size,
                  bitsPerComponent: 8,
                  bytesPerRow: 0,
                  space: cs,
                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
              )
        else {
            return nil
        }

        ctx.setAllowsAntialiasing(true)
        ctx.setShouldAntialias(true)

        let bounds = CGRect(x: 0, y: 0, width: px, height: px)
        let cornerRadius = px * 0.22
        let badgePath: CGPath = roundedCorners
            ? CGPath(roundedRect: bounds, cornerWidth: cornerRadius, cornerHeight: cornerRadius, transform: nil)
            : CGPath(rect: bounds, transform: nil)

        ctx.saveGState()
        ctx.addPath(badgePath)
        ctx.clip()

        // 1. Obsidian badge gradient (#181E27 top -> #0E1218 bottom in unflipped CG coordinates)
        ctx.drawLinearGradient(
            bgGrad,
            start: CGPoint(x: px * 0.25, y: px),
            end: CGPoint(x: px * 0.75, y: 0),
            options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
        )

        // 2. Subtle 18% brand accent radial wash
        let center = CGPoint(x: px * 0.5, y: px * 0.5)
        ctx.drawRadialGradient(
            accentWash,
            startCenter: center,
            startRadius: 0,
            endCenter: center,
            endRadius: px * 0.52,
            options: []
        )

        // 3. Flip Y-axis for top-down 24x24 SVG glyph paths + per-layer .evenOdd fill
        ctx.saveGState()
        ctx.translateBy(x: 0, y: px)
        ctx.scaleBy(x: 1, y: -1)
        let glyphSide = px * 0.52
        let glyphOffset = (px - glyphSide) / 2.0
        let glyphRect = CGRect(x: glyphOffset, y: glyphOffset, width: glyphSide, height: glyphSide)
        ctx.setFillColor(glyphFill)
        for path in cgPaths(in: glyphRect) {
            ctx.addPath(path)
            ctx.fillPath(using: .evenOdd)
        }
        ctx.restoreGState()

        // 4. Crisp 1px #FFFFFF @ 0.14 inset specular rim
        if px >= 2.0 {
            let rimRect = bounds.insetBy(dx: 0.5, dy: 0.5)
            let rimCorner = min(max(0, cornerRadius - 0.5), min(rimRect.width, rimRect.height) / 2.0)
            let rimPath: CGPath = roundedCorners
                ? CGPath(
                    roundedRect: rimRect,
                    cornerWidth: rimCorner,
                    cornerHeight: rimCorner,
                    transform: nil
                )
                : CGPath(rect: rimRect, transform: nil)
            ctx.addPath(rimPath)
            ctx.setStrokeColor(rimStroke)
            ctx.setLineWidth(1.0)
            ctx.strokePath()
        }

        ctx.restoreGState()

        guard let cgImage = ctx.makeImage() else { return nil }
        let data = NSMutableData()
        guard let dest = CGImageDestinationCreateWithData(
            data,
            UTType.png.identifier as CFString,
            1,
            nil
        ) else {
            return nil
        }
        CGImageDestinationAddImage(dest, cgImage, nil)
        guard CGImageDestinationFinalize(dest) else { return nil }
        return data as Data
    }
}
