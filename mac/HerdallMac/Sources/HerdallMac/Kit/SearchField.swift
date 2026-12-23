import AppKit
import SwiftUI

/// The system's search field where we need it: above the switch, which `searchable` cannot do.
struct SearchField: NSViewRepresentable {
    @Binding var text: String
    /// Set to true to move the keyboard there; it resets itself.
    @Binding var wantsFocus: Bool

    func makeNSView(context: Context) -> NSSearchField {
        let field = NSSearchField()
        field.placeholderString = "Search"
        field.controlSize = .large
        field.sendsSearchStringImmediately = true
        field.delegate = context.coordinator
        field.setAccessibilityLabel("Search sessions")
        return field
    }

    func updateNSView(_ field: NSSearchField, context: Context) {
        context.coordinator.text = $text
        if field.stringValue != text { field.stringValue = text }
        if wantsFocus {
            DispatchQueue.main.async {
                field.window?.makeFirstResponder(field)
                wantsFocus = false
            }
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator(text: $text) }

    final class Coordinator: NSObject, NSSearchFieldDelegate {
        var text: Binding<String>

        init(text: Binding<String>) { self.text = text }

        func controlTextDidChange(_ notification: Notification) {
            if let field = notification.object as? NSSearchField { text.wrappedValue = field.stringValue }
        }
    }
}
