/// A test for a param or a frontmatter field. A list matches when any of its
/// items does.
public struct Constraint: Equatable, Sendable {
    /// The tests by name, in the engine's format.
    private let tests: [String: DocumentValue]

    private init(_ name: String, _ value: DocumentValue, ignoringCase: Bool = false) {
        tests = ignoringCase ? [name: value, "ignoreCase": true] : [name: value]
    }

    private init(range bounds: [String: any ConstraintBound]) {
        tests = bounds.mapValues(\._documentValue)
    }
}

extension Constraint: Encodable {
    public func encode(to encoder: Encoder) throws {
        try tests.encode(to: encoder)
    }
}

// MARK: - Values and text

extension Constraint {
    /// Matches a value of the same type. The query throws an error when `value`
    /// is a list or a map.
    public static func equals(_ value: DocumentValue) -> Self {
        Self("equals", value)
    }

    public static func equals(_ text: String, ignoringCase: Bool = false) -> Self {
        Self("equals", .string(text), ignoringCase: ignoringCase)
    }

    public static func equals(_ value: some ConstraintBound) -> Self {
        Self("equals", value._documentValue)
    }

    // Without `@_disfavoredOverload`, `.in([])` does not compile, as an empty list
    // also fits the overload for text

    /// Matches what `equals` matches for any of the values. An empty list
    /// matches nothing.
    @_disfavoredOverload
    public static func `in`(_ values: [DocumentValue], ignoringCase: Bool = false) -> Self {
        Self("in", .array(values), ignoringCase: ignoringCase)
    }

    public static func `in`(_ texts: [String], ignoringCase: Bool = false) -> Self {
        Self("in", .array(texts.map(DocumentValue.string)), ignoringCase: ignoringCase)
    }

    public static func `in`(_ values: [some ConstraintBound]) -> Self {
        Self("in", .array(values.map(\._documentValue)))
    }

    /// Matches text that has `text` in it.
    public static func contains(_ text: String, ignoringCase: Bool = false) -> Self {
        Self("contains", .string(text), ignoringCase: ignoringCase)
    }

    /// Matches text that has `word` in it as a whole word or phrase, so `art`
    /// does not match `party`. The query throws an error when `word` is empty.
    public static func contains(word: String, ignoringCase: Bool = false) -> Self {
        Self("word", .string(word), ignoringCase: ignoringCase)
    }

    /// Matches when there is a value, or when there is none if `expected` is
    /// false. Null and an empty list do not count as a value.
    public static func exists(_ expected: Bool = true) -> Self {
        Self("exists", .bool(expected))
    }

    /// Matches exactly what `constraint` does not. This includes documents
    /// without the field, and excludes lists where any item matches
    /// `constraint`.
    public static func not(_ constraint: Constraint) -> Self {
        Self("not", .object(constraint.tests))
    }
}

// MARK: - Ranges

/// Text, a `Double` or an integer, which a range can start or end at. `Piq`
/// defines all of the types that work, so do not add others.
public protocol ConstraintBound: Sendable {
    // Xcode does not suggest names that start with an underscore, so this does
    // not show up on everyone's text and numbers
    var _documentValue: DocumentValue { get }
}

extension String: ConstraintBound {
    public var _documentValue: DocumentValue { .string(self) }
}

extension Double: ConstraintBound {
    public var _documentValue: DocumentValue { .number(self) }
}

extension ConstraintBound where Self: BinaryInteger {
    public var _documentValue: DocumentValue { .number(Double(self)) }
}

extension Int: ConstraintBound {}
extension Int8: ConstraintBound {}
extension Int16: ConstraintBound {}
extension Int32: ConstraintBound {}
extension Int64: ConstraintBound {}
extension UInt: ConstraintBound {}
extension UInt8: ConstraintBound {}
extension UInt16: ConstraintBound {}
extension UInt32: ConstraintBound {}
extension UInt64: ConstraintBound {}

/// Number bounds match numbers, and params that can be read as a number. Text
/// bounds match text, in the order that ``DocumentQuery/sort(_:_:)`` uses.
extension Constraint {
    public static func greaterThan(_ lower: some ConstraintBound) -> Self {
        Self(range: ["gt": lower])
    }

    public static func greaterThan<Bound: ConstraintBound>(
        _ lower: Bound, lessThan upper: Bound
    ) -> Self {
        Self(range: ["gt": lower, "lt": upper])
    }

    public static func greaterThan<Bound: ConstraintBound>(
        _ lower: Bound, atMost upper: Bound
    ) -> Self {
        Self(range: ["gt": lower, "lte": upper])
    }

    public static func atLeast(_ lower: some ConstraintBound) -> Self {
        Self(range: ["gte": lower])
    }

    public static func atLeast<Bound: ConstraintBound>(
        _ lower: Bound, lessThan upper: Bound
    ) -> Self {
        Self(range: ["gte": lower, "lt": upper])
    }

    public static func atLeast<Bound: ConstraintBound>(
        _ lower: Bound, atMost upper: Bound
    ) -> Self {
        Self(range: ["gte": lower, "lte": upper])
    }

    public static func lessThan(_ upper: some ConstraintBound) -> Self {
        Self(range: ["lt": upper])
    }

    public static func atMost(_ upper: some ConstraintBound) -> Self {
        Self(range: ["lte": upper])
    }
}
