/// A set of markdown files and the values that can be read from them.
public struct Collection: Encodable, Equatable {
    /// A part of the document after the frontmatter.
    public enum BodyPart: String, Encodable {
        case raw, html, headings
    }

    let base: String
    let path: String
    let fields: [String]
    let body: [BodyPart]

    /// Describes the markdown files under a directory.
    ///
    /// - Parameters:
    ///   - base: The directory to search. A relative path starts at the
    ///     directory that holds `piq.json`.
    ///   - path: The pattern of file paths under `base`, such as
    ///     `{year}/{slug}.md`.
    ///   - frontmatter: The type that describes each document's frontmatter.
    ///   - body: The body parts that queries may select.
    /// - Throws: ``SchemaError`` when the type's fields cannot be found.
    public static func markdown<Frontmatter: Decodable>(
        base: String,
        path: String,
        frontmatter: Frontmatter.Type,
        body: [BodyPart] = []
    ) throws -> Collection {
        Collection(base: base, path: path, fields: try fieldNames(of: frontmatter), body: body)
    }
}
