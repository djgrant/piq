/// Fetches the records for a query from a database, an API or any other place.
///
/// The resolver fetches the records, and piq does the rest. Piq applies every
/// scan, filter and search, sorts, applies per-group limits, applies the offset and the
/// limit, and selects. This resolver is therefore complete:
///
/// ```swift
/// struct MailResolver: Resolver {
///     let database: MailDatabase
///     let fields = ["params.id", "frontmatter.from", "frontmatter.subject"]
///
///     func resolve(_ query: ResolverQuery) async throws -> Resolved {
///         let emails = try await database.emails()
///         return Resolved(records: emails.map { email in
///             ResolverRecord(
///                 params: ["id": .string(email.id)],
///                 frontmatter: [
///                     "from": .string(email.from), "subject": .string(email.subject),
///                 ])
///         })
///     }
/// }
///
/// let messages = try await MailResolver(database: database).query()
///     .filter("from", .contains("acme"))
///     .select("params.id", "frontmatter.subject")
///     .rows(as: Message.self)
/// ```
public protocol Resolver: Sendable {
    /// The full path of every field that records can have, such as
    /// `frontmatter.from`. A path starts with `params`, `frontmatter`, `body` or
    /// `file`. A query that uses any other field throws an error before it calls
    /// ``resolve(_:)``.
    var fields: [String] { get }

    /// Whether ``resolve(_:)`` applies ``ResolverQuery/search`` itself, such as with
    /// the search of a mail server. Piq then does not search the records, as the
    /// resolver's search can follow other rules. It still does the rest of the query.
    ///
    /// The default is false. Piq then searches the records, so ``fields`` needs
    /// `body.raw`, and each record that matches the scan and the filter needs text
    /// there. Use an empty text for a record without a body.
    var searches: Bool { get }

    /// Returns every record that might match the query. It can return others too,
    /// as piq leaves them out, but must never leave out a possible match.
    ///
    /// An error fails the query, and its caller receives the same error.
    func resolve(_ query: ResolverQuery) async throws -> Resolved
}

extension Resolver {
    public var searches: Bool { false }

    /// Starts a query. The resolver is not called until you ask for the rows.
    public func query() -> DocumentQuery {
        DocumentQuery(source: .resolver(self))
    }
}

/// What a query asks a ``Resolver`` for. A resolver can use any part of it to
/// fetch fewer records, and can ignore the rest, as piq applies all of it again.
/// The exception is the search, which piq leaves out when ``Resolver/searches`` is
/// true.
public struct ResolverQuery: Equatable, Sendable {
    /// The fields that each record needs. The query selects, filters or sorts by
    /// them, or uses them in ``DocumentQuery/limitBy(_:_:)``, or piq searches them,
    /// such as `body.raw`. Summaries request group keys and aggregate inputs.
    public let fields: [String]
    /// Conditions on `params`, which all have to match.
    ///
    /// Scans compare params as text, so `.equals(2026)` also matches the text
    /// `2026`. A scan that has to equal null matches every record.
    public let scan: [Condition]
    /// Conditions on `frontmatter`, which all have to match.
    public let filter: [Condition]
    /// Words that a record has to contain, with double quotes around phrases.
    /// Several calls to ``DocumentQuery/search(_:)`` are joined with spaces. Nil
    /// when the query has no search.
    ///
    /// A resolver with ``Resolver/searches`` has to apply this. Any other resolver
    /// can ignore it.
    public let search: String?
    /// The document sort keys. For summaries piq sorts the groups and sends an empty list.
    public let sort: [DocumentQuery.SortKey]
    /// How many records the query needs, including those that its offset leaves
    /// out. Nil when it needs all of them, when piq searches the records, or when the
    /// query requests a summary or uses ``DocumentQuery/limitBy(_:_:)``.
    ///
    /// Only stop at this limit when you have applied every condition and the sort
    /// exactly as piq does, and your own search if you have one. Otherwise the query
    /// can miss rows.
    public let limit: Int?

    /// Creates a query to call ``Resolver/resolve(_:)`` with in a test.
    public init(
        fields: [String] = [], scan: [Condition] = [], filter: [Condition] = [],
        search: String? = nil, sort: [DocumentQuery.SortKey] = [], limit: Int? = nil
    ) {
        self.fields = fields
        self.scan = scan
        self.filter = filter
        self.search = search
        self.sort = sort
        self.limit = limit
    }
}

/// What a ``Resolver`` fetched.
public struct Resolved: Equatable, Sendable {
    public var records: [ResolverRecord]
    /// Why records may be missing, such as `3 emails could not be loaded`.
    /// Callers get these from ``DocumentQuery/result(as:keys:)``.
    public var warnings: [String]

    public init(records: [ResolverRecord], warnings: [String] = []) {
        self.records = records
        self.warnings = warnings
    }
}

/// A record from a ``Resolver``, with its values by name. A value can be missing,
/// and piq ignores the values that ``ResolverQuery/fields`` does not list.
public struct ResolverRecord: Equatable, Sendable {
    /// Values that ``DocumentQuery/scan(_:_:)`` tests.
    public var params: [String: DocumentValue]
    /// Values that ``DocumentQuery/filter(_:_:)`` tests.
    public var frontmatter: [String: DocumentValue]
    public var body: [String: DocumentValue]
    public var file: [String: DocumentValue]

    public init(
        params: [String: DocumentValue] = [:], frontmatter: [String: DocumentValue] = [:],
        body: [String: DocumentValue] = [:], file: [String: DocumentValue] = [:]
    ) {
        self.params = params
        self.frontmatter = frontmatter
        self.body = body
        self.file = file
    }
}
