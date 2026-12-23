import SwiftUI

// The only file that asks for the macOS version. Liquid Glass is for the message field, Send and the floating
// panel; everything else is a standard control and gets its look from the system.

extension View {
    /// Pins a bar to the bottom of a scroll view. From macOS 26 the system fades content under it.
    @ViewBuilder
    func floatingBar(@ViewBuilder _ bar: () -> some View) -> some View {
        if #available(macOS 26.0, *) {
            safeAreaBar(edge: .bottom, spacing: 0) { bar() }
        } else {
            safeAreaInset(edge: .bottom, spacing: 0) {
                bar().frame(maxWidth: .infinity)
                    .background(.bar, ignoresSafeAreaEdges: .bottom)
            }
        }
    }

    /// Send, next to the glass message field.
    @ViewBuilder
    func sendButtonStyle() -> some View {
        if #available(macOS 26.0, *) {
            buttonStyle(.glassProminent).tint(Theme.action)
        } else {
            buttonStyle(.borderedProminent).buttonBorderShape(.capsule).tint(Theme.action)
        }
    }

    /// Glass for a floating control that is not a button.
    @ViewBuilder
    func floatingGlass<S: InsettableShape>(in shape: S) -> some View {
        if #available(macOS 26.0, *) {
            glassEffect(.regular, in: shape)
        } else {
            background(.regularMaterial, in: shape)
                .overlay { shape.strokeBorder(.separator, lineWidth: 0.5) }
        }
    }

    /// Glass under a list of text. Mostly the window colour, because anything can be behind it.
    @ViewBuilder
    func readableGlass<S: InsettableShape>(in shape: S) -> some View {
        if #available(macOS 26.0, *) {
            background(Color(nsColor: .windowBackgroundColor).opacity(0.8), in: shape)
                .glassEffect(.regular, in: shape)
        } else {
            background(.thickMaterial, in: shape)
                .overlay { shape.strokeBorder(.separator, lineWidth: 0.5) }
        }
    }

    /// Allow and the other primary buttons in the panel and the decision bar. No glass there.
    func primaryButtonStyle() -> some View {
        buttonStyle(.borderedProminent).tint(Theme.action)
    }
}

extension View {
    /// The session's own title is right below the toolbar. The window keeps its name for the Window menu.
    @ViewBuilder
    func hidesToolbarTitle() -> some View {
        if #available(macOS 15.0, *) { toolbar(removing: .title) } else { self }
    }
}

/// Glass cannot sample other glass, so neighbours share a container.
struct GlassGroup<Content: View>: View {
    var spacing: CGFloat?
    @ViewBuilder var content: Content

    var body: some View {
        if #available(macOS 26.0, *) {
            GlassEffectContainer(spacing: spacing) { content }
        } else {
            content
        }
    }
}
