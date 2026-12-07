import SwiftUI

extension Color {
    /// A colour of the shared theme, `0xRRGGBBAA`.
    init(rgb: UInt32) {
        self.init(
            red: Double((rgb >> 24) & 0xFF) / 255,
            green: Double((rgb >> 16) & 0xFF) / 255,
            blue: Double((rgb >> 8) & 0xFF) / 255,
            opacity: Double(rgb & 0xFF) / 255
        )
    }
}

/// The colours a screen draws with: the core's palette (view-model `theme`), never made up here.
/// Text on a fill uses the core's `on_*` colours.
struct Theme {
    var background = Color(rgb: 0x1E1F22FF)
    var surface = Color(rgb: 0x313338FF)
    var raised = Color(rgb: 0x2B2D31FF)
    var text = Color.primary
    var muted = Color.secondary
    var accent = Color.accentColor
    var onAccent = Color.white
    var accentSolid = Color.accentColor
    var onAccentSolid = Color.white
    var danger = Color.red
    var onDanger = Color.white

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
    }
}
