import SwiftUI

/// A text message as the core formatted it (bold, italic, code, links, quotes, lists, spoilers): the lines and their runs come from
/// Rust (`MessageItem.lines`); this only draws them.
struct RichText: View {
    @Environment(AppModel.self) private var model
    let lines: [RichLine]
    let suffix: String
    let sending: Bool
    let faint: Bool
    let italic: Bool
    @State private var revealed = false

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(Array(lines.enumerated()), id: \.offset) { index, line in
                row(line, last: index == lines.count - 1)
            }
        }
        .opacity(sending ? 0.5 : 1)
    }

    @ViewBuilder
    private func row(_ line: RichLine, last: Bool) -> some View {
        switch line.kind {
        case .rule:
            Divider().padding(.vertical, 4)
        case .code:
            text(line, last: last)
                .font(.body.monospaced())
                .padding(6)
                .background(model.theme.raised, in: RoundedRectangle(cornerRadius: 6))
        case .para:
            HStack(alignment: .top, spacing: 6) {
                ForEach(0..<Int(line.quote), id: \.self) { _ in
                    // Decoration: the bar marks the quote, it is no control (a 3 pt element failed the 44 pt hit-region audit).
                    Capsule().fill(model.theme.muted).frame(width: 3).accessibilityHidden(true)
                }
                if line.indent > 0 { Color.clear.frame(width: CGFloat(line.indent) * 12, height: 1) }
                if let marker = line.marker {
                    Text(marker).foregroundStyle(model.theme.muted).accessibilityIdentifier("list-marker")
                }
                text(line, last: last)
            }
            .fixedSize(horizontal: false, vertical: true)
        }
    }

    @ViewBuilder
    private func text(_ line: RichLine, last: Bool) -> some View {
        let shown = Text(attributed(line, last: last))
            .textSelection(.enabled)
            .foregroundStyle(faint ? model.theme.muted : model.theme.text)
            .italic(italic)
            .accessibilityValue(sending ? "sending" : "sent")
            .accessibilityIdentifier("message")
        if line.runs.contains(where: \.spoiler) {
            // A spoiler shows when it is tapped.
            shown.onTapGesture { revealed.toggle() }.accessibilityAddTraits(.isButton)
        } else {
            shown
        }
    }

    private func attributed(_ line: RichLine, last: Bool) -> AttributedString {
        var out = AttributedString()
        for run in line.runs { out.append(piece(run)) }
        if last, !suffix.isEmpty { out.append(AttributedString(suffix)) }
        return out
    }

    private func piece(_ run: RichRun) -> AttributedString {
        let hidden = run.spoiler && !revealed
        var piece = AttributedString(hidden ? String(repeating: "\u{2022}", count: max(run.text.count, 3)) : run.text)
        var intent: InlinePresentationIntent = []
        if run.bold || run.mention { intent.insert(.stronglyEmphasized) }
        if run.italic { intent.insert(.emphasized) }
        if run.code { intent.insert(.code) }
        if !intent.isEmpty { piece.inlinePresentationIntent = intent }
        if run.underline { piece.underlineStyle = .single }
        if run.strike { piece.strikethroughStyle = .single }
        if run.faint { piece.foregroundColor = model.theme.muted }
        if run.mention { piece.foregroundColor = model.theme.accent }
        if let link = run.link, let url = URL(string: link) {
            piece.link = url
            piece.foregroundColor = model.theme.accent
        }
        return piece
    }
}
