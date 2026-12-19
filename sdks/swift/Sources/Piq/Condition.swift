/// A constraint on a param or a field, or a group of other conditions.
///
/// Use a group when a query should not have to match all of its constraints.
/// This keeps the messages from Acme, and those about an invoice:
///
/// ```swift
/// mail.query().filter(
///     .any(
///         .field("from", .contains("acme")),
///         .field("subject", .contains(word: "invoice"))))
/// ```
public struct Condition: Equatable, Sendable {
    /// The condition in the engine's format.
    let object: [String: DocumentValue]

    /// Tests one value.
    ///
    /// - Parameter name: A param in ``DocumentQuery/scan(_:)``, and a
    ///   frontmatter field in ``DocumentQuery/filter(_:)``.
    public static func field(_ name: String, _ constraint: Constraint) -> Self {
        Self(object: [name: .object(constraint.tests)])
    }

    /// Matches when at least one of the conditions does. The query throws an
    /// error when there are none.
    public static func any(_ conditions: Condition...) -> Self {
        any(conditions)
    }

    /// Matches when at least one of the conditions does. The query throws an
    /// error when the list is empty.
    public static func any(_ conditions: [Condition]) -> Self {
        Self(object: ["any": .array(conditions.map { .object($0.object) })])
    }

    /// Matches when every condition does. The query throws an error when there
    /// are none.
    public static func all(_ conditions: Condition...) -> Self {
        all(conditions)
    }

    /// Matches when every condition does. The query throws an error when the
    /// list is empty.
    public static func all(_ conditions: [Condition]) -> Self {
        Self(object: ["all": .array(conditions.map { .object($0.object) })])
    }
}
