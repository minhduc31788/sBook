import Foundation

enum LogManager {
    static var documentsURL: URL {
        FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
    }

    static var logsDirURL: URL {
        documentsURL.appendingPathComponent("logs", isDirectory: true)
    }

    static func installCrashHandlers() {
        try? FileManager.default.createDirectory(at: logsDirURL, withIntermediateDirectories: true)

        NSSetUncaughtExceptionHandler { exception in
            let text = """
            [UncaughtException] \(Date())
            Name: \(exception.name.rawValue)
            Reason: \(exception.reason ?? "unknown")
            Stack: \(exception.callStackSymbols.joined(separator: "\n"))

            """
            appendCrash(text)
        }

        let signals: [Int32] = [SIGABRT, SIGILL, SIGSEGV, SIGFPE, SIGBUS]
        for sig in signals {
            signal(sig) { signum in
                let text = "[Signal \(signum)] \(Date())\n"
                appendCrash(text)
                Darwin.signal(signum, SIG_DFL)
                Darwin.raise(signum)
            }
        }
    }

    static func log(_ level: String, _ message: String) {
        try? FileManager.default.createDirectory(at: logsDirURL, withIntermediateDirectories: true)
        let fileURL = logsDirURL.appendingPathComponent("app.log")
        let line = "[\(ISO8601DateFormatter().string(from: Date()))] [\(level)] \(message)\n"
        guard let data = line.data(using: .utf8) else { return }

        if FileManager.default.fileExists(atPath: fileURL.path),
           let handle = try? FileHandle(forWritingTo: fileURL) {
            defer { try? handle.close() }
            try? handle.seekToEnd()
            try? handle.write(contentsOf: data)
        } else {
            try? data.write(to: fileURL)
        }
    }

    private static func appendCrash(_ text: String) {
        let crashURL = logsDirURL.appendingPathComponent("crash.log")
        guard let data = text.data(using: .utf8) else { return }
        if FileManager.default.fileExists(atPath: crashURL.path),
           let handle = try? FileHandle(forWritingTo: crashURL) {
            defer { try? handle.close() }
            try? handle.seekToEnd()
            try? handle.write(contentsOf: data)
        } else {
            try? data.write(to: crashURL)
        }
    }
}
