import Foundation

struct RuntimeSnapshot {
    let statusSummary: String
    let documentsPath: String
}

final class CoreBridge {
    static let shared = CoreBridge()
    private init() {}

    func bootstrap() -> RuntimeSnapshot {
        let docsPath = LogManager.documentsURL.path
        do {
            try FileManager.default.createDirectory(atPath: "\(docsPath)/Extensions", withIntermediateDirectories: true)
            try FileManager.default.createDirectory(atPath: "\(docsPath)/Dictionaries", withIntermediateDirectories: true)
            try FileManager.default.createDirectory(atPath: "\(docsPath)/Config", withIntermediateDirectories: true)
            LogManager.log("INFO", "Bootstrap ready at \(docsPath)")
            return RuntimeSnapshot(
                statusSummary: "sBook Core Ready (iOS)",
                documentsPath: docsPath
            )
        } catch {
            LogManager.log("ERROR", "Bootstrap failed: \(error.localizedDescription)")
            return RuntimeSnapshot(
                statusSummary: "Init Error: \(error.localizedDescription)",
                documentsPath: docsPath
            )
        }
    }
}
