import SwiftUI

extension View {
    /// The system glass: Liquid Glass on iOS 26 and later, a thin material below. `tint` colours it lightly (the accent on a selected row or tile).
    @ViewBuilder
    func glass<S: Shape>(in shape: S, interactive: Bool = false, tint: Color? = nil) -> some View {
        if #available(iOS 26, *) {
            self.glassEffect(Self.glass(interactive: interactive, tint: tint), in: shape)
        } else {
            self.background(.ultraThinMaterial, in: shape)
                .background(tint ?? .clear, in: shape)
        }
    }

    @available(iOS 26, *)
    private static func glass(interactive: Bool, tint: Color?) -> Glass {
        var glass = Glass.regular
        if let tint { glass = glass.tint(tint) }
        if interactive { glass = glass.interactive() }
        return glass
    }
}

extension View {
    /// The glass behind a view that holds a text field: drawn as a sibling in the background, never as the field's own container (a glass effect around
    /// a text field hid it from accessibility and the UI tests).
    func glassBackground<S: Shape>(in shape: S) -> some View {
        background { Color.clear.glass(in: shape) }
    }
}

extension View {
    /// Glass over a solid fill of the theme's raised colour: Android's pill (#913) is a filled background, so where the glass cannot draw (the
    /// simulator's missing backdrop blur, Reduce Transparency) the field and the chips are still visibly filled, at Android's contrast.
    func filledGlass<S: Shape>(in shape: S, interactive: Bool = false) -> some View {
        modifier(FilledGlass(shape: shape, interactive: interactive))
    }

    /// `glassBackground` for a view that holds a text field, over the same solid fill.
    func filledGlassBackground<S: Shape>(in shape: S) -> some View {
        modifier(FilledGlassBackground(shape: shape))
    }
}

private struct FilledGlass<S: Shape>: ViewModifier {
    @Environment(AppModel.self) private var model
    let shape: S
    let interactive: Bool

    func body(content: Content) -> some View {
        content.background(model.theme.raised, in: shape).glass(in: shape, interactive: interactive)
    }
}

private struct FilledGlassBackground<S: Shape>: ViewModifier {
    @Environment(AppModel.self) private var model
    let shape: S

    func body(content: Content) -> some View {
        content.background { shape.fill(model.theme.raised) }.glassBackground(in: shape)
    }
}
