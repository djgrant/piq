/// Fetches the records for a query from a database, an API or any other place.
///
/// The resolver fetches the records, and piq does the rest. Piq applies every
/// scan, filter and search, sorts, applies the offset and the limit, and selects. This
/// resolver is therefore complete:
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

    /// Returns every record that might match the query. It can return others too,
    /// as piq leaves them out, but must never leave out a possible match.
    ///
    /// An error fails the query, and its caller receives the same error.
    func resolve(_ query: ResolverQuery) async throws -> Resolved
}

extension Resolver {
    /// Starts a query. The resolver is not called until you ask for the rows.
    public func query() -> DocumentQuery {
        DocumentQuery(source: .resolver(self))
    }
}

/// What a query asks a ``Resolver`` for. A resolver can use any part of it to
/// fetch fewer records, and can ignore the rest, as piq applies all of it again.
/// Piq only leaves out the search, when ``Resolved/searched`` is true.
public struct ResolverQuery: Equatable, Sendable {
    /// The fields that each record needs, because the query selects, filters or
    /// sorts by them. With a ``search``, this also has every field that piq
    /// searches, such as `body.raw`.
    public let fields: [String]
    /// The fields that each record needs when the resolver does the search and
    /// returns ``Resolved/searched``. They leave out bodies that the query does not
    /// select. Without a ``search``, these are the same as ``fields``.
    public let fieldsWithoutSearch: [String]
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
    /// Ignore this to let piq search the records. Each record then needs text in
    /// `body.raw`. To use a search of your own, such as that of a mail server,
    /// return ``Resolved/searched``.
    public let search: String?
    /// The sort keys. Later ones sort the records that are equal so far.
    public let sort: [DocumentQuery.SortKey]
    /// How many records the query needs, including those that its offset leaves
    /// out. Nil when it needs all of them.
    ///
    /// Only stop at this limit when you have applied every condition, the search
    /// and the sort exactly as piq does. When you return ``Resolved/searched``, your
    /// own search takes the place of piq's. Otherwise the query can miss rows.
    public let limit: Int?

    /// Creates a query to call ``Resolver/resolve(_:)`` with in a test.
    ///
    /// - Parameter fieldsWithoutSearch: The default is the same as `fields`.
    public init(
        fields: [String] = [], fieldsWithoutSearch: [String]? = nil, scan: [Condition] = [],
        filter: [Condition] = [], search: String? = nil,
        sort: [DocumentQuery.SortKey] = [], limit: Int? = nil
    ) {
        self.fields = fields
        self.fieldsWithoutSearch = fieldsWithoutSearch ?? fields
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
    /// Whether the resolver has already applied ``ResolverQuery/search``. Piq then
    /// does not search the records, as the resolver's search can follow other
    /// rules. This has no effect when the query has no search.
    ///
    /// When this is false, a query with a search throws an error if the resolver
    /// does not list `body.raw` in its ``Resolver/fields``, or if a record that
    /// matches the scan and the filter has no text there. Use an empty text for a
    /// record without a body.
    public var searched: Bool

    public init(records: [ResolverRecord], warnings: [String] = [], searched: Bool = false) {
        self.records = records
        self.warnings = warnings
        self.searched = searched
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
