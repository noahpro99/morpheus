import SwiftUI

private func opaque(_ rgb: UInt32) -> Color { Color(rgb: rgb & 0xFFFFFF) }

extension AppModel {
    /// A look chosen on the Appearance page: it stays whatever the system's light or dark does after.
    func use(_ look: Appearance) {
        themeChosen = true
        theme = Theme(look.palette)
        themeIsLight = look.palette.isLight
    }
}

/// Settings > Appearance (Android's `ThemeSettings`, #490, #879): the looks as tiles in one rounded container (Dark, Midnight, Light, the newest
/// custom look, Custom), an outline and a check on the one in use, Share theme, and the Custom panel as a bottom sheet. The rules (the row's
/// order, the history) are the core's `theme_row`.
/// Which of the page: all of it (Settings), or the first-run steps' halves: the theme row alone, the layout rows (bubbles, zoom, rail) alone.
enum AppearancePart { case all, theme, layout }

struct AppearancePage: View {
    @Environment(AppModel.self) private var model
    var part: AppearancePart = .all
    var heading: String?
    @State private var version = 0
    @State private var clock24 = false
    @State private var language = "system"
    @State private var bubbles = false
    @State private var zoom = UiZoom(percent: 100, label: "100%", factor: 1)
    @State private var leftRail = false
    @State private var custom = false

