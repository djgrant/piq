/// A test for a param or a frontmatter field.
public struct Constraint: Equatable, Sendable, Encodable {
    var equals: DocumentValue?
    var contains: String?
    var ignoreCase = false

    /// Matches a value of the same type. Lists and maps never match.
    public static func equals(_ value: DocumentValue) -> Self {
        Self(equals: value)
    }

    public static func equals(_ text: String, ignoringCase: Bool = false) -> Self {
        Self(equals: .string(text), ignoreCase: ignoringCase)
    }

    public static func equals(_ number: some BinaryInteger) -> Self {
        Self(equals: .number(Double(number)))
    }

    /// Matches text that has `text` in it, and lists with an item that does.
    public static func contains(_ text: String, ignoringCase: Bool = false) -> Self {
        Self(contains: text, ignoreCase: ignoringCase)
    }
}
