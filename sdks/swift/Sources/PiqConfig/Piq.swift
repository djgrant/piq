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

        struct Field: Equatable {
            let name: String
            var type: FieldType?
            var optional = false
            var description: String?
        }

        enum FieldType: String {
            case string, number, boolean, array, object
        }

        let base: String
        let path: String
        let fields: [Field]
        let body: [BodyPart]

        /// Describes the markdown files under a directory.
        ///
        /// - Parameters:
        ///   - base: The directory to search. A relative path starts at the
        ///     directory that holds the config.
        ///   - path: The pattern of file paths under `base`, such as
        ///     `{year}/{slug}.md`.
        ///   - frontmatter: The type that describes each document's
        ///     frontmatter. `piq <collection> --schema` shows its fields with
        ///     their types, and shows optional properties as optional.
        ///   - descriptions: What fields mean, by the name that documents use.
        ///   - body: The body parts that queries may select.
        /// - Throws: ``Failure`` when the type's fields cannot be found, or
        ///   there is a description for a field that the type does not have.
        public static func markdown<Frontmatter: Decodable>(
            base: String,
            path: String,
            frontmatter: Frontmatter.Type,
            descriptions: [String: String] = [:],
            body: [BodyPart] = []
        ) throws -> Collection {
            var fields = try findFields(of: frontmatter)
            let unknown = Set(descriptions.keys).subtracting(fields.map(\.name))
            if let name = unknown.min() {
                throw Failure(
                    description: "There is a description for '\(name)', which is not a field of "
                        + "\(frontmatter).")
            }
            for index in fields.indices {
                fields[index].description = descriptions[fields[index].name]
            }
            return Collection(base: base, path: path, fields: fields, body: body)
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
                    ("fields", array(collection.fields.map(describe))),
                    ("body", array(collection.body.map { quote($0.rawValue) })),
                ])
            )
        }
        return object([
            ("version", "1"), ("inputs", array(inputs)), ("collections", object(collections)),
        ])
    }
}

