import CPiq
import Foundation

/// The Rust engine. See `crates/piq-ffi/include/piq.h` for the JSON format.
enum Engine {
    static func run(_ query: DocumentQuery, keys: DocumentQuery.Keys) throws -> Data {
        let request = try JSONEncoder().encode(Request(query, keys: keys))
        let response = request.withUnsafeBytes { bytes in
            piq_query(bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count)
        }
        guard let response else { throw PiqError(message: "The piq engine failed", file: nil) }
        return Data(
            bytesNoCopy: response, count: strlen(response),
            deallocator: .custom { pointer, _ in
                piq_free(pointer.assumingMemoryBound(to: CChar.self))
            })
    }
}

private struct Request: Encodable {
    struct Collection: Encodable {
        let base: String
        let path: String
        // What `body.*` selects
        let body = ["raw", "html", "headings"]
    }

    struct SortKey: Encodable {
        let path: String
        let direction: String
    }

    struct Query: Encodable {
        let scan: [String: Constraint]
        let filter: [String: Constraint]
        let sort: [SortKey]
        let limit: Int?
        let select: [String]
    }

    let root = FileManager.default.currentDirectoryPath
    let collection: Collection
    let query: Query
    let keys: String

    init(_ query: DocumentQuery, keys: DocumentQuery.Keys) {
        collection = Collection(base: query.collection.base, path: query.collection.path)
        self.query = Query(
            scan: query.scan,
            filter: query.filter,
            sort: query.sort.map { SortKey(path: $0.path, direction: $0.direction.rawValue) },
            limit: query.limit,
            select: query.select
        )
        self.keys = keys.rawValue
    }
}