    var body: some View {
        let entries = model.morpheus.themeRowNow(materialYouAvailable: false, materialYouOn: false)
        // The page is the core's definition (#963): its sections from the top, their titles, rows, ids, labels and icons.
        let def = coreScreen("settings:Appearance")
        NativeBottomList {
            if let heading { OnboardingHeading(text: heading) }
            ForEach(def.topDown.filter { included($0.id) }, id: \.id) { section in
                switch section.id {
                case "language":
                    NativeSection(section.title) {
                        ForEach(model.morpheus.languages(), id: \.code) { choice in
                            ChoiceRow(label: choice.name, chosen: language == choice.code, identifier: "language-\(choice.code)") {
                                try? model.morpheus.setLanguage(code: choice.code)
                                language = model.morpheus.languageChoice()
                            }
                        }
                    }
                case "time":
                    NativeSection(section.title) {
                        CoreToggle(item: section.row("clock-24-hour"), isOn: $clock24)
                            .onChange(of: clock24) { _, on in try? model.morpheus.setClock24Hour(on: on) }
                    }
                case "bubbles":
                    NativeSection(section.title) {
                        CoreToggle(item: section.row("chat-bubbles"), isOn: $bubbles)
                            .onChange(of: bubbles) { _, on in try? model.morpheus.setChatBubbles(on: on) }
                    }
                case "zoom":
                    NativeSection(section.title) {
                        let value = section.row("zoom-value")
                        HStack(spacing: 12) {
                            Label(zoom.label, systemImage: CoreIcons.symbol(value.icon)).testID(value.id)
                            Spacer()
                            Button { zoom = model.morpheus.stepUiZoom(direction: -1) } label: { Image(systemName: "minus").frame(minWidth: 44, minHeight: 44) }
                                .accessibilityLabel("Zoom out").testID("zoom-out")
                            Button { zoom = model.morpheus.stepUiZoom(direction: 1) } label: { Image(systemName: "plus").frame(minWidth: 44, minHeight: 44) }
                                .accessibilityLabel("Zoom in").testID("zoom-in")
                        }
                        .buttonStyle(.borderless)
                        let reset = section.row("zoom-reset")
                        Button { zoom = model.morpheus.stepUiZoom(direction: 0) } label: { Label(reset.label, systemImage: "arrow.counterclockwise") }
                            .testID(reset.id)
                    }
                case "layout":
                    NativeSection(part == .layout ? nil : section.title) {
                        CoreToggle(item: section.row("left-rail"), isOn: $leftRail)
                            .onChange(of: leftRail) { _, on in UserDefaults.standard.set(on, forKey: "left_rail") }
                    }
                case "theme":
                    NativeSection(section.title) {
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 96), spacing: 12)], spacing: 12) {
                            ForEach(Array(entries.enumerated()), id: \.offset) { _, entry in tile(entry) }
                        }
                        .padding(.vertical, 8)
                        .testID("setting-theme")
                        if part == .all {
                            let share = section.row("theme-share")
                            ShareLink(item: model.morpheus.themeCode()) { Label(share.label, systemImage: CoreIcons.symbol(share.icon)) }
                                .testID(share.id)
                        }
                    }
                    .id(version)
                default: EmptyView()
                }
            }
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        // A theme tile that is added, or picked (its ring and tick), eases (#1029).
        .eases(entries.map { "\($0.theme)\($0.selected)" })
        .onAppear {
            clock24 = model.morpheus.clock24Hour()
            language = model.morpheus.languageChoice()
            bubbles = model.morpheus.chatBubbles()
            zoom = model.morpheus.uiZoom()
            leftRail = UserDefaults.standard.bool(forKey: "left_rail")
        }
        .sheet(isPresented: $custom) { CustomThemeSheet { version += 1 } }
    }

    /// Which of the core's sections this page shows: all of them in Settings, the theme alone or the layout (bubbles, zoom, rail) in the first-run steps.
    private func included(_ id: String) -> Bool {
        switch part {
        case .all: true
        case .theme: id == "theme"
        case .layout: ["bubbles", "zoom", "layout"].contains(id)
        }
    }

    private func label(of entry: ThemeRowEntry) -> String {
        switch entry.kind {
        case .builtin: entry.theme.prefix(1).uppercased() + entry.theme.dropFirst()
        case .recent: "#\(entry.colour ?? "")"
        case .custom: "Custom"
        case .materialYou: "Material You"
        }
    }

    private func pick(_ entry: ThemeRowEntry) {
        Haptics.selection()
        switch entry.kind {
        case .builtin: if let look = try? model.morpheus.setTheme(key: entry.theme) { model.use(look) }
        case .recent: if let look = try? model.morpheus.useThemeLook(theme: entry.theme, colour: entry.colour) { model.use(look) }
        case .custom: custom = true
        case .materialYou: break
        }
        version += 1
    }

    private func tile(_ entry: ThemeRowEntry) -> some View {
        let label = label(of: entry)
        return Button {
            pick(entry)
        } label: {
            VStack(spacing: 6) {
                ZStack {
                    if entry.sidebar != 0 || entry.chat != 0 {
                        HStack(spacing: 0) {
                            opaque(entry.sidebar).frame(maxWidth: .infinity)
                            opaque(entry.chat).frame(maxWidth: .infinity).layoutPriority(1)
                        }
                    } else {
                        model.theme.accentSolid
                        Image(systemName: "paintpalette").font(.title).foregroundStyle(model.theme.onAccentSolid).accessibilityHidden(true)
                    }
                }
                .frame(height: 64)
                .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(model.theme.accent, lineWidth: entry.selected ? 3 : 0))
                .overlay(alignment: .topTrailing) {
                    if entry.selected {
                        Image(systemName: "checkmark.circle.fill").foregroundStyle(model.theme.accent).padding(4).accessibilityHidden(true)
                    }
                }
                Text(label).font(.footnote).foregroundStyle(model.theme.text).lineLimit(1)
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
        .accessibilityAddTraits(entry.selected ? [.isButton, .isSelected] : .isButton)
        .testID("theme-\(entry.kind == .builtin ? entry.theme : entry.kind == .custom ? "custom" : "recent")")
    }
}

