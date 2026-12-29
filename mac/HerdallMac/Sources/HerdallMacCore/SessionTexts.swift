import Foundation

// Small pure helpers the Mac screens share. The inbox itself lives in `InboxModels.swift`.

// MARK: - Diff

/// One line of a unified diff, ready to draw.
public struct DiffLine: Hashable, Sendable {
    public enum Kind: Hashable, Sendable { case added, removed, context, hunk }

    public let kind: Kind
    public let text: String

    /// File headers and "no newline" notes are left out: the path is shown above the diff.
    public static func parse(_ diff: String) -> [DiffLine] {
        var lines = diff.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n")
        if lines.last?.isEmpty == true { lines.removeLast() }
        var inHeader = true
        return lines.compactMap { line in
            if line.hasPrefix("@@") {
                inHeader = false
                return DiffLine(kind: .hunk, text: line)
            }
            if inHeader, line.hasPrefix("--- ") || line.hasPrefix("+++ ") || line.hasPrefix("diff ") || line.hasPrefix("index ") {
                return nil
            }
            if line.hasPrefix("\\ No newline") { return nil }
            switch line.first {
            case "+": inHeader = false; return DiffLine(kind: .added, text: String(line.dropFirst()))
            case "-": inHeader = false; return DiffLine(kind: .removed, text: String(line.dropFirst()))
            case " ": return DiffLine(kind: .context, text: String(line.dropFirst()))
            default: return DiffLine(kind: .context, text: line)
            }
        }
    }
}

// MARK: - Answering a question

/// What the user picked or typed so far, per question.
public struct QuestionDraft: Equatable, Sendable {
    public private(set) var picked: [String: Set<String>] = [:]
    public private(set) var typed: [String: String] = [:]

    public init() {}

    /// Picking an option clears the typed answer of that question, and the other way round.
    public mutating func toggle(_ label: String, in question: GateQuestionItem) {
        var current = picked[question.question] ?? []
        if current.contains(label) {
            current.remove(label)
        } else if question.multiSelect {
            current.insert(label)
        } else {
            current = [label]
        }
        picked[question.question] = current
        if !current.isEmpty { typed[question.question] = nil }
    }

    public mutating func type(_ text: String, in question: GateQuestionItem) {
        typed[question.question] = text
        if !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { picked[question.question] = nil }
    }

    /// Answers keyed by the question text, as `/v1/gate/decide` expects them.
    public func answers(for questions: [GateQuestionItem]) -> [String: String] {
        var result: [String: String] = [:]
        for question in questions {
            let text = (typed[question.question] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            if !text.isEmpty {
                result[question.question] = text
            } else if let labels = picked[question.question], !labels.isEmpty {
                result[question.question] = question.options.map(\.label).filter(labels.contains).joined(separator: ", ")
            }
        }
        return result
    }

    public func isComplete(for questions: [GateQuestionItem]) -> Bool {
        !questions.isEmpty && answers(for: questions).count == Set(questions.map(\.question)).count
    }
}

// MARK: - Lines

extension MissionControlState {
    /// Unmuted sessions that stopped with an error and were not opened since.
    public func unseenFailureCount(seenOutcomes: [String: Int64]) -> Int {
        sessions.values.filter {
            $0.status == .error && !$0.keptOpen && !$0.muted && seenOutcomes[$0.sessionKey] != $0.lastEventAtMs
        }.count
    }

    /// The session the shortcut jumps to: the first row, but idle ones only when nothing else is there.
    public func mostUrgentSession(seenOutcomes: [String: Int64], nowMs: Int64) -> SessionSnapshot? {
        let rows = inboxSections(seenOutcomes: seenOutcomes, nowMs: nowMs).flatMap(\.rows)
        let order: [InboxSection] = [.needsYou, .failed, .working, .done, .earlier]
        return order.lazy.compactMap { section in rows.first { $0.section == section && !$0.isMuted } }.first?.session
            ?? rows.first?.session
    }
}

/// Rows of one repository, for the window's "Project" order. Groups follow the most urgent row.
public struct ProjectGroup: Hashable, Identifiable, Sendable {
    public let id: String
    public let title: String
    public let rows: [InboxRow]

