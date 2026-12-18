// Describes a project's collections to the piq command.
//
// The command carries this file, and compiles it once for each Swift version.
// It avoids Foundation, which would make every config slower to load.

#if canImport(Darwin)
import Darwin
#elseif canImport(Glibc)
import Glibc
#elseif canImport(Musl)
import Musl
#endif

/// The configuration API for `piq.config.swift`.
///
/// ```swift
/// import PiqConfig
///
/// struct Note: Decodable {
///     let title: String
///     let tags: [String]?
/// }
///
/// Piq.configure { inputs in
///     [
///         "notes": try .markdown(
///             base: inputs.env("NOTES_DIR") ?? "notes",
///             path: "{year}/{slug}.md",
///             frontmatter: Note.self
///         )
///     ]
/// }
/// ```
public enum Piq {
    /// Reports a project's collections to the command that is running this
    /// config. If the closure throws, this prints the error and exits.
    public static func configure(_ collections: (Inputs) throws -> [String: Collection]) {
        do {
            guard let output = variable("PIQ_OUTPUT") else {
                throw Failure(description: "PIQ_OUTPUT must be set. The piq command does this.")
            }
            let inputs = Inputs()
            // This must run first, as it records the inputs
            let result = try collections(inputs)
            try write(manifest(collections: result, inputs: inputs), to: output)
        } catch {
            fputs("\(error)\n", stderr)
            exit(1)
        }
    }

    /// An error in a config.
    public struct Failure: Error, CustomStringConvertible {
        public let description: String
    }

    /// Gives a config access to values outside its source code.
    ///
    /// piq saves a config's result, and runs the config again when a value
    /// read through this changes. It does not notice values read in other
    /// ways.
    public final class Inputs {
        var recorded: [Input] = []

        /// Returns an environment variable, or nil when it is not set.
        public func env(_ name: String) -> String? {
            recorded.append(.env(name))
            return variable(name)
        }

        /// Returns a file's text. A relative path starts at the directory
        /// that holds the config.
        public func file(_ path: String) throws -> String {
            recorded.append(.file(path))
            return try read(path)
        }
    }

    enum Input: Equatable {
        case file(String)
        case env(String)
    }

    /// A set of markdown files and the values that can be read from them.
    public struct Collection {
        /// A part of the document after the frontmatter.
        public enum BodyPart: String {
            case raw, html, headings
        }

        let base: String
        let path: String
        let fields: [String]
        let body: [BodyPart]

        /// Describes the markdown files under a directory.
        ///
        /// - Parameters:
        ///   - base: The directory to search. A relative path starts at the
        ///     directory that holds the config.
        ///   - path: The pattern of file paths under `base`, such as
        ///     `{year}/{slug}.md`.
        ///   - frontmatter: The type that describes each document's
        ///     frontmatter.
        ///   - body: The body parts that queries may select.
        /// - Throws: ``Failure`` when the type's fields cannot be found.
        public static func markdown<Frontmatter: Decodable>(
            base: String,
            path: String,
            frontmatter: Frontmatter.Type,
            body: [BodyPart] = []
        ) throws -> Collection {
            Collection(base: base, path: path, fields: try fieldNames(of: frontmatter), body: body)
        }
    }

    /// Returns the manifest as JSON. See `spec/README.md` in the piq
    /// repository for the format.
    static func manifest(collections: [String: Collection], inputs: Inputs) -> String {
        let inputs = inputs.recorded.map { input in
            switch input {
            case .file(let path): return object([("type", quote("file")), ("path", quote(path))])
            case .env(let name): return object([("type", quote("env")), ("name", quote(name))])
            }
        }
        // Dictionaries have no order, so sort to keep the output the same
        let collections = collections.sorted { $0.key < $1.key }.map { name, collection in
            (
                name,
                object([
                    ("base", quote(collection.base)),
                    ("path", quote(collection.path)),
                    ("fields", array(collection.fields.map(quote))),
                    ("body", array(collection.body.map { quote($0.rawValue) })),
                ])
            )
        }
        return object([
            ("version", "1"), ("inputs", array(inputs)), ("collections", object(collections)),
        ])
    }
}

// MARK: - Files and JSON

private func variable(_ name: String) -> String? {
    getenv(name).map { String(cString: $0) }
}

private func read(_ path: String) throws -> String {
    guard let file = fopen(path, "rb") else {
        throw Piq.Failure(description: "Cannot read \(path): \(String(cString: strerror(errno)))")
    }
    defer { fclose(file) }
    var bytes: [UInt8] = []
    var buffer = [UInt8](repeating: 0, count: 65536)
    while true {
        let count = fread(&buffer, 1, buffer.count, file)
        if count == 0 { break }
        bytes += buffer[..<count]
    }
    return String(decoding: bytes, as: UTF8.self)
}

private func write(_ text: String, to path: String) throws {
    guard let file = fopen(path, "wb") else {
        throw Piq.Failure(description: "Cannot write \(path): \(String(cString: strerror(errno)))")
    }
    let written = fputs(text, file)
    // Closing flushes, so it can fail too
    if fclose(file) != 0 || written < 0 {
        throw Piq.Failure(description: "Cannot write \(path)")
    }
}

private func array(_ items: [String]) -> String {
    "[" + items.joined(separator: ",") + "]"
}

private func object(_ fields: [(String, String)]) -> String {
    "{" + fields.map { quote($0) + ":" + $1 }.joined(separator: ",") + "}"
}

