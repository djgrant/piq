/// Thrown when the fields of a frontmatter type cannot be found.
public struct SchemaError: Error, CustomStringConvertible {
    public let description: String
}

/// Returns the names that a type decodes, in order.
///
/// Swift has no way to list a type's fields without an instance of it. Instead,
/// this decodes the type from placeholder values and records each key that it
/// asks for.
func fieldNames<T: Decodable>(of type: T.Type) throws -> [String] {
    let recorder = Recorder()
    do {
        _ = try T(from: PlaceholderDecoder(recorder: recorder))
    } catch {
        let field = recorder.names.last.map { " after the field '\($0)'" } ?? ""
        throw SchemaError(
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

    private var atEnd: SchemaError { SchemaError(description: "The placeholder list is empty") }

    func decodeNil() throws -> Bool { throw atEnd }
    func decode<T: Decodable>(_: T.Type) throws -> T { throw atEnd }
    func nestedContainer<Key: CodingKey>(keyedBy: Key.Type) throws -> KeyedDecodingContainer<Key> {
        throw atEnd
    }
    func nestedUnkeyedContainer() throws -> UnkeyedDecodingContainer { throw atEnd }
    func superDecoder() throws -> Decoder { throw atEnd }
}
