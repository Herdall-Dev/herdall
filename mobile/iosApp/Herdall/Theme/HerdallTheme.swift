import SwiftUI

// MARK: - Semantic colours

/// The app's own asset colours, with light, dark and high contrast values. The state colours are in
/// `Shared/StateColors.swift`; everything else uses system colours.
extension Color {
    /// Fill of the one tinted button on a screen; white text on it passes AA in every mode.
    static let actionFill = Color("ActionFill")
    static let denyFill = Color("DenyFill")
    /// Text about a limit that runs low.
    static let limitLow = Color("LimitLow")
    static let diffAdded = Color("DiffAdded")
    static let diffAddedFill = Color("DiffAddedFill")
    static let diffRemovedFill = Color("DiffRemovedFill")
}