/// The Custom panel, a bottom sheet (#903): a preview of the scheme the colour makes, the wheel with a brightness slider, preset and recent colours,
/// the hex behind a row, a pasted theme code, and Apply at the foot in thumb reach.
struct CustomThemeSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let changed: () -> Void
    @State private var colour = ""
    @State private var code = ""
    @State private var fromCode: ThemeLook?
    @State private var hexOpen = false
    @State private var hex = ""
    @State private var seen = 0

    private static let seedDefault = "2a4d8f"
    private static let presets = ["2a4d8f", "7c3aed", "23a559", "e5484d", "f0b232", "14b8a6"]

    private var parsed: Hsv? { colourHsv(text: colour) }
    private var current: Hsv { parsed ?? colourHsv(text: Self.seedDefault) ?? Hsv(h: 220, s: 0.7, v: 0.55) }
    private var seed: String { parsed != nil ? colour.trimmingCharacters(in: CharacterSet(charactersIn: "# ")).lowercased() : Self.seedDefault }
    private var pending: ThemeLook? {
        if !colour.isEmpty, parsed != nil { return ThemeLook(theme: model.morpheus.appearance().theme, colour: seed) }
        return fromCode
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("Custom theme").font(.title2.bold())
                Spacer()
                Button("Close") { dismiss() }.frame(minHeight: 44).testID("dialog-cancel")
            }
            .padding(.horizontal, 16).padding(.top, 20)
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    if let preview = themePreview(text: seed) { ThemePreviewCard(preview: preview) }
                    ColourWheel(h: current.h, s: current.s, v: current.v) { hue, sat in colour = colourFromHsv(h: hue, s: sat, v: current.v); fromCode = nil }
                    Text("Brightness").font(.subheadline).foregroundStyle(model.theme.muted)
                    Slider(value: Binding(get: { Double(current.v) }, set: { colour = colourFromHsv(h: current.h, s: current.s, v: Float($0)); fromCode = nil }), in: 0...1)
                        .accessibilityLabel("Brightness")
                    Text("Preset colours").font(.subheadline).foregroundStyle(model.theme.muted)
                    chips(Self.presets)
                    let recent = model.morpheus.recentColours()
                    if !recent.isEmpty {
                        Text("Recent colours").font(.subheadline).foregroundStyle(model.theme.muted)
                        chips(recent)
                    }
                    Button { hex = "#\(seed)"; hexOpen = true } label: {
                        HStack {
                            Image(systemName: "paintpalette").accessibilityHidden(true)
                            VStack(alignment: .leading) {
                                Text("Enter hex").foregroundStyle(model.theme.text)
                                Text("#\(seed)").font(.footnote).foregroundStyle(model.theme.muted)
                            }
                            Spacer()
                        }
                        .frame(minHeight: 56).contentShape(Rectangle())
                    }
                    .testID("colour-hex-row")
                    HStack(spacing: 8) {
                        TextField("Paste a theme code", text: $code).textInputAutocapitalization(.never).autocorrectionDisabled()
                            .padding(.horizontal, 14).frame(minHeight: 44)
                            .background(model.theme.raised, in: Capsule())
                            .testID("code-input")
                        Button("Preview") {
                            if let look = try? model.morpheus.themeLookOfCode(text: code) { fromCode = look; colour = "" }
                        }
                        .disabled(code.isEmpty).frame(minHeight: 44)
                    }
                }
                .padding(16)
            }
            .scrollBounceBehavior(.always)
            .testID("custom-theme")
            Button { apply() } label: {
                Text("Apply").font(.body.bold()).frame(maxWidth: .infinity, minHeight: 50)
                    .foregroundStyle(model.theme.onAccentSolid)
                    .background(model.theme.accentSolid.opacity(pending == nil ? 0.35 : 1), in: Capsule())
            }
            .disabled(pending == nil)
            .padding(.horizontal, 16).padding(.vertical, 12)
            .testID("colour-apply")
        }
        .eases(pending == nil)
        .eases(model.morpheus.recentColours().isEmpty)
        .eases(seed)
        .background(model.theme.surface)
        .presentationDetents([.large])
        .presentationDragIndicator(.visible)
        .alert("Enter hex", isPresented: $hexOpen) {
            TextField("#2a4d8f", text: $hex).textInputAutocapitalization(.never).autocorrectionDisabled()
            Button("Close", role: .cancel) {}
            Button("Use") { if colourHsv(text: hex) != nil { colour = hex; fromCode = nil; seen += 1 } }
        }
    }

    private func chips(_ colours: [String]) -> some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 110), spacing: 8)], alignment: .leading, spacing: 8) {
            ForEach(colours, id: \.self) { hexColour in
                Button {
                    Haptics.selection()
                    colour = hexColour
                    fromCode = nil
                } label: {
                    HStack(spacing: 6) {
                        Circle().fill(opaque(UInt32(hexColour, radix: 16) ?? 0)).frame(width: 20, height: 20)
                        Text("#\(hexColour)").font(.footnote.weight(.medium))
                    }
                    .foregroundStyle(model.theme.text)
                    .padding(.horizontal, 10).frame(minHeight: 36)
                    .background(model.theme.raised, in: Capsule())
                    .overlay(Capsule().strokeBorder(model.theme.accent, lineWidth: hexColour.lowercased() == seed ? 2 : 0))
                }
                .accessibilityLabel("#\(hexColour)")
            }
        }
    }

    private func apply() {
        guard let look = pending, let appearance = try? model.morpheus.useThemeLook(theme: look.theme, colour: look.colour) else { return }
        model.use(appearance)
        if let picked = look.colour { model.morpheus.noteRecentColour(text: picked) }
        changed()
        dismiss()
    }
}

