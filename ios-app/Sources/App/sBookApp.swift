import SwiftUI

@main
struct sBookApp: App {
    init() {
        LogManager.installCrashHandlers()
        LogManager.log("INFO", "sBook launching")
    }

    var body: some Scene {
        WindowGroup {
            HomePlaceholderView()
        }
    }
}
