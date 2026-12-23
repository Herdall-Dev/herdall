import Foundation
import WidgetKit

/// What the home screen widget shows. The app writes it into the App Group; the extension reads it.
struct HerdallWidgetSnapshot: Codable, Hashable {
    var updatedAtMs: Int64
    var counts = GlanceCounts()
    var items: [GlanceItem] = []
}

enum HerdallWidgetStore {
    static let widgetKind = "HerdallMissionHomeWidget"
    private static let appGroupId = "group.dev.herdall.ios"
    private static let storageKey = "herdall.widget.snapshot.v2"
    private static let oldStorageKey = "herdall.widget.snapshot.v1"

    /// The same content is written again only to keep it fresh, and rarely: reloads are rationed.
    private static let refreshAfterMs: Int64 = 10 * 60 * 1000
    private static var lastSaved: HerdallWidgetSnapshot?

    static func save(_ snapshot: HerdallWidgetSnapshot) {
        if let last = lastSaved, last.counts == snapshot.counts, last.items == snapshot.items,
           snapshot.updatedAtMs - last.updatedAtMs < refreshAfterMs
        {
            return
        }
        guard let defaults = UserDefaults(suiteName: appGroupId),
              let data = try? JSONEncoder().encode(snapshot)
        else { return }
        lastSaved = snapshot
        defaults.set(data, forKey: storageKey)
        defaults.removeObject(forKey: oldStorageKey)
        WidgetCenter.shared.reloadTimelines(ofKind: widgetKind)
    }

    static func clear() {
        lastSaved = nil
        let defaults = UserDefaults(suiteName: appGroupId)
        defaults?.removeObject(forKey: storageKey)
        defaults?.removeObject(forKey: oldStorageKey)
        WidgetCenter.shared.reloadTimelines(ofKind: widgetKind)
    }

    static func load() -> HerdallWidgetSnapshot? {
        guard let data = UserDefaults(suiteName: appGroupId)?.data(forKey: storageKey) else { return nil }
        return try? JSONDecoder().decode(HerdallWidgetSnapshot.self, from: data)
    }
}