/// The colour wheel: hue around it, saturation from the white middle out to the rim, the thumb where the colour sits. A finger anywhere on it picks
/// that colour while it drags, with a tick at each 30 degrees. The sums are the core's (`colour_wheel_pick`, `colour_wheel_offset`).
struct ColourWheel: View {
    @Environment(AppModel.self) private var model
    let h: Float
    let s: Float
    let v: Float
    let pick: (Float, Float) -> Void
    @State private var lastTick = -1

    var body: some View {
        Canvas { context, size in
            let radius = min(size.width, size.height) / 2
            let centre = CGPoint(x: size.width / 2, y: size.height / 2)
            let ring = (0...12).map { opaque(UInt32(colourFromHsv(h: Float($0) * 30, s: 1, v: 1), radix: 16) ?? 0) }
            let disc = Path(ellipseIn: CGRect(x: centre.x - radius, y: centre.y - radius, width: radius * 2, height: radius * 2))
            context.fill(disc, with: .conicGradient(Gradient(colors: ring), center: centre))
            context.fill(disc, with: .radialGradient(Gradient(colors: [.white, .white.opacity(0)]), center: centre, startRadius: 0, endRadius: radius))
            let offset = colourWheelOffset(h: h, s: s, radius: Float(radius))
            let at = CGPoint(x: centre.x + CGFloat(offset.dx), y: centre.y + CGFloat(offset.dy))
            let thumb = opaque(UInt32(colourFromHsv(h: h, s: s, v: v), radix: 16) ?? 0)
            context.stroke(Path(ellipseIn: CGRect(x: at.x - 12, y: at.y - 12, width: 24, height: 24)), with: .color(model.theme.surface), lineWidth: 4)
            context.fill(Path(ellipseIn: CGRect(x: at.x - 8, y: at.y - 8, width: 16, height: 16)), with: .color(thumb))
        }
        .frame(width: 240, height: 240)
        .frame(maxWidth: .infinity)
        .gesture(DragGesture(minimumDistance: 0).onChanged { value in
            let picked = colourWheelPick(dx: Float(value.location.x - 120), dy: Float(value.location.y - 120), radius: 120)
            let tick = Int(colourWheelTick(h: picked.h))
            if lastTick != -1, lastTick != tick { Haptics.tick() }
            lastTick = tick
            pick(picked.h, picked.s)
        })
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Colour wheel")
        .accessibilityValue("Hue \(Int(h)), saturation \(Int(s * 100)) percent")
        .testID("colour-wheel")
    }
}

/// A chat in the theme the colour makes, with the scheme's primary, secondary, tertiary and surface swatches under it.
private struct ThemePreviewCard: View {
    @Environment(AppModel.self) private var model
    let preview: ThemePreview

    var body: some View {
        VStack(spacing: 8) {
            HStack(spacing: 0) {
                opaque(preview.rail).frame(width: 16)
                opaque(preview.sidebar).frame(width: 80).overlay(alignment: .topLeading) {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("# general").foregroundStyle(opaque(preview.text))
                        Text("# random").foregroundStyle(opaque(preview.muted))
                    }
                    .font(.caption2).padding(8)
                }
                opaque(preview.chat).frame(maxWidth: .infinity).overlay(alignment: .topLeading) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Hello there").foregroundStyle(opaque(preview.text))
                        Text("A quieter line").foregroundStyle(opaque(preview.muted))
                        Text("Send").bold().padding(.horizontal, 12).padding(.vertical, 4)
                            .foregroundStyle(opaque(onColour(rgb: preview.accentSolid)))
                            .background(opaque(preview.accentSolid), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                    }
                    .font(.caption).padding(8)
                }
            }
            .frame(height: 120)
            .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
            HStack {
                ForEach([("Primary", preview.primary), ("Secondary", preview.secondary), ("Tertiary", preview.tertiary), ("Surface", preview.surface)], id: \.0) { role, rgb in
                    Circle().fill(opaque(rgb)).frame(width: 24, height: 24).frame(maxWidth: .infinity)
                        .overlay(Circle().strokeBorder(model.theme.muted.opacity(0.3), lineWidth: 1).frame(width: 24, height: 24))
                        .accessibilityLabel(role)
                }
            }
        }
        .testID("theme-preview")
    }
}