private func quote(_ text: String) -> String {
    var out = "\""
    for scalar in text.unicodeScalars {
        switch scalar {
        case "\"": out += "\\\""
        case "\\": out += "\\\\"
        case "\0"..<" ":
            let hex = String(scalar.value, radix: 16)
            out += "\\u" + String(repeating: "0", count: 4 - hex.count) + hex
        default: out.unicodeScalars.append(scalar)
        }
    }
    return out + "\""
}

// MARK: - Field names

/// Returns the names that a type decodes, in order.
///
/// Swift has no way to list a type's fields without an instance of it. Instead,
/// this decodes the type from placeholder values and records each key that it
/// asks for.
private func fieldNames<T: Decodable>(of type: T.Type) throws -> [String] {
    let recorder = Recorder()
    do {
        _ = try T(from: PlaceholderDecoder(recorder: recorder))
    } catch {
        let field = recorder.names.last.map { " after the field '\($0)'" } ?? ""
        throw Piq.Failure(
            description: "Cannot read the fields of \(type)\(field). "
                + "Enums must be CaseIterable, and custom decoding must accept "
                + "empty values. (\(error))"
        )
    }
    return recorder.names
}

private final class Recorder {
    private(set) var names: [String] = []

    func record(_ key: CodingKey) {
        if !names.contains(key.stringValue) {
            names.append(key.stringValue)
        }
    }
}

/// Gives every field an empty value. Only the outermost keys are recorded, so
/// nested decoders have no recorder.
private struct PlaceholderDecoder: Decoder {
    let recorder: Recorder?
    let codingPath: [CodingKey] = []
    let userInfo: [CodingUserInfoKey: Any] = [:]

    func container<Key: CodingKey>(keyedBy: Key.Type) -> KeyedDecodingContainer<Key> {
        KeyedDecodingContainer(PlaceholderFields(recorder: recorder))
    }

    func unkeyedContainer() -> UnkeyedDecodingContainer { EmptyList() }

    func singleValueContainer() -> SingleValueDecodingContainer { PlaceholderValue() }
}

private func placeholder<T: Decodable>(_ type: T.Type) throws -> T {
    // An enum rejects empty values, so use one of its cases
    if let cases = type as? any CaseIterable.Type, let first = firstCase(of: cases) as? T {
        return first
    }
    return try T(from: PlaceholderDecoder(recorder: nil))
}

private func firstCase<T: CaseIterable>(of type: T.Type) -> Any? {
    type.allCases.first
}

private struct PlaceholderFields<Key: CodingKey>: KeyedDecodingContainerProtocol {
    let recorder: Recorder?
    let codingPath: [CodingKey] = []
    let allKeys: [Key] = []

    func contains(_ key: Key) -> Bool {
        recorder?.record(key)
        return true
    }

    func decodeNil(forKey key: Key) -> Bool {
        recorder?.record(key)
        return true
    }

    func decode<T: Decodable>(_ type: T.Type, forKey key: Key) throws -> T {
        recorder?.record(key)
        return try placeholder(type)
    }

    func nestedContainer<NestedKey: CodingKey>(
        keyedBy: NestedKey.Type, forKey key: Key
    ) -> KeyedDecodingContainer<NestedKey> {
        recorder?.record(key)
        return KeyedDecodingContainer(PlaceholderFields<NestedKey>(recorder: nil))
    }

    func nestedUnkeyedContainer(forKey key: Key) -> UnkeyedDecodingContainer {
        recorder?.record(key)
        return EmptyList()
    }

    func superDecoder() -> Decoder { PlaceholderDecoder(recorder: nil) }

    func superDecoder(forKey key: Key) -> Decoder {
        recorder?.record(key)
        return PlaceholderDecoder(recorder: nil)
    }
}

private struct PlaceholderValue: SingleValueDecodingContainer {
    let codingPath: [CodingKey] = []

    func decodeNil() -> Bool { true }
    func decode(_: Bool.Type) -> Bool { false }
    func decode(_: String.Type) -> String { "" }
    func decode(_: Double.Type) -> Double { 0 }
    func decode(_: Float.Type) -> Float { 0 }
    func decode(_: Int.Type) -> Int { 0 }
    func decode(_: Int8.Type) -> Int8 { 0 }
    func decode(_: Int16.Type) -> Int16 { 0 }
    func decode(_: Int32.Type) -> Int32 { 0 }
    func decode(_: Int64.Type) -> Int64 { 0 }
    func decode(_: UInt.Type) -> UInt { 0 }
    func decode(_: UInt8.Type) -> UInt8 { 0 }
    func decode(_: UInt16.Type) -> UInt16 { 0 }
    func decode(_: UInt32.Type) -> UInt32 { 0 }
    func decode(_: UInt64.Type) -> UInt64 { 0 }
    func decode<T: Decodable>(_ type: T.Type) throws -> T { try placeholder(type) }
}

private struct EmptyList: UnkeyedDecodingContainer {
    let codingPath: [CodingKey] = []
    let count: Int? = 0
    let isAtEnd = true
    let currentIndex = 0

    private var atEnd: Piq.Failure { Piq.Failure(description: "The placeholder list is empty") }

    func decodeNil() throws -> Bool { throw atEnd }
    func decode<T: Decodable>(_: T.Type) throws -> T { throw atEnd }
    func nestedContainer<Key: CodingKey>(keyedBy: Key.Type) throws -> KeyedDecodingContainer<Key> {
        throw atEnd
    }
    func nestedUnkeyedContainer() throws -> UnkeyedDecodingContainer { throw atEnd }
    func superDecoder() throws -> Decoder { throw atEnd }
}
