import FirebaseCore
import FirebaseCrashlytics
import Foundation
import Observation

/// Crash reports leave the phone only with a yes: once for each report, or for all with the switch in
/// Settings. Until then they lie in the app's own files. No user id, key or log line is ever added,
/// because those could name a session or a computer.
@MainActor @Observable
final class CrashReports {
    enum Answer { case send, alwaysSend, delete }

    static let shared = CrashReports()
    private static let enabledKey = "herdall.ios.crashReports.v1"

    /// False in a build without `GoogleService-Info.plist`; there is nothing to offer then.
    private(set) var isAvailable = false
    /// A report of an earlier run waits for an answer.
    var asks = false

    var isEnabled = UserDefaults.standard.bool(forKey: CrashReports.enabledKey) {
        didSet {
            UserDefaults.standard.set(isEnabled, forKey: Self.enabledKey)
            guard isAvailable else { return }
            Crashlytics.crashlytics().setCrashlyticsCollectionEnabled(isEnabled)
            if isEnabled { asks = false }
        }
    }

    private init() {}

    /// Has to run while the app launches, so that early crashes are caught too.
    func start() {
        guard !isAvailable,
              let path = Bundle.main.path(forResource: "GoogleService-Info", ofType: "plist"),
              let options = FirebaseOptions(contentsOfFile: path)
        else { return }
        FirebaseApp.configure(options: options)
        isAvailable = true
        let crashlytics = Crashlytics.crashlytics()
        crashlytics.setCrashlyticsCollectionEnabled(isEnabled)
        guard !isEnabled else { return }
        crashlytics.checkForUnsentReports { [weak self] found in
            Task { @MainActor in
                guard let self, !self.isEnabled else { return }
                self.asks = found
            }
        }
    }

    func answer(_ answer: Answer) {
        asks = false
        guard isAvailable else { return }
        switch answer {
        case .send: Crashlytics.crashlytics().sendUnsentReports()
        case .alwaysSend: isEnabled = true
        case .delete: Crashlytics.crashlytics().deleteUnsentReports()
        }
    }
}
