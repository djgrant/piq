import Foundation

/// A query of a ``DocumentCollection`` or a custom ``Resolver``. Each method
/// returns a changed copy.
public struct DocumentQuery: Sendable {
    public enum Direction: String, Sendable {
        case ascending = "asc"
        case descending = "desc"
    }

    /// How to name the values in a row.
    public enum Keys: String, Sendable {
        /// The last part of the path, such as `slug`.
        case name
        /// The full path, such as `params.slug`. This allows paths that end
        /// in the same name, and wildcards beside other kinds of value.
        case path
    }

    /// A path to sort by.
    public struct SortKey: Equatable, Sendable {
        /// The full path, such as `params.slug`.
        public let path: String
        public let direction: Direction

        public init(path: String, direction: Direction = .ascending) {
            self.path = path
            self.direction = direction
        }
    }

    enum Source {
        case files(DocumentCollection)
        case resolver(any Resolver)
    }

    /// The conditions from every call, which all have to match.
    struct Conditions: Encodable {
        var calls: [Condition] = []

        func encode(to encoder: Encoder) throws {
            // A group cannot be empty
            let value = calls.isEmpty ? [:] : Condition.all(calls).value
            try value.encode(to: encoder)
        }
    }

    /// What the methods have set, in the engine's format.
    struct Options: Encodable {
        var scan = Conditions()
        var filter = Conditions()
        var sort: [SortKey] = []
        var offset: Int?
        var limit: Int?
        var select: [String] = []
    }

    let source: Source
    var options = Options()

    /// Keeps files whose path matches. This does not open any files, so use it
    /// before ``filter(_:_:)`` where you can. When you call this several times,
    /// every constraint has to match, even those on the same param.
    ///
    /// - Parameter param: A name from the collection's path, such as `year`, or
    ///   from the `params` of a custom resolver.
    public func scan(_ param: String, _ constraint: Constraint) -> Self {
        scan(.field(param, constraint))
    }

    /// Keeps files whose path matches a condition, which can be a group.
    /// Earlier scans also have to match.
    public func scan(_ condition: Condition) -> Self {
        with { $0.scan.calls.append(condition) }
    }

    /// Keeps documents whose frontmatter matches. This has to read each file
    /// that the scan keeps. When you call this several times, every constraint
    /// has to match, even those on the same field.
    ///
    /// - Parameter field: A name from the frontmatter, such as `status`.
    public func filter(_ field: String, _ constraint: Constraint) -> Self {
        filter(.field(field, constraint))
    }

    /// Keeps documents whose frontmatter matches a condition, which can be a
    /// group. Earlier filters also have to match.
    public func filter(_ condition: Condition) -> Self {
        with { $0.filter.calls.append(condition) }
    }

    /// Sorts by a path such as `params.slug`. Later calls sort the documents
    /// that are equal so far. Missing values come last in both directions.
    public func sort(_ path: String, _ direction: Direction = .ascending) -> Self {
        with { $0.sort.append(SortKey(path: path, direction: direction)) }
    }

    /// Leaves out this many rows from the start, after sorting and before the
    /// limit. A later call replaces this number.
    public func offset(_ count: Int) -> Self {
        with { $0.offset = count }
    }

    /// Returns at most this many rows. A later call replaces this number.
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
    ///
    /// For a custom resolver, these are the paths in ``Resolver/fields``.
    public func select(_ paths: String...) -> Self {
        select(paths)
    }

    /// Adds values to the rows. See ``select(_:)-(String...)``.
    public func select(_ paths: [String]) -> Self {
        with { $0.select += paths }
    }

    private func with(_ change: (inout Options) -> Void) -> Self {
        var copy = self
        change(&copy.options)
        return copy
    }
}

extension DocumentQuery.SortKey: Encodable {
    enum CodingKeys: CodingKey { case path, direction }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(path, forKey: .path)
        try container.encode(direction.rawValue, forKey: .direction)
    }
}

// MARK: - Results

/// The rows of a query, and what its resolver reported.
public struct QueryResult<Row> {
    public let rows: [Row]
    /// Messages from a custom ``Resolver`` about why rows may be missing.
    /// Always empty for a ``DocumentCollection``.
    public let warnings: [String]
}

extension QueryResult: Equatable where Row: Equatable {}
extension QueryResult: Sendable where Row: Sendable {}

extension DocumentQuery {
    /// Runs the query without blocking the current thread.
    ///
    /// Rows decode from the names of the selected values. Use an optional
    /// property for a field that some documents lack. To read any field, decode
    /// to `[String: DocumentValue]`.
    ///
    /// This leaves out the warnings of a custom resolver. Use
    /// ``result(as:keys:)`` to get them.
    ///
    /// - Throws: ``PiqError`` when the query is not valid or a file cannot be
    ///   read, `DecodingError` when a row does not fit the type, and any error
    ///   from a custom resolver.
    public func rows<Row: Decodable & Sendable>(
        as type: Row.Type, keys: Keys = .name
    ) async throws -> [Row] {
        try await result(as: type, keys: keys).rows
    }

    /// Runs the query as ``rows(as:keys:)`` does, and returns the rows together
    /// with the warnings of a custom resolver.
    public func result<Row: Decodable & Sendable>(
        as type: Row.Type, keys: Keys = .name
    ) async throws -> QueryResult<Row> {
        switch source {
        case .files(let collection):
            let rows: [Row] = try await onAnotherThread {
                try Engine.query(collection, options, keys: keys)
            }
            return QueryResult(rows: rows, warnings: [])
        case .resolver(let resolver):
            let fields = resolver.fields
            let prepared = try Engine.prepare(options, fields: fields, keys: keys)
            let resolved = try await resolver.resolve(
                ResolverQuery(
                    fields: prepared.fields, scan: options.scan.calls, filter: options.filter.calls,
                    sort: options.sort, limit: prepared.limit))
            let rows: [Row] = try await onAnotherThread {
                try Engine.query(
                    resolved.records, needed: prepared.fields, options, fields: fields, keys: keys)
            }
            return QueryResult(rows: rows, warnings: resolved.warnings)
        }
    }

    /// Runs the query for its first row after the offset. Returns nil when there
    /// is no such row.
    public func first<Row: Decodable & Sendable>(
        as type: Row.Type, keys: Keys = .name
    ) async throws -> Row? {
        try await limit(min(options.limit ?? 1, 1)).rows(as: type, keys: keys).first
    }
}

/// Runs slow work on another thread. Swift shares a few threads between all
/// tasks, and slow work would block them.
private func onAnotherThread<Value: Sendable>(
    _ work: @escaping @Sendable () throws -> Value
) async throws -> Value {
    try await withCheckedThrowingContinuation { continuation in
        DispatchQueue.global().async {
            continuation.resume(with: Result(catching: work))
        }
    }
}
