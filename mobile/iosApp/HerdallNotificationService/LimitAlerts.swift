import Foundation

/// What the id of a low-limit alert says, `herdall.quota.<computer>.<limit>[.<period>]`
/// (`build_quota_alert` in src/apns.rs). The limit part is the same on every computer.
struct LimitAlert: Equatable {
    static let prefix = "herdall.quota."

    let computer: String
    let limit: String
    /// When the limit resets. Unknown in private mode and from older computers.
    let resetsAt: Date?

    init?(id: String) {
        guard id.hasPrefix(Self.prefix) else { return nil }
        let parts = id.dropFirst(Self.prefix.count).split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count >= 2, !parts[0].isEmpty, !parts[1].isEmpty else { return nil }
        computer = String(parts[0])
        limit = String(parts[1])
        resetsAt = parts.count > 2
            ? Int64(parts[2]).flatMap { $0 > 0 ? Date(timeIntervalSince1970: Double($0) * 60) : nil }
            : nil
    }

    /// Computers round and refresh a reset time differently, so it is never compared exactly.
    static let tolerance: TimeInterval = 30 * 60

    static func isSamePeriod(_ one: Date?, at oneTime: Date, _ other: Date?, at otherTime: Date) -> Bool {
        let gap = if let one, let other { one.timeIntervalSince(other) } else { oneTime.timeIntervalSince(otherTime) }
        return abs(gap) <= tolerance
    }

    /// Whether this alert takes the place of `other` in the list: the same limit and period from any
    /// computer, or an older period from the same one. Another account with its own period stays.
    func replaces(_ other: LimitAlert, deliveredAt: Date, now: Date) -> Bool {
        limit == other.limit
            && (computer == other.computer || Self.isSamePeriod(resetsAt, at: now, other.resetsAt, at: deliveredAt))
    }
}

/// Two computers on one account both warn about the same limit. The first alert rings, a later one only
/// replaces it. The same rule as `LimitAlertMemory` in the shared Kotlin code, which an extension
/// cannot link. It remembers what rang, so it also holds after the first alert was cleared.
struct LimitAlertMemory: Codable {
    struct Seen: Codable {
        let limit: String
        var resetsAt: Date?
        let rangAt: Date
    }

    private static let maxSeen = 40
    private(set) var seen: [Seen] = []

    /// Nil when this alert may ring; otherwise the one that already did.
    mutating func earlier(_ alert: LimitAlert, now: Date) -> Seen? {
        seen.removeAll { entry in
            max(entry.resetsAt ?? entry.rangAt, entry.rangAt).addingTimeInterval(LimitAlert.tolerance) < now
        }
        let index = seen.firstIndex {
            $0.limit == alert.limit && LimitAlert.isSamePeriod(alert.resetsAt, at: now, $0.resetsAt, at: $0.rangAt)
        }
        guard let index else {
            seen.append(Seen(limit: alert.limit, resetsAt: alert.resetsAt, rangAt: now))
            seen = Array(seen.suffix(Self.maxSeen))
            return nil
        }
        if seen[index].resetsAt == nil { seen[index].resetsAt = alert.resetsAt }
        return seen[index]
    }

    /// Asks the memory in the App Group. Two alerts can arrive at once, so the file is locked while it
    /// is read and written. Without the file (before the first unlock) every alert rings.
    static func earlier(_ alert: LimitAlert, now: Date, in folder: URL?) -> Seen? {
        guard let folder else { return nil }
        let descriptor = open(folder.appendingPathComponent("limit-alerts.json").path, O_RDWR | O_CREAT, 0o600)
        guard descriptor >= 0 else { return nil }
        let file = FileHandle(fileDescriptor: descriptor, closeOnDealloc: true)
        guard flock(descriptor, LOCK_EX) == 0 else { return nil }
        let saved = (try? file.readToEnd()) ?? Data()
        var memory = (try? JSONDecoder().decode(LimitAlertMemory.self, from: saved)) ?? LimitAlertMemory()
        let earlier = memory.earlier(alert, now: now)
        if let data = try? JSONEncoder().encode(memory) {
            try? file.truncate(atOffset: 0)
            try? file.write(contentsOf: data)
        }
        return earlier
    }
}
