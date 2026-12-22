import Foundation
import WidgetKit

/// Compact, Codable Home Screen / StandBy widget snapshot shared between `Herdall` and
/// `HerdallWidgetExtension` via App Group `group.dev.herdall.ios`.
/// Strictly pure Foundation + WidgetKit (never links `HerdallShared` into the widget extension).
struct HerdallWidgetSnapshot: Codable, Equatable, Hashable {
    let hostName: String
    let updatedAtMs: Int64
    let waitingCount: Int
    let runningCount: Int
    let errorCount: Int
    let primaryDeepLinkUri: String
    let items: [HerdallActivityAttributes.QueueItem]

    static let empty = HerdallWidgetSnapshot(
        hostName: "Herdall",
        updatedAtMs: 0,
        waitingCount: 0,
        runningCount: 0,
        errorCount: 0,
        primaryDeepLinkUri: "herdall://",
        items: []
    )
}

enum HerdallWidgetStore {
    static let appGroupId = "group.dev.herdall.ios"
    static let widgetKind = "HerdallMissionHomeWidget"
    private static let storageKey = "herdall.widget.snapshot.v1"
    private static var lastSavedKey: DedupeKey?

    private struct DedupeKey: Equatable {
        let hostName: String
        let waitingCount: Int
        let runningCount: Int
        let errorCount: Int
        let primaryDeepLinkUri: String
        let items: [HerdallActivityAttributes.QueueItem]
    }

    static func save(_ snapshot: HerdallWidgetSnapshot) {
        let key = DedupeKey(
            hostName: snapshot.hostName,
            waitingCount: snapshot.waitingCount,
            runningCount: snapshot.runningCount,
            errorCount: snapshot.errorCount,
            primaryDeepLinkUri: snapshot.primaryDeepLinkUri,
            items: snapshot.items
        )
        if key == lastSavedKey { return }
        lastSavedKey = key

        guard let defaults = UserDefaults(suiteName: appGroupId),
              let data = try? JSONEncoder().encode(snapshot)
        else { return }
        defaults.set(data, forKey: storageKey)
        WidgetCenter.shared.reloadTimelines(ofKind: widgetKind)
    }

    static func clear() {
        lastSavedKey = nil
        if let defaults = UserDefaults(suiteName: appGroupId) {
            defaults.removeObject(forKey: storageKey)
        }
        WidgetCenter.shared.reloadTimelines(ofKind: widgetKind)
    }

    static func load() -> HerdallWidgetSnapshot? {
        guard let defaults = UserDefaults(suiteName: appGroupId),
              let data = defaults.data(forKey: storageKey),
              let decoded = try? JSONDecoder().decode(HerdallWidgetSnapshot.self, from: data)
        else { return nil }
        return decoded
    }
}
