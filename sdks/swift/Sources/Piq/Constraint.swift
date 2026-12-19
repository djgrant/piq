/// A test for a param or a frontmatter field. A list matches when any of its
/// items does.
public struct Constraint: Equatable, Sendable {
    /// What the constraint tests. A ``Resolver`` can read this to pass the
    /// constraint to a database or an API.
    public let test: Test

    /// Piq may add cases. When a ``Resolver`` uses a `switch` to decide what to
    /// fetch, add a `default` that does not leave out any records.
    public enum Test: Equatable, Sendable {
        case equals(DocumentValue, ignoringCase: Bool)
        case `in`([DocumentValue], ignoringCase: Bool)
        case contains(String, ignoringCase: Bool)
        /// Text that contains this whole word or phrase.
        case word(String, ignoringCase: Bool)
        /// Values between two bounds, or on one side of the only bound.
        case range(lower: Bound?, upper: Bound?)
        case exists(Bool)
        indirect case not(Constraint)
    }

    /// Where a range starts or ends.
    public struct Bound: Equatable, Sendable {
        /// A number or text.
        public let value: DocumentValue
        /// Whether the range contains the value itself.
        public let isIncluded: Bool
    }

    private init(_ test: Test) {
        self.test = test
    }

    private init(lower: (any ConstraintBound, Bool)? = nil, upper: (any ConstraintBound, Bool)? = nil) {
        func bound(_ bound: (any ConstraintBound, Bool)) -> Bound {
            Bound(value: bound.0._documentValue, isIncluded: bound.1)
        }
        test = .range(lower: lower.map(bound), upper: upper.map(bound))
    }

    /// The constraint in the engine's format.
    var value: DocumentValue {
        func tests(_ name: String, _ value: DocumentValue, ignoringCase: Bool) -> DocumentValue {
            .object(ignoringCase ? [name: value, "ignoreCase": true] : [name: value])
        }
        switch test {
        case .equals(let value, let ignoringCase):
            return tests("equals", value, ignoringCase: ignoringCase)
        case .in(let values, let ignoringCase):
            return tests("in", .array(values), ignoringCase: ignoringCase)
        case .contains(let text, let ignoringCase):
            return tests("contains", .string(text), ignoringCase: ignoringCase)
        case .word(let word, let ignoringCase):
            return tests("word", .string(word), ignoringCase: ignoringCase)
        case .range(let lower, let upper):
            var bounds: [String: DocumentValue] = [:]
            if let lower { bounds[lower.isIncluded ? "gte" : "gt"] = lower.value }
            if let upper { bounds[upper.isIncluded ? "lte" : "lt"] = upper.value }
            return .object(bounds)
        case .exists(let expected): return ["exists": .bool(expected)]
        case .not(let constraint): return ["not": constraint.value]
        }
    }
}

// MARK: - Values and text

extension Constraint {
    /// Matches a value of the same type. The query throws an error when `value`
    /// is a list or a map.
    public static func equals(_ value: DocumentValue) -> Self {
        Self(.equals(value, ignoringCase: false))
    }

    public static func equals(_ text: String, ignoringCase: Bool = false) -> Self {
        Self(.equals(.string(text), ignoringCase: ignoringCase))
    }

    public static func equals(_ value: some ConstraintBound) -> Self {
        Self(.equals(value._documentValue, ignoringCase: false))
    }

    // Without `@_disfavoredOverload`, `.in([])` does not compile, as an empty list
    // also fits the overload for text

    /// Matches what `equals` matches for any of the values. An empty list
    /// matches nothing.
    @_disfavoredOverload
    public static func `in`(_ values: [DocumentValue], ignoringCase: Bool = false) -> Self {
        Self(.in(values, ignoringCase: ignoringCase))
    }

    public static func `in`(_ texts: [String], ignoringCase: Bool = false) -> Self {
        Self(.in(texts.map(DocumentValue.string), ignoringCase: ignoringCase))
    }

    public static func `in`(_ values: [some ConstraintBound]) -> Self {
        Self(.in(values.map(\._documentValue), ignoringCase: false))
    }

    /// Matches text that has `text` in it.
    public static func contains(_ text: String, ignoringCase: Bool = false) -> Self {
        Self(.contains(text, ignoringCase: ignoringCase))
    }

    /// Matches text that has `word` in it as a whole word or phrase, so `art`
    /// does not match `party`. The query throws an error when `word` is empty.
    public static func contains(word: String, ignoringCase: Bool = false) -> Self {
        Self(.word(word, ignoringCase: ignoringCase))
    }

    /// Matches when there is a value, or when there is none if `expected` is
    /// false. Null and an empty list do not count as a value.
    public static func exists(_ expected: Bool = true) -> Self {
        Self(.exists(expected))
    }

    /// Matches exactly what `constraint` does not. This includes documents
    /// without the field, and excludes lists where any item matches
    /// `constraint`.
    public static func not(_ constraint: Constraint) -> Self {
        Self(.not(constraint))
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
        Self(lower: (lower, false))
    }

    public static func greaterThan<Bound: ConstraintBound>(
        _ lower: Bound, lessThan upper: Bound
    ) -> Self {
        Self(lower: (lower, false), upper: (upper, false))
    }

    public static func greaterThan<Bound: ConstraintBound>(
        _ lower: Bound, atMost upper: Bound
    ) -> Self {
        Self(lower: (lower, false), upper: (upper, true))
    }

    public static func atLeast(_ lower: some ConstraintBound) -> Self {
        Self(lower: (lower, true))
    }

    public static func atLeast<Bound: ConstraintBound>(
        _ lower: Bound, lessThan upper: Bound
    ) -> Self {
        Self(lower: (lower, true), upper: (upper, false))
    }

    public static func atLeast<Bound: ConstraintBound>(
        _ lower: Bound, atMost upper: Bound
    ) -> Self {
        Self(lower: (lower, true), upper: (upper, true))
    }

    public static func lessThan(_ upper: some ConstraintBound) -> Self {
        Self(upper: (upper, false))
    }

    public static func atMost(_ upper: some ConstraintBound) -> Self {
        Self(upper: (upper, true))
    }
}
