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
///
/// Piq may add cases. When a ``Resolver`` uses a `switch` to decide what to
/// fetch, add a `default` that does not leave out any records.
public enum Condition: Equatable, Sendable {
    /// Tests one value. The name is a param in ``DocumentQuery/scan(_:)``, and a
    /// frontmatter field in ``DocumentQuery/filter(_:)``.
    case field(_ name: String, _ constraint: Constraint)

    /// Matches when at least one of the conditions does. The query throws an
    /// error when the list is empty.
    case any(_ conditions: [Condition])

    /// Matches when every condition does. The query throws an error when the
    /// list is empty.
    case all(_ conditions: [Condition])

    /// Matches when at least one of the conditions does. The query throws an
    /// error when there are none.
    public static func any(_ conditions: Condition...) -> Self {
        any(conditions)
    }

    /// Matches when every condition does. The query throws an error when there
    /// are none.
    public static func all(_ conditions: Condition...) -> Self {
        all(conditions)
    }

    /// The condition in the engine's format.
    var value: DocumentValue {
        switch self {
        case .field(let name, let constraint): return [name: constraint.value]
        case .any(let conditions): return ["any": .array(conditions.map(\.value))]
        case .all(let conditions): return ["all": .array(conditions.map(\.value))]
        }
    }
}
