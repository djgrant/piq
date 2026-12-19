import Foundation

/// A set of Markdown files that queries can read.
///
/// ```swift
/// struct Post: Decodable {
///     let slug: String
///     let title: String
/// }
///
/// let posts = DocumentCollection(base: "content/posts", path: "{year}/{slug}.md")
/// let recent = try await posts.query()
///     .scan("year", .equals("2026"))
///     .filter("status", .equals("published"))
///     .sort("params.slug", .descending)
///     .limit(10)
///     .select("params.slug", "frontmatter.title")
///     .rows(as: Post.self)
/// ```
public struct DocumentCollection: Equatable, Sendable {
    /// The directory to search. A relative path starts at the process's
    /// current directory.
    public var base: String
    /// The pattern of file paths under `base`, such as `{year}/{slug}.md`.
    public var path: String

    public init(base: String, path: String) {
        self.base = base
        self.path = path
    }

    /// Starts a query. Nothing is read until you ask for its rows.
    public func query() -> DocumentQuery {
        DocumentQuery(source: .files(self))
    }
}

/// An error from a query.
public struct PiqError: Error, Equatable, Sendable, LocalizedError, CustomStringConvertible {
    public let message: String
    /// The file that could not be read, if the problem is in a file.
    public let file: String?

    public var description: String { message }
    public var errorDescription: String? { message }
}
