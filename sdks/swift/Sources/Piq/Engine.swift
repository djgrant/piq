import CPiq
import Foundation

/// The Rust engine. See `crates/piq-ffi/include/piq.h` for the JSON format.
enum Engine {
    static func run(_ query: DocumentQuery, keys: DocumentQuery.Keys) throws -> Data {
        let collection = query.collection
        let request = try JSONEncoder().encode(
            Request(
                collection: .init(base: collection.base, path: collection.path),
                query: query.options, keys: keys.rawValue))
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

    let root = FileManager.default.currentDirectoryPath
    let collection: Collection
    let query: DocumentQuery.Options
    let keys: String
}
