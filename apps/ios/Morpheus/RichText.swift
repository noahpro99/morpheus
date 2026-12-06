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
                    Capsule().fill(model.theme.muted).frame(width: 3).accessibilityIdentifier("quote-bar")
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

    private func text(_ line: RichLine, last: Bool) -> some View {
        Text(attributed(line, last: last))
            .foregroundStyle(faint ? model.theme.muted : model.theme.text)
            .italic(italic)
            .accessibilityValue(sending ? "sending" : "sent")
            .accessibilityIdentifier("message")
            .onTapGesture { if line.runs.contains(where: \.spoiler) { revealed.toggle() } }
    }

    private func attributed(_ line: RichLine, last: Bool) -> AttributedString {
        var out = AttributedString()
        for run in line.runs {
            var piece = AttributedString(run.spoiler && !revealed ? String(repeating: "\u{2022}", count: max(run.text.count, 3)) : run.text)
            var intent: InlinePresentationIntent = []
            if run.bold { intent.insert(.stronglyEmphasized) }
            if run.italic { intent.insert(.emphasized) }
            if run.code { intent.insert(.code) }
            if !intent.isEmpty { piece.inlinePresentationIntent = intent }
            if run.underline { piece.underlineStyle = .single }
            if run.strike { piece.strikethroughStyle = .single }
            if run.faint { piece.foregroundColor = model.theme.muted }
            if run.mention {
                piece.foregroundColor = model.theme.accent
                piece.inlinePresentationIntent = (piece.inlinePresentationIntent ?? []).union(.stronglyEmphasized)
            }
            if let link = run.link, let url = URL(string: link) {
                piece.link = url
                piece.foregroundColor = model.theme.accent
            }
            out.append(piece)
        }
        if last, !suffix.isEmpty { out.append(AttributedString(suffix)) }
        return out
    }
}
