import SwiftUI
import UIKit

/// Select text (Android's `SelectTextPage`, #417): the message's words in a read-only field you can select part of with the system's handles;
/// Copy takes the selected part, or the whole message when nothing is selected. Reached from the message sheet's "Select text" row, as on Android.
struct SelectTextPage: View {
    @Environment(AppModel.self) private var model
    let text: String
    @State private var selection = NSRange(location: 0, length: 0)
    @State private var copied = false

    var body: some View {
        BottomFirstList {
            PageSection("Select text") {
                SelectableText(text: text, selection: $selection, colour: UIColor(model.theme.text))
                    .frame(minHeight: 120)
                    .accessibilityIdentifier("select-text-field")
            }
            Button {
                let chosen = selection.length > 0 ? (text as NSString).substring(with: selection) : text
                UIPasteboard.general.string = chosen
                copied = true
            } label: {
                Text(copied ? "Copied" : "Copy").font(.body.weight(.semibold)).frame(maxWidth: .infinity, minHeight: 44)
            }
            .buttonStyle(.borderedProminent)
            .tint(model.theme.accentSolid)
            .accessibilityIdentifier("select-copy")
        }
        .accessibilityIdentifier("page-select-text")
    }
}

private struct SelectableText: UIViewRepresentable {
    let text: String
    @Binding var selection: NSRange
    let colour: UIColor

    func makeUIView(context: Context) -> UITextView {
        let view = UITextView()
        view.isEditable = false
        view.isSelectable = true
        view.isScrollEnabled = false
        view.backgroundColor = .clear
        view.font = .preferredFont(forTextStyle: .body)
        view.adjustsFontForContentSizeCategory = true
        view.textContainerInset = .zero
        view.textContainer.lineFragmentPadding = 0
        view.delegate = context.coordinator
        return view
    }

    func updateUIView(_ view: UITextView, context: Context) {
        if view.text != text { view.text = text }
        view.textColor = colour
    }

    func sizeThatFits(_ proposal: ProposedViewSize, uiView: UITextView, context: Context) -> CGSize? {
        let width = proposal.width ?? UIScreen.main.bounds.width
        return CGSize(width: width, height: uiView.sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude)).height)
    }

    func makeCoordinator() -> Coordinator { Coordinator(selection: $selection) }

    final class Coordinator: NSObject, UITextViewDelegate {
        var selection: Binding<NSRange>
        init(selection: Binding<NSRange>) { self.selection = selection }
        func textViewDidChangeSelection(_ view: UITextView) {
            let range = view.selectedRange
            DispatchQueue.main.async { self.selection.wrappedValue = range }
        }
    }
}
