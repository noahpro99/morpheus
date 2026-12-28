import SwiftUI

extension Color {
    /// A colour of the shared theme: `0xRRGGBB` (what ffi sends, as Android reads it) or `0xRRGGBBAA`
    /// (literals here that need alpha). A value above 0xFFFFFF carries its alpha in the low byte.
    init(rgb: UInt32) {
        if rgb > 0xFFFFFF {
            self.init(
                red: Double((rgb >> 24) & 0xFF) / 255,
                green: Double((rgb >> 16) & 0xFF) / 255,
                blue: Double((rgb >> 8) & 0xFF) / 255,
                opacity: Double(rgb & 0xFF) / 255
            )
        } else {
            self.init(
                red: Double((rgb >> 16) & 0xFF) / 255,
                green: Double((rgb >> 8) & 0xFF) / 255,
                blue: Double(rgb & 0xFF) / 255
            )
        }
    }
}

/// The colours a screen draws with: the core's palette (view-model `theme`), never made up here.
/// Text on a fill uses the core's `on_*` colours.
struct Theme {
    var background = Color(rgb: 0x1E1F22FF)
    var surface = Color(rgb: 0x313338FF)
    var raised = Color(rgb: 0x2B2D31FF)
    var text = Color(rgb: 0xE6E8EEFF)
    var muted = Color(rgb: 0x8A90A2FF)
    var accent = Color(rgb: 0x7C8CFFFF)
    var onAccent = Color(rgb: 0xFFFFFFFF)
    var accentSolid = Color(rgb: 0x4B5CE6FF)
    var onAccentSolid = Color(rgb: 0xFFFFFFFF)
    var danger = Color(rgb: 0xFF6B6BFF)
    var onDanger = Color(rgb: 0xFFFFFFFF)
    /// The rail call badge disc (#1067): green when you are in the call (the core's call green), the desktop's fixed black otherwise, each with the ink that reads on it.
    let callGreen: (fill: Color, ink: Color) = (Color(rgb: 0x23A559), Color(rgb: onColour(rgb: 0x23A559)))
    let callIdle: (fill: Color, ink: Color) = (Color(rgb: 0x000000), Color(rgb: onColour(rgb: 0x000000)))
    /// The (fill, ink) pairs a name with no picture is drawn on: the six primary, secondary and tertiary pairs of the core's material scheme, as
    /// Android's `avatarColours` (Avatar.kt) picks them. One person, one colour, in every place and theme.
    var avatarPairs: [(fill: Color, ink: Color)] = [(Color(rgb: 0x4B5CE6FF), Color(rgb: 0xFFFFFFFF))]

    init() {}

    init(_ palette: PaletteItem) {
        background = Color(rgb: palette.background)
        surface = Color(rgb: palette.surface)
        raised = Color(rgb: palette.raised)
        text = Color(rgb: palette.text)
        muted = Color(rgb: palette.muted)
        accent = Color(rgb: palette.accent)
        onAccent = Color(rgb: palette.onAccent)
        accentSolid = Color(rgb: palette.accentSolid)
        onAccentSolid = Color(rgb: palette.onAccentSolid)
        danger = Color(rgb: palette.danger)
        onDanger = Color(rgb: palette.onDanger)
        let m = palette.material
        avatarPairs = [(m.primary, m.onPrimary), (m.primaryContainer, m.onPrimaryContainer), (m.secondary, m.onSecondary),
                       (m.secondaryContainer, m.onSecondaryContainer), (m.tertiary, m.onTertiary), (m.tertiaryContainer, m.onTertiaryContainer)]
            .map { (Color(rgb: $0.0), Color(rgb: $0.1)) }
    }
}
