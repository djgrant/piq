import Foundation

/// Describes a project's collections to the piq command.
///
/// Call this from the main file of an executable target, and name that
/// executable in `piq.json`:
///
/// ```json
/// { "generator": { "command": ["swift", "run", "--quiet", "piq-config"] } }
/// ```
///
/// ```swift
/// struct Note: Decodable {
///     let title: String
///     let tags: [String]?
/// }
///
/// try configurePiq { inputs in
///     [
///         "notes": try .markdown(
///             base: inputs.env("NOTES_DIR") ?? "notes",
///             path: "{year}/{slug}.md",
///             frontmatter: Note.self
///         )
///     ]
/// }
/// ```
///
/// - Parameter sourceFile: A file in the package to track for changes. The
///   default is the calling file.
public func configurePiq(
    sourceFile: String = #filePath,
    _ collections: (Inputs) throws -> [String: Collection]
) throws {
    let environment = ProcessInfo.processInfo.environment
    guard let config = environment["PIQ_CONFIG"], let output = environment["PIQ_OUTPUT"] else {
        throw ConfigurationError(
            description: "PIQ_CONFIG and PIQ_OUTPUT must be set. The piq command does this."
        )
    }
    let root = URL(fileURLWithPath: config).deletingLastPathComponent()
    let inputs = Inputs(root: root, environment: environment)
    let sources = packageSources(containing: URL(fileURLWithPath: sourceFile))
    // This must run first, as it records the inputs
    let result = try collections(inputs)
    let encoder = JSONEncoder()
    // Dictionaries have no order, so sort to keep the output the same
    encoder.outputFormatting = .sortedKeys
    try encoder.encode(Manifest(inputs: sources + inputs.recorded, collections: result))
        .write(to: URL(fileURLWithPath: output))
}

struct ConfigurationError: Error, CustomStringConvertible {
    let description: String
}

/// Lists everything in a Swift package that could change a config's result:
/// its package files, its sources, and the directories that hold them, so that
/// a new file is noticed.
func packageSources(containing file: URL) -> [Input] {
    let files = FileManager.default
    var package = file.deletingLastPathComponent()
    while !files.fileExists(atPath: package.appendingPathComponent("Package.swift").path) {
        guard package.path != "/" else { return [.file(path: file.path)] }
        package.deleteLastPathComponent()
    }

    var paths = ["Package.swift", "Package.resolved"].map(package.appendingPathComponent)
    let sources = package.appendingPathComponent("Sources")
    paths.append(sources)
    let entries = files.enumerator(at: sources, includingPropertiesForKeys: [.isDirectoryKey])
    for case let entry as URL in entries ?? .init() {
        let isDirectory = try? entry.resourceValues(forKeys: [.isDirectoryKey]).isDirectory
        if entry.pathExtension == "swift" || isDirectory == true {
            paths.append(entry)
        }
    }
    return paths.map { .file(path: $0.path) }
}
