import Foundation

// Cloud sessions in the settings. The app runs `herdall cloud ... --json` for them, because the command
// makes the link and tells the relay when it ends.

/// Where cloud sessions appear.
public enum CloudPlace: String, CaseIterable, Decodable, Sendable {
    /// Here, and with it on the paired phones.
    case computer
    /// Only on a phone that has the link.
    case phone
    case both

    public var title: String {
        switch self {
        case .computer: return "On this Mac"
        case .phone: return "On your phone"
        case .both: return "On both"
        }
    }

    public var explanation: String {
        switch self {
        case .computer: return "And on the phones paired with it, while it is on."
        case .phone: return "Also while this Mac is off. They are not listed here."
        case .both: return "Your phone also shows them while this Mac is off."
        }
    }
}

/// What `herdall cloud status`, `on` and `show` print with `--json`. `variable` and `phoneLink` are secrets.
public struct CloudStatus: Decodable, Equatable, Sendable, CustomStringConvertible {
    public let isOn: Bool
    public let place: CloudPlace?
    public let allowedDomain: String?
    public let variable: String?
    public let setupScript: String?
    /// Only while a phone may have it.
    public let phoneLink: String?

    enum CodingKeys: String, CodingKey {
        case isOn = "on"
        case place = "show"
        case allowedDomain = "allowed_domain"
        case variable
        case setupScript = "setup_script"
        case phoneLink = "phone_link"
    }

    public var description: String { "CloudStatus(isOn: \(isOn), place: \(place?.rawValue ?? "none"), secrets: <redacted>)" }

    /// `variable` without its value, for the screen.
    public var hiddenVariable: String? {
        variable.map { $0.prefix { $0 != "=" } + "=\u{2026}" }
    }
}

/// The herdall command could not do its work.
public enum HelperError: Error {
    case notFound
    /// What it wrote about it.
    case failed(String)
}