private func describe(_ field: Piq.Collection.Field) -> String {
    var details = [("name", quote(field.name))]
    if let type = field.type { details.append(("type", quote(type.rawValue))) }
    if field.optional { details.append(("optional", "true")) }
    if let description = field.description { details.append(("description", quote(description))) }
    return object(details)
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

// MARK: - Fields

/// Returns the fields that a type decodes, in order.
///
/// Swift has no way to list a type's fields without an instance of it. Instead,
/// this decodes the type from placeholder values and records each key that it
/// asks for.
private func findFields<T: Decodable>(of type: T.Type) throws -> [Piq.Collection.Field] {
    let recorder = Recorder()
    do {
        _ = try T(from: PlaceholderDecoder(recorder: recorder))
    } catch {
        let field = recorder.fields.last.map { " after the field '\($0.name)'" } ?? ""
        throw Piq.Failure(
            description: "Cannot read the fields of \(type)\(field). "
                + "Enums must be CaseIterable, and custom decoding must accept "
                + "empty values. (\(error))"
        )
    }
    return recorder.fields
}

private final class Recorder {
    private(set) var fields: [Piq.Collection.Field] = []

    /// Adds a field, or what is newly known about it.
    func record(_ key: CodingKey, type: Piq.Collection.FieldType? = nil, optional: Bool = false) {
        let name = key.stringValue
        let index = fields.firstIndex { $0.name == name } ?? fields.endIndex
        if index == fields.endIndex {
            fields.append(Piq.Collection.Field(name: name))
        }
        fields[index].type = fields[index].type ?? type
        fields[index].optional = fields[index].optional || optional
    }
}

/// Returns the type of the JSON value that a Swift type decodes from.
private func findType<T: Decodable>(of type: T.Type) -> Piq.Collection.FieldType? {
    // Foundation's decoders treat these types specially, so the values that
    // they ask for are not what documents contain
    if ["Date", "Data", "Decimal", "URL"].contains(String(describing: type)) { return nil }
    let request = Request()
    // This fails for an enum, after it has asked for its raw value
    _ = try? T(from: PlaceholderDecoder(recorder: nil, request: request))
    return request.type
}

/// Remembers the first value that a type asks a decoder for.
private final class Request {
    private(set) var type: Piq.Collection.FieldType?

    func record(_ type: Piq.Collection.FieldType) {
        self.type = self.type ?? type
    }
}

/// Gives every field an empty value. Only the outermost keys are recorded, so
/// nested decoders have no recorder.
private struct PlaceholderDecoder: Decoder {
    let recorder: Recorder?
    var request: Request?
    let codingPath: [CodingKey] = []
    let userInfo: [CodingUserInfoKey: Any] = [:]

    func container<Key: CodingKey>(keyedBy: Key.Type) -> KeyedDecodingContainer<Key> {
        request?.record(.object)
        return KeyedDecodingContainer(PlaceholderFields(recorder: recorder))
    }

    func unkeyedContainer() -> UnkeyedDecodingContainer {
        request?.record(.array)
        return EmptyList()
    }

    func singleValueContainer() -> SingleValueDecodingContainer {
        PlaceholderValue(request: request)
    }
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
        recorder?.record(key, type: findType(of: type))
        return try placeholder(type)
    }

    private func absent<T: Decodable>(_ key: Key) -> T? {
        recorder?.record(key, type: findType(of: T.self), optional: true)
        return nil
    }

    // The protocol has a default version of each of these, which Swift prefers
    // to the generic one
    func decodeIfPresent<T: Decodable>(_: T.Type, forKey key: Key) -> T? { absent(key) }
    func decodeIfPresent(_: Bool.Type, forKey key: Key) -> Bool? { absent(key) }
    func decodeIfPresent(_: String.Type, forKey key: Key) -> String? { absent(key) }
    func decodeIfPresent(_: Double.Type, forKey key: Key) -> Double? { absent(key) }
    func decodeIfPresent(_: Float.Type, forKey key: Key) -> Float? { absent(key) }
    func decodeIfPresent(_: Int.Type, forKey key: Key) -> Int? { absent(key) }
    func decodeIfPresent(_: Int8.Type, forKey key: Key) -> Int8? { absent(key) }
    func decodeIfPresent(_: Int16.Type, forKey key: Key) -> Int16? { absent(key) }
    func decodeIfPresent(_: Int32.Type, forKey key: Key) -> Int32? { absent(key) }
    func decodeIfPresent(_: Int64.Type, forKey key: Key) -> Int64? { absent(key) }
    func decodeIfPresent(_: UInt.Type, forKey key: Key) -> UInt? { absent(key) }
    func decodeIfPresent(_: UInt8.Type, forKey key: Key) -> UInt8? { absent(key) }
    func decodeIfPresent(_: UInt16.Type, forKey key: Key) -> UInt16? { absent(key) }
    func decodeIfPresent(_: UInt32.Type, forKey key: Key) -> UInt32? { absent(key) }
    func decodeIfPresent(_: UInt64.Type, forKey key: Key) -> UInt64? { absent(key) }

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
    let request: Request?
    let codingPath: [CodingKey] = []

    func decodeNil() -> Bool { true }

    func decode(_: Bool.Type) -> Bool {
        request?.record(.boolean)
        return false
    }

    func decode(_: String.Type) -> String {
        request?.record(.string)
        return ""
    }

    func decode(_: Double.Type) -> Double { number() }
    func decode(_: Float.Type) -> Float { number() }
    func decode(_: Int.Type) -> Int { number() }
    func decode(_: Int8.Type) -> Int8 { number() }
    func decode(_: Int16.Type) -> Int16 { number() }
    func decode(_: Int32.Type) -> Int32 { number() }
    func decode(_: Int64.Type) -> Int64 { number() }
    func decode(_: UInt.Type) -> UInt { number() }
    func decode(_: UInt8.Type) -> UInt8 { number() }
    func decode(_: UInt16.Type) -> UInt16 { number() }
    func decode(_: UInt32.Type) -> UInt32 { number() }
    func decode(_: UInt64.Type) -> UInt64 { number() }

    func decode<T: Decodable>(_ type: T.Type) throws -> T {
        if let type = findType(of: type) { request?.record(type) }
        return try placeholder(type)
    }

    private func number<T: Numeric>() -> T {
        request?.record(.number)
        return 0
    }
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
