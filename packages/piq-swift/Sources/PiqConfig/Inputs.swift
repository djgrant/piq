import Foundation

/// Gives a config access to values outside its source code.
///
/// Every value read through this is recorded. piq saves the config's result
/// and runs the config again when one of those values changes. Values read in
/// other ways are not noticed.
public final class Inputs {
    private let root: URL
    private let environment: [String: String]
    private(set) var recorded: [Input] = []

    init(root: URL, environment: [String: String]) {
        self.root = root
        self.environment = environment
    }

    /// Returns an environment variable, or nil when it is not set.
    public func env(_ name: String) -> String? {
        recorded.append(.env(name: name))
        return environment[name]
    }

    /// Returns a file's text. A relative path starts at the directory that
    /// holds `piq.json`.
    public func file(_ path: String) throws -> String {
        recorded.append(.file(path: path))
        let url = path.hasPrefix("/")
            ? URL(fileURLWithPath: path) : root.appendingPathComponent(path)
        return try String(contentsOf: url, encoding: .utf8)
    }
}
