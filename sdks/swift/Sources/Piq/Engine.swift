import CPiq
import Foundation

/// The Rust engine. See `crates/piq-ffi/include/piq.h` for the JSON format.
enum Engine {
    /// Queries files.
    static func query<Row: Decodable>(
        _ collection: DocumentCollection, _ options: DocumentQuery.Options, keys: DocumentQuery.Keys
    ) throws -> [Row] {
        let request = FilesRequest(
            collection: .init(base: collection.base, path: collection.path),
            query: options, keys: keys.rawValue)
        return try call(piq_query, JSONEncoder().encode(request), as: Rows<Row>.self).rows
    }

    /// Checks a query for a resolver, and returns what to ask the resolver for.
    static func prepare(
        _ options: DocumentQuery.Options, fields: [String], keys: DocumentQuery.Keys
    ) throws -> Prepared {
        let request = RecordsRequest(
            fields: fields, query: options, keys: keys.rawValue, searched: nil)
        return try call(piq_prepare_records, JSONEncoder().encode(request), as: Prepared.self)
    }

    /// Queries the records of a resolver.
    ///
    /// - Parameter fields: Every field that the resolver has.
    static func query<Row: Decodable>(
        _ resolved: Resolved, _ prepared: Prepared, _ options: DocumentQuery.Options,
        fields: [String], keys: DocumentQuery.Keys
    ) throws -> [Row] {
        let request = RecordsRequest(
            fields: fields, query: options, keys: keys.rawValue, searched: resolved.searched)
        var json = RecordWriter(
            request: try JSONEncoder().encode(request),
            fields: resolved.searched ? prepared.fieldsWithoutSearch : prepared.fields)
        try json.write(resolved.records)
        return try call(piq_query_records, json.bytes, as: Rows<Row>.self).rows
    }

    private typealias Function = (UnsafePointer<UInt8>?, Int) -> UnsafeMutablePointer<CChar>?

    private static func call<Response: Decodable>(
        _ function: Function, _ request: some ContiguousBytes, as type: Response.Type
    ) throws -> Response {
        let response = request.withUnsafeBytes { bytes in
            function(bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count)
        }
        guard let response else { throw PiqError(message: "The piq engine failed", file: nil) }
        let data = Data(
            bytesNoCopy: response, count: strlen(response),
            deallocator: .custom { pointer, _ in
                piq_free(pointer.assumingMemoryBound(to: CChar.self))
            })
        return try JSONDecoder().decode(Answer<Response>.self, from: data).response
    }
}

/// What the engine needs from a resolver.
struct Prepared: Decodable {
    let fields: [String]
    /// The fields that are enough when the resolver has searched the text.
    let fieldsWithoutSearch: [String]
    let limit: Int?
}

private struct Rows<Row: Decodable>: Decodable {
    let rows: [Row]
}

/// A response from the engine. Decoding it throws the engine's error when there
/// is one.
private struct Answer<Response: Decodable>: Decodable {
    struct Failure: Decodable {
        let message: String
        let file: String?
    }
    enum CodingKeys: CodingKey { case error }

    let response: Response

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        if let error = try container.decodeIfPresent(Failure.self, forKey: .error) {
            throw PiqError(message: error.message, file: error.file)
        }
        response = try Response(from: decoder)
    }
}

private struct FilesRequest: Encodable {
    struct Collection: Encodable {
        let base: String
        let path: String
        // What `body.*` selects
        let body = ["raw", "html", "headings"]
    }

    let root = FileManager.default.currentDirectoryPath
    let collection: Collection
    let query: DocumentQuery.Options
    let keys: String
}

private struct RecordsRequest: Encodable {
    let fields: [String]
    let query: DocumentQuery.Options
    let keys: String
    /// Nil before the resolver has returned.
    let searched: Bool?
}
