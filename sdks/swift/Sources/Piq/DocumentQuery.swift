import Foundation

/// A query of a ``DocumentCollection``. Each method returns a changed copy.
public struct DocumentQuery: Equatable, Sendable {
    public enum Direction: String, Sendable {
        case ascending = "asc"
        case descending = "desc"
    }

    /// How to name the values in a row.
    public enum Keys: String, Sendable {
        /// The last part of the path, such as `slug`.
        case name
        /// The full path, such as `params.slug`. This allows paths that end
        /// in the same name.
        case path
    }

    struct SortKey: Equatable {
        let path: String
        let direction: Direction
    }

    let collection: DocumentCollection
    var scan: [String: Constraint] = [:]
    var filter: [String: Constraint] = [:]
    var sort: [SortKey] = []
    var limit: Int?
    var select: [String] = []

    /// Keeps files whose path matches. This does not open any files, so use it
    /// before ``filter(_:_:)`` where you can.
    ///
    /// - Parameter param: A name from the collection's path, such as `year`.
    public func scan(_ param: String, _ constraint: Constraint) -> Self {
        with { $0.scan[param] = constraint }
    }

    /// Keeps documents whose frontmatter matches. This has to read each file
    /// that the scan keeps.
    ///
    /// - Parameter field: A name from the frontmatter, such as `status`.
    public func filter(_ field: String, _ constraint: Constraint) -> Self {
        with { $0.filter[field] = constraint }
    }

    /// Sorts by a path such as `params.slug`. Later calls sort the documents
    /// that are equal so far. Missing values come last in both directions.
    public func sort(_ path: String, _ direction: Direction = .ascending) -> Self {
        with { $0.sort.append(SortKey(path: path, direction: direction)) }
    }

    /// Returns at most this many rows.
    public func limit(_ count: Int) -> Self {
        with { $0.limit = count }
    }

    /// Adds values to the rows. These are the paths:
    ///
    /// - `params.<name>` is a part of the file's path.
    /// - `frontmatter.<name>` is a frontmatter field.
    /// - `body.raw`, `body.html` and `body.headings` are the text after the
    ///   frontmatter.
    /// - `file.path` is the file itself.
    /// - `params.*`, `frontmatter.*` and `body.*` are every value of that kind.
    public func select(_ paths: String...) -> Self {
        select(paths)
    }

    /// Adds values to the rows. See ``select(_:)-(String...)``.
    public func select(_ paths: [String]) -> Self {
        with { $0.select += paths }
    }

    private func with(_ change: (inout Self) -> Void) -> Self {
        var copy = self
        change(&copy)
        return copy
    }
}

// MARK: - Results

extension DocumentQuery {
    /// Runs the query, and blocks the thread until it finishes.
    ///
    /// Rows decode from the names of the selected values. Use an optional
    /// property for a field that some documents lack. To read any field, decode
    /// to `[String: DocumentValue]`.
    ///
    /// - Throws: ``PiqError`` when the query is not valid or a file cannot be
    ///   read, and `DecodingError` when a row does not fit the type.
    public func rows<Row: Decodable>(as type: Row.Type, keys: Keys = .name) throws -> [Row] {
        let response = try Engine.run(self, keys: keys)
        return try JSONDecoder().decode(Response<Row>.self, from: response).get()
    }

    /// Runs the query on another thread.
    ///
    /// Rows decode from the names of the selected values. Use an optional
    /// property for a field that some documents lack. To read any field, decode
    /// to `[String: DocumentValue]`.
    ///
    /// - Throws: ``PiqError`` when the query is not valid or a file cannot be
    ///   read, and `DecodingError` when a row does not fit the type.
    public func rows<Row: Decodable & Sendable>(
        as type: Row.Type, keys: Keys = .name
    ) async throws -> [Row] {
        // Queries wait for the disk, which would block one of the few threads
        // that Swift shares between tasks
        try await withCheckedThrowingContinuation { continuation in
            DispatchQueue.global().async {
                continuation.resume(with: Result { try self.rows(as: type, keys: keys) })
            }
        }
    }

    /// Runs the query for its first row, and blocks the thread until it
    /// finishes. Returns nil when no document matches.
    public func first<Row: Decodable>(as type: Row.Type, keys: Keys = .name) throws -> Row? {
        try limit(min(limit ?? 1, 1)).rows(as: type, keys: keys).first
    }

    /// Runs the query for its first row on another thread. Returns nil when no
    /// document matches.
    public func first<Row: Decodable & Sendable>(
        as type: Row.Type, keys: Keys = .name
    ) async throws -> Row? {
        try await limit(min(limit ?? 1, 1)).rows(as: type, keys: keys).first
    }
}

private struct Response<Row: Decodable>: Decodable {
    struct Failure: Decodable {
        let message: String
        let file: String?
    }

    let rows: [Row]?
    let error: Failure?

    func get() throws -> [Row] {
        if let error { throw PiqError(message: error.message, file: error.file) }
        return rows ?? []
    }
}
