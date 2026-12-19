import Foundation

/// Adds records to a request, as JSON. `JSONEncoder` takes several times longer
/// for the values of many records than the engine takes to query them.
struct RecordWriter {
    private(set) var bytes: [UInt8]
    private let namespaces: [Namespace]

    /// The fields that records need from one of their groups.
    private struct Namespace {
        let key: [UInt8]
        let values: KeyPath<ResolverRecord, [String: DocumentValue]>
        let fields: [(name: String, key: [UInt8])]
    }

    /// - Parameters:
    ///   - request: A JSON object with at least one key.
    ///   - fields: The full paths of the fields to write. Others are left out.
    init(request: Data, fields: [String]) {
        bytes = request.dropLast() + Array(#","records":["#.utf8)
        let groups: [(String, KeyPath<ResolverRecord, [String: DocumentValue]>)] = [
            ("params", \.params), ("frontmatter", \.frontmatter), ("body", \.body), ("file", \.file),
        ]
        namespaces = groups.compactMap { namespace, values in
            let names = fields.filter { $0.hasPrefix("\(namespace).") }
                .map { String($0.dropFirst(namespace.count + 1)) }
            guard !names.isEmpty else { return nil }
            return Namespace(
                key: Self.key(namespace), values: values, fields: names.map { ($0, Self.key($0)) })
        }
    }

    private static func key(_ name: String) -> [UInt8] {
        var key: [UInt8] = []
        append(name, to: &key)
        return key + [UInt8(ascii: ":")]
    }

    /// Writes the records and ends the request.
    mutating func write(_ records: [ResolverRecord]) throws {
        for record in records {
            bytes.append(UInt8(ascii: "{"))
            for namespace in namespaces {
                let values = record[keyPath: namespace.values]
                bytes += namespace.key
                bytes.append(UInt8(ascii: "{"))
                for field in namespace.fields {
                    guard let value = values[field.name] else { continue }
                    bytes += field.key
                    try write(value)
                    bytes.append(UInt8(ascii: ","))
                }
                end(with: "}")
                bytes.append(UInt8(ascii: ","))
            }
            end(with: "}")
            bytes.append(UInt8(ascii: ","))
        }
        end(with: "]")
        bytes.append(UInt8(ascii: "}"))
    }

    /// Ends a list or an object, and replaces the comma after its last item.
    private mutating func end(with bracket: Unicode.Scalar) {
        if bytes.last == UInt8(ascii: ",") { bytes.removeLast() }
        bytes.append(UInt8(ascii: bracket))
    }

    private mutating func write(_ value: DocumentValue) throws {
        switch value {
        case .null: bytes += "null".utf8
        case .bool(let value): bytes += (value ? "true" : "false").utf8
        case .number(let number):
            guard number.isFinite else {
                throw PiqError(message: "A record contains \(number), which is not a valid number", file: nil)
            }
            // The engine would return `2.0` as it is, and older versions of
            // Foundation do not decode that as an integer
            if let integer = Int64(exactly: number), integer != 0 {
                bytes += String(integer).utf8
            } else {
                bytes += (number == 0 ? (number.sign == .minus ? "-0" : "0") : "\(number)").utf8
            }
        case .string(let text): Self.append(text, to: &bytes)
        case .array(let items):
            bytes.append(UInt8(ascii: "["))
            for item in items {
                try write(item)
                bytes.append(UInt8(ascii: ","))
            }
            end(with: "]")
        case .object(let fields):
            bytes.append(UInt8(ascii: "{"))
            for (name, value) in fields {
                Self.append(name, to: &bytes)
                bytes.append(UInt8(ascii: ":"))
                try write(value)
                bytes.append(UInt8(ascii: ","))
            }
            end(with: "}")
        }
    }

    private static func append(_ text: String, to bytes: inout [UInt8]) {
        let quote = UInt8(ascii: "\"")
        bytes.append(quote)
        var text = text
        text.withUTF8 { utf8 in
            // Copies the text between the characters that JSON has to escape
            var start = 0
            for (index, byte) in utf8.enumerated()
            where byte < 0x20 || byte == quote || byte == UInt8(ascii: "\\") {
                bytes += utf8[start..<index]
                // Bodies have many line breaks, so this does not create a `String`
                bytes += escapePrefix
                bytes.append(hexDigits[Int(byte >> 4)])
                bytes.append(hexDigits[Int(byte & 0xf)])
                start = index + 1
            }
            bytes += utf8[start...]
        }
        bytes.append(quote)
    }
}

private let escapePrefix = Array("\\u00".utf8)
private let hexDigits = Array("0123456789abcdef".utf8)
