import Foundation

// The daemon answers errors in words for a log. This is the one place that turns them into
// sentences for the screen; the app logs the original.

/// What went wrong, in one or two plain sentences.
public func plainSentence(for error: Error) -> String {
    switch error {
    case LocalClientError.missingToken:
        return PlainError.notRunning
    case LocalClientError.httpError(let status, let body, let code):
        return code.flatMap { PlainError.coded[$0] } ?? PlainError.sentence(status: status, body: body)
    case LocalClientError.replyUnconfirmed:
        return PlainError.replyUnconfirmed
    case let error as HelperError:
        return PlainError.sentence(error)
    case LocalClientError.invalidResponse, is DecodingError:
        return PlainError.unexpected
    case let error as URLError:
        return error.code == .timedOut
            ? "Herdall's background service did not answer in time. Try again."
            : PlainError.notRunning
    default:
        return error.localizedDescription
    }
}

private enum PlainError {
    static let notRunning = "Herdall's background service is not running."
    static let unexpected = "Something went wrong in Herdall's background service. Try again."

    static let replyUnconfirmed =
        "Your reply went out, but nobody confirmed it. Look at the session before you send it again."

    /// By the daemon's stable codes (`src/phone_error.rs`).
    static let coded = [
        "text_too_long": "This is too long. A reply can have 8,000 characters at most.",
        "text_is_command": "Begin with a word. With this sign the agent would run it as a command.",
        "not_listening": "This session does not take messages from Herdall right now. Reply in its window.",
        "reply_refused": "The agent did not take your reply. It is busy, asks something or was stopped. Look at its window.",
        "reply_unconfirmed": replyUnconfirmed,
    ]

    /// Parts of the daemon's own messages (`src/server.rs`, `gate.rs`, `steering.rs`, `handoff.rs`, `relay/mod.rs`).
    private static let known: [(part: String, sentence: String)] = [
        ("already resolved or expired", "This request is no longer open. It was already answered or ran out of time."),
        ("payload digest mismatch", "This request has changed. Read it again before you answer."),
        ("cannot be extended", "This request cannot get more time."),
        ("local Mac approvals are disabled", "Answering from Herdall is off. You can switch it on in Settings."),
        ("local Mac steering is disabled", "Notes are off. You can switch them on in Settings."),
        ("session is currently active", "It is already busy again, so your reply was not sent."),
        ("session not found", "This session is gone."),
        ("queued steering notes", "Too many notes are waiting already. Clear them first."),
        ("steering note is empty", "There is nothing to send."),
        ("reply prompt cannot be empty", "There is nothing to send."),
        ("still on its way", "Your last reply to this session is still on its way. Wait a moment."),
        ("too many concurrent", "Too many agents were started from here already. Wait until one has finished."),
        ("is not in the Mac Baton Pass", "This folder is not in your list of work folders."),
        ("workspace directory", "The folder of this session is no longer there."),
        ("target repository directory does not exist", "This folder does not exist."),
        ("target path is not a directory", "This is not a folder."),
        ("installed?)", "The agent's command was not found on this Mac."),
        ("only supports Tier-1", "This agent cannot continue from here."),
        ("relay URL", "This is not a valid address. It must start with https://."),
    ]

    private static let needsNewer =
        "Cloud sessions need a newer Herdall than the one running on this Mac. Update Herdall, or restart your Mac if you just did."

    /// Parts of what `herdall cloud` writes when it fails (`src/cli/cloud.rs`), and of what an older command says to it.
    private static let helper: [(part: String, sentence: String)] = [
        ("unrecognized subcommand", needsNewer),
        ("unexpected argument", needsNewer),
        ("older than this command", needsNewer),
        ("the relay could not be told", "The relay could not be reached, so cloud sessions are still on. Try again."),
        ("cloud sessions are off", "Cloud sessions were turned off already."),
        ("parse the cloud link", "The cloud link on this Mac is damaged. Delete ~/.herdall/cloud.json, then turn cloud sessions on again."),
    ]

    static func sentence(_ error: HelperError) -> String {
        guard case .failed(let output) = error else { return "Herdall's command was not found on this Mac. Install Herdall again." }
        return helper.first { output.contains($0.part) }?.sentence ?? "Something went wrong in Herdall. Try again."
    }

    static func sentence(status: Int, body: String) -> String {
        if let match = known.first(where: { body.localizedCaseInsensitiveContains($0.part) }) { return match.sentence }
        let clean = body.trimmingCharacters(in: .whitespacesAndNewlines)
        switch status {
        case 401: return "Herdall's background service did not accept this app. Quit Herdall and open it again."
        // A setup error names the file it stumbled over, and that is worth reading.
        case 400..<500 where !clean.isEmpty && clean != "unauthorized": return "That did not work: \(clean)"
        default: return unexpected
        }
    }
}
