import SwiftUI
import WidgetKit

@main
struct HerdallWidgetExtensionLauncher {
    static func main() {
        if #available(iOS 18.0, *) {
            HerdallWidgetBundleV18.main()
        } else {
            HerdallWidgetBundleLegacy.main()
        }
    }
}

private struct HerdallWidgetBundleLegacy: WidgetBundle {
    var body: some Widget {
        HerdallLiveActivityWidget()
        HerdallHomeWidget()
    }
}

@available(iOS 18.0, *)
private struct HerdallWidgetBundleV18: WidgetBundle {
    var body: some Widget {
        HerdallLiveActivityWidgetV18()
        HerdallHomeWidget()
    }
}