    public static func groups(from sections: [InboxGroup]) -> [ProjectGroup] {
        var order: [String] = []
        var rows: [String: [InboxRow]] = [:]
        for row in sections.flatMap(\.rows) {
            let key = row.session.repositoryGroupKey
            if rows[key] == nil { order.append(key) }
            rows[key, default: []].append(row)
        }
        return order.map { ProjectGroup(id: $0, title: rows[$0]?.first?.repoName ?? $0, rows: rows[$0] ?? []) }
    }
}

/// When a limit resets, for use inside a sentence: "at 16:40", "tomorrow at 02:00", "Sunday at
/// 09:00", "January 12 at 09:00". In Turkish "16:40", "yarın 02:00", "Pazar 09:00", "12 Ocak 09:00".
public func resetMoment(
    _ resetsAtMs: Int64,
    nowMs: Int64,
    locale: HerdallLocale = .en,
    timeLocale: Locale = .autoupdatingCurrent,
    timeZone: TimeZone = .autoupdatingCurrent
) -> String {
    let date = Date(timeIntervalSince1970: Double(resetsAtMs) / 1000)
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = timeZone
    let today = calendar.startOfDay(for: Date(timeIntervalSince1970: Double(nowMs) / 1000))
    let days = calendar.dateComponents([.day], from: today, to: calendar.startOfDay(for: date)).day ?? 0
    let clock = Date.FormatStyle(date: .omitted, time: .shortened, locale: timeLocale, calendar: calendar, timeZone: timeZone)
    let time = date.formatted(clock)
    let day = Date.FormatStyle(locale: timeLocale, calendar: calendar, timeZone: timeZone)
    switch days {
    case ...0: return locale == .tr ? time : "at \(time)"
    case 1: return locale == .tr ? "yarın \(time)" : "tomorrow at \(time)"
    default:
        // A week away the weekday alone could mean today.
        let name = date.formatted(days < 7 ? day.weekday(.wide) : day.month(.wide).day())
        return locale == .tr ? "\(name) \(time)" : "\(name) at \(time)"
    }
}

extension InboxRow {
    /// Matches every word of `query` in the title, line, project, branch or agent.
    public func matches(_ query: String) -> Bool {
        let haystack = [title, line, repoName, agentName, session.gitBranch ?? "", session.lastPromptPreview ?? ""]
            .joined(separator: " ")
        return query.split(whereSeparator: \.isWhitespace).allSatisfy { haystack.localizedCaseInsensitiveContains($0) }
    }
}

extension SessionSnapshot {
    /// "It stopped with 2 files changed. Codex has the most room left, 82%." After a usage limit it also
    /// says when that resets, and puts waiting first when that is the better advice.
    public func failureSentence(
        choices: [HandoffChoice],
        advice: LimitAdvice? = nil,
        nowMs: Int64 = 0,
        timeLocale: Locale = .autoupdatingCurrent,
        timeZone: TimeZone = .autoupdatingCurrent
    ) -> String {
        let files = repoFilesTouchedCount
        let limit = advice.flatMap { advice -> String? in
            guard let reset = advice.resetAtMs, advice.kind == .wait || reset > nowMs else { return nil }
            return advice.sentence(when: resetMoment(reset, nowMs: nowMs, timeLocale: timeLocale, timeZone: timeZone))
        }
        let first: String
        switch files {
        case 0: first = "It stopped."
        case 1: first = "It stopped with 1 file changed."
        default: first = "It stopped with \(files) files changed."
        }
        if advice?.kind == .wait, let limit { return files == 0 ? limit : "\(limit) \(first)" }
        let start = [first, limit].compactMap { $0 }.joined(separator: " ")
        guard let best = choices.first(where: \.isRecommended), let left = best.percentLeft, left > 0 else { return start }
        if best.isSameAgent { return "\(start) You can continue in a new session. \(best.agent.plainName) has \(left)% left." }
        let hasMost = choices.allSatisfy { ($0.percentLeft ?? 0) <= left }
        return "\(start) \(best.name) has \(hasMost ? "the most room left, \(left)%" : "\(left)% left")."
    }

    /// "4 files changed", nil when nothing was touched.
    public var changedFilesLine: String? {
        let files = repoFilesTouchedCount
        guard files > 0 else { return nil }
        return files == 1 ? "1 file changed" : "\(files) files changed"
    }

    /// Lines added and removed by the listed files together, or the agent's own total.
    public var changedLines: LineTotals? {
        if let lineTotals, lineTotals.added > 0 || lineTotals.removed > 0 { return lineTotals }
        let added = fileDeltas.values.reduce(0) { $0 + Int64($1.added) }
        let removed = fileDeltas.values.reduce(0) { $0 + Int64($1.removed) }
        return added > 0 || removed > 0 ? LineTotals(added: added, removed: removed) : nil
    }
}

extension CatchUpDigest {
    /// "While you were away: 3 finished, 1 failed, 12 files changed." Nil when nothing happened.
    public var quietLine: String? {
        var parts: [String] = []
        if completedTurns > 0 { parts.append("\(completedTurns) finished") }
        if errorCount > 0 { parts.append("\(errorCount) failed") }
        if filesTouchedCount > 0 { parts.append(filesTouchedCount == 1 ? "1 file changed" : "\(filesTouchedCount) files changed") }
        return parts.isEmpty ? nil : "While you were away: \(parts.joined(separator: ", "))."
    }
}

extension DailyFlightLog {
    /// "Today: 5 runs, 2 h 10 min, 3 projects." Nil before the first run of the day.
    public var todayLine: String? {
        guard todayMissions > 0 else { return nil }
        var parts = [todayMissions == 1 ? "1 run" : "\(todayMissions) runs"]
        if todayActiveMs >= 60_000 { parts.append(InboxFormat.duration(ms: todayActiveMs)) }
        if todayRepos > 0 { parts.append(todayRepos == 1 ? "1 project" : "\(todayRepos) projects") }
        return "Today: \(parts.joined(separator: ", "))."
    }
}
