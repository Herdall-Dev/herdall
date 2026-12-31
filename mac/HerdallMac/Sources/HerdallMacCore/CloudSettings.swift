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

/// Where the machines run that Herdall can be set up on.
public enum CloudHost: String, CaseIterable, Sendable {
    case claude, cursor, devin, own

    public var title: String {
        switch self {
        case .claude: return "Claude Code"
        case .cursor: return "Cursor / Grok Build"
        case .devin: return "Devin"
        case .own: return "Your own server"
        }
    }

    public var instructions: String {
        switch self {
        case .claude: return "Open claude.ai/code, edit your environment and paste these three. New sessions there then show up by themselves."
        case .cursor: return "Open your Cloud Agents dashboard, edit your environment and paste these. Choose Ubuntu or macOS as the platform, because Herdall doesn\u{2019}t run on Windows. Agents that you start after the next successful Build then show up by themselves."
        case .devin: return "Add a secret and a plugin to your Devin account. New cloud sessions then show up by themselves."
        case .own: return "On a server or codespace of your own, set the variable for your agents and run the script once."
        }
    }

    /// The page with the settings.
    public var page: (title: String, url: URL)? {
        switch self {
        case .claude: return URL(string: "https://claude.ai/code").map { ("Open claude.ai/code", $0) }
        case .cursor: return URL(string: "https://grok.com/dashboard/cloud-agents").map { ("Open Cloud Agents", $0) }
        case .devin: return URL(string: "https://app.devin.ai/customize").map { ("Open Devin", $0) }
        case .own: return nil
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
    /// The entry of Herdall's plugin for Devin's plugin manifest.
    public let devinPlugin: String?
    /// Only while a phone may have it.
    public let phoneLink: String?

    enum CodingKeys: String, CodingKey {
        case isOn = "on"
        case place = "show"
        case allowedDomain = "allowed_domain"
        case variable
        case setupScript = "setup_script"
        case devinPlugin = "devin_plugin"
        case phoneLink = "phone_link"
    }

    public var description: String { "CloudStatus(isOn: \(isOn), place: \(place?.rawValue ?? "none"), secrets: <redacted>)" }

    /// `variable` without its value, for the screen.
    public var hiddenVariable: String? {
        variable.map { $0.prefix { $0 != "=" } + "=\u{2026}" }
    }

    /// `variable` for settings that ask for its name and value apart.
    public var secret: (name: String, value: String)? {
        guard let parts = variable?.split(separator: "=", maxSplits: 1), parts.count == 2 else { return nil }
        return (String(parts[0]), String(parts[1]))
    }
}

/// The herdall command could not do its work.
public enum HelperError: Error {
    case notFound
    /// What it wrote about it.
    case failed(String)
}
