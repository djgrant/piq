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
        private(set) var search: String?
        var sort: [SortKey] = []
        struct LimitBy: Codable, Sendable {
            let fields: [String]
            let limit: Int
        }

        var limitBy: LimitBy?
        var groupBy: [String]?
        var aggregates: [DocumentValue]?
        var having: Conditions?
        var isSummary: Bool { groupBy != nil || aggregates != nil }
        var offset: Int?
        var limit: Int?
        var select: [String] = []

        /// Adds a search to the earlier ones, as the engine only takes one text.
        mutating func addSearch(_ text: String) {
            // Joining an invalid text with another one could make it valid, so
            // keep it by itself. The engine then returns the error
            if let search, Self.isInvalidAlone(search) { return }
            if let search, !Self.isInvalidAlone(text) {
                self.search = "\(search) \(text)"
            } else {
                search = text
            }
        }

        /// Returns whether a text is invalid in a way that joining it could hide,
        /// because it is blank or has a double quote that is not closed. An empty
        /// phrase stays invalid after joining, so this does not look for one.
        private static func isInvalidAlone(_ search: String) -> Bool {
            // A `Character` can be a quote together with an accent after it
            let scalars = search.unicodeScalars
            return scalars.filter { $0 == "\"" }.count % 2 == 1
                || scalars.allSatisfy { scalar in
                    // Whitespace as JavaScript's `trim()` defines it
                    scalar == "\u{feff}"
                        || (scalar != "\u{85}" && scalar.properties.isWhitespace)
                }
        }
    }

    let source: Source
    var options = Options()
    var invalid: String?

    private func rejecting(_ reason: String) -> Self {
        var copy = self
        copy.invalid = copy.invalid ?? reason
        return copy
    }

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

    /// Keeps documents that contain every word of a text, in any order. Put
    /// double quotes around a phrase, as in `search("\"door code\" berlin")`.
    ///
    /// This looks for whole words and ignores case. It looks in the body as it is
    /// written, in `params`, and in the text and lists of text in the frontmatter.
    /// The words can be in different places, but a phrase has to be in one of them.
    /// A space in a phrase matches any spaces and line breaks.
    ///
    /// This has to read every file that the scan keeps, unless the query finds
    /// enough rows for its limit earlier. When you call this several times, every
    /// search has to match. The query throws an error when a text has no words, an
    /// empty phrase, or a double quote that is not closed.
    ///
    /// A custom ``Resolver`` can do the search itself, with rules of its own.
    public func search(_ text: String) -> Self {
        with { $0.addSearch(text) }
    }

    /// Sorts by a path such as `params.slug`. Later calls sort the documents
    /// that are equal so far. Missing values come last in both directions.
    public func sort(_ path: String, _ direction: Direction = .ascending) -> Self {
        with { $0.sort.append(SortKey(path: path, direction: direction)) }
    }

    /// Keeps the first n documents per combination of values in sort order.
    public func limitBy(_ fields: [String], _ n: Int) -> Self {
        guard options.limitBy == nil else { return rejecting("Use limitBy once with an array of fields") }
        guard !fields.isEmpty, n > 0 else { return rejecting("limitBy requires fields and a positive integer") }
        return with { $0.limitBy = Options.LimitBy(fields: fields, limit: n) }
    }

    public func limitBy(_ path: String, _ n: Int) -> Self {
        limitBy([path], n)
    }

    /// Adds a key to the summary. Without aggregates, returns distinct keys.
    public func groupBy(_ path: String, as alias: String? = nil) -> Self {
        guard let field = named(path, alias) else { return rejecting("Invalid group alias") }
        return groupBy([field])
    }

    public func groupBy(_ paths: [String]) -> Self {
        guard !paths.isEmpty else { return rejecting("groupBy requires a field") }
        return with { $0.groupBy = ($0.groupBy ?? []) + paths }
    }

    public func count() -> Self {
        with { $0.aggregates = ($0.aggregates ?? []) + ["count"] }
    }

    private func named(_ path: String, _ alias: String?) -> String? {
        guard let alias else { return path }
        guard !alias.isEmpty, !alias.contains("."), !alias.contains("=") else { return nil }
        return alias + "=" + path
    }

    public func select(_ path: String, as alias: String) -> Self {
        guard let field = named(path, alias) else { return rejecting("Invalid select alias") }
        return select([field])
    }

    public func having(_ condition: Condition) -> Self {
        with {
            var having = $0.having ?? Conditions()
            having.calls.append(condition)
            $0.having = having
        }
    }

    public func having(_ name: String, _ constraint: Constraint) -> Self {
        having(.field(name, constraint))
    }

    private func aggregate(_ op: String, _ path: String, _ alias: String?) -> Self {
        guard let input = named(path, alias) else { return rejecting("Invalid aggregate alias") }
        return with { $0.aggregates = ($0.aggregates ?? []) + [.object([op: .string(input)])] }
    }

    public func min(_ path: String, as alias: String? = nil) -> Self {
        aggregate("min", path, alias)
    }

    public func max(_ path: String, as alias: String? = nil) -> Self {
        aggregate("max", path, alias)
    }

    public func sum(_ path: String, as alias: String? = nil) -> Self {
        aggregate("sum", path, alias)
    }

    public func avg(_ path: String, as alias: String? = nil) -> Self {
        aggregate("avg", path, alias)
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
        if let invalid { throw PiqError(message: invalid, file: nil) }
        switch source {
        case .files(let collection):
            let rows: [Row] = try await onAnotherThread {
                try Engine.query(collection, options, keys: keys)
            }
            return QueryResult(rows: rows, warnings: [])
        case .resolver(let resolver):
            let request = RecordsRequest(
                fields: resolver.fields, searches: resolver.searches, query: options,
                keys: keys.rawValue)
            let prepared = try Engine.prepare(request)
            let resolved = try await resolver.resolve(
                ResolverQuery(
                    fields: prepared.fields, scan: options.scan.calls,
                    filter: options.filter.calls, search: options.search, sort: options.isSummary ? [] : options.sort,
                    limit: prepared.limit))
            let rows: [Row] = try await onAnotherThread {
                try Engine.query(resolved.records, fields: prepared.fields, request)
            }
            return QueryResult(rows: rows, warnings: resolved.warnings)
        }
    }

    /// Runs the query for its first row after the offset. Returns nil when there
    /// is no such row.
    public func first<Row: Decodable & Sendable>(
        as type: Row.Type, keys: Keys = .name
    ) async throws -> Row? {
        try await limit(Swift.min(options.limit ?? 1, 1)).rows(as: type, keys: keys).first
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
