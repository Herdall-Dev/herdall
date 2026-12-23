import SwiftUI

/// The colours the app and the widgets share, with light, dark and high contrast values. They mark a
/// state and never stand alone: a shape and a word always go with them.
extension Color {
    static let stateNeedsYou = Color("StateNeedsYou")
    static let stateFailed = Color("StateFailed")
    static let stateDone = Color("StateDone")
    /// Second lines. The system's secondary label misses AA (4.5:1) at these text sizes.
    static let quietText = Color("QuietText")
}
