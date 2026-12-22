// Thin SwiftUI wrapper delegating vector geometry to pure-CoreGraphics HerdallMacCore.AgentBrandGlyph.
import HerdallMacCore
import SwiftUI

private struct AgentBrandLayerShape: Shape {
    let glyph: AgentBrandGlyph
    let layerIndex: Int

    func path(in rect: CGRect) -> Path {
        let layers = glyph.cgPaths(in: rect)
        guard layerIndex < layers.count else { return Path() }
        return Path(layers[layerIndex])
    }
}

public struct AgentBrandIconView: View {
    public let glyph: AgentBrandGlyph
    public let tint: Color
    public let size: CGFloat

    public init(glyph: AgentBrandGlyph, tint: Color, size: CGFloat = 16) {
        self.glyph = glyph
        self.tint = tint
        self.size = size
    }

    public var body: some View {
        ZStack {
            ForEach(0..<glyph.layerCount, id: \.self) { idx in
                AgentBrandLayerShape(glyph: glyph, layerIndex: idx)
                    .fill(tint, style: FillStyle(eoFill: true))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}
