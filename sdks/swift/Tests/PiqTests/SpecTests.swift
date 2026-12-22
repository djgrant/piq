import Foundation
@testable import Piq
import XCTest

/// Runs the shared cases in `spec/engine` through the Swift API.
final class SpecTests: XCTestCase {
    private let specs = URL(fileURLWithPath: #filePath)
        .appendingPathComponent("../../../../../spec/engine").standardizedFileURL

    func testEngineSpec() async throws {
        let directory = specs
        let temporary = FileManager.default.temporaryDirectory
            .appendingPathComponent("piq-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: temporary) }

        var count = 0
        let files = try FileManager.default.contentsOfDirectory(atPath: directory.path).sorted()
        for file in files where file.hasSuffix(".json") {
            let data = try Data(contentsOf: directory.appendingPathComponent(file))
            for spec in try JSONDecoder().decode([Case].self, from: data) {
                // Swift collections always expose every part of the body
                if spec.collection.body != nil, spec.query.select.contains("body.*") { continue }
                // Swift rejects a wildcard beside a path from another namespace
                if spec.keys == "name", spec.query.select.count > 1 { continue }
                let base = temporary.appendingPathComponent(String(count))
                try spec.write(to: base)
                await spec.check(base: base.path, file: file)
                count += 1
            }
        }
        XCTAssertGreaterThan(count, 100)
    }

    func testRecordsSpec() async throws {
        let data = try Data(contentsOf: specs.appendingPathComponent("records/cases.json"))
        let cases = try JSONDecoder().decode([RecordsCase].self, from: data)
        for spec in cases { await spec.check() }
        XCTAssertGreaterThan(cases.count, 30)
    }
}

private struct RecordsCase: Decodable {
    struct Expected: Decodable {
        let fields: [String]
        let limit: Int?
    }

    let name: String
    let fields: [String]
    let searches: Bool?
    let records: [[String: [String: DocumentValue]?]]?
    let query: Query
    let keys: String?
    let resolver: Expected?
    let rows: [[String: DocumentValue]]?
    let error: DocumentValue?

    /// Returns the records of the case, and keeps the query that it receives.
    private actor CaseResolver: Resolver {
        nonisolated let fields: [String]
        nonisolated let searches: Bool
        private let resolved: Resolved
        private(set) var received: ResolverQuery?

        init(fields: [String], searches: Bool, resolved: Resolved) {
            self.fields = fields
            self.searches = searches
            self.resolved = resolved
        }

        func resolve(_ query: ResolverQuery) -> Resolved {
            received = query
            return resolved
        }
    }

    func check() async {
        let records = (records ?? []).map { record in
            func values(_ name: String) -> [String: DocumentValue] { (record[name] ?? nil) ?? [:] }
            return ResolverRecord(
                params: values("params"), frontmatter: values("frontmatter"),
                body: values("body"), file: values("file"))
        }
        let resolver = CaseResolver(
            fields: fields, searches: searches ?? false, resolved: Resolved(records: records))
        guard let query = query.apply(to: resolver.query()) else {
            return XCTAssertNotNil(error, "\(name): Swift cannot write this query")
        }
        do {
            let actual = try await query.rows(
                as: [String: DocumentValue].self, keys: keys == "name" ? .name : .path)
            XCTAssertNil(error, "\(name): expected an error")
            XCTAssertEqual(actual, rows, name)
        } catch {
            XCTAssertNotNil(self.error, "\(name): \(error)")
            XCTAssertTrue(error is PiqError, "\(name): \(error)")
        }
        let received = await resolver.received
        // Records can only cause an error after the resolver has returned them
        XCTAssertEqual(received == nil, error != nil && self.records == nil, name)
        if let expected = self.resolver {
            XCTAssertEqual(received?.fields.sorted(), expected.fields.sorted(), name)
            XCTAssertEqual(received?.limit, expected.limit, name)
        }
    }
}

private struct Case: Decodable {
    struct Collection: Decodable {
        let path: String
        let body: [String]?
    }
    struct Failure: Decodable { let file: String? }

    let name: String
    let files: [String: String]
    let filesBase64: [String: String]?
    let missingBase: Bool?
    let collection: Collection
    let query: Query
    let keys: String?
    let rows: [[String: DocumentValue]]?
    let error: Failure?

    func write(to base: URL) throws {
        if missingBase == true { return }
        try FileManager.default.createDirectory(at: base, withIntermediateDirectories: true)
        let contents = files.mapValues { Data($0.utf8) }
            .merging((filesBase64 ?? [:]).mapValues { Data(base64Encoded: $0)! }) { $1 }
        for (name, data) in contents {
            let file = base.appendingPathComponent(name)
            try FileManager.default.createDirectory(
                at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            // Foundation would decompose accented letters in the name
            let handle = try XCTUnwrap(fopen("\(base.path)/\(name)", "wb"))
            data.withUnsafeBytes { _ = fwrite($0.baseAddress, 1, $0.count, handle) }
            fclose(handle)
        }
    }

    func check(base: String, file: String) async {
        let collection = DocumentCollection(base: base, path: collection.path)
        guard let query = query.apply(to: collection.query()) else {
            return XCTAssertNotNil(error, "\(file): \(name): Swift cannot write this query")
        }
        let keys: DocumentQuery.Keys = self.keys == "name" ? .name : .path
        let result: Result<[[String: DocumentValue]], Error>
        do {
            result = .success(try await query.rows(as: [String: DocumentValue].self, keys: keys))
        } catch {
            result = .failure(error)
        }
        let label = "\(file): \(name)"
        switch (result, error) {
        case (.success(let actual), nil):
            let expected = (rows ?? []).map { row in
                row.mapValues { value -> DocumentValue in
                    guard case .string(let text) = value else { return value }
                    return .string(text.replacingOccurrences(of: "$BASE", with: base))
                }
            }
            XCTAssertEqual(actual, expected, label)
        case (.failure(let failure), let expected?):
            let error = failure as? PiqError
            XCTAssertNotNil(error, "\(label): \(failure)")
            if let file = expected.file {
                XCTAssertTrue(error?.file?.hasSuffix(file) ?? false, "\(label): \(failure)")
            }
        case (.success, _?): XCTFail("\(label): expected an error")
        case (.failure(let failure), nil): XCTFail("\(label): \(failure)")
        }
    }
}

private struct Query: Decodable {
    struct SortKey: Decodable {
        let path: String
        let direction: String?
    }

    let scan: DocumentValue?
    let filter: DocumentValue?
    let search: Search?
    let sort: [SortKey]?
    struct LimitBy: Decodable { let fields: [String]; let limit: Int }
    let limitBy: LimitBy?
    let groupBy: [String]?
    let aggregates: [DocumentValue]?
    let having: DocumentValue?
    let offset: DocumentValue?
    let limit: Double?
    let select: [String]

    struct Search: Decodable {
        let value: DocumentValue
    }

    /// Returns nil for an invalid query, which Swift code cannot write.
    func apply(to query: DocumentQuery) -> DocumentQuery? {
        var query = query.select(select)
        if let scan, scan != [:] {
            guard let condition = condition(scan) else { return nil }
            query = query.scan(condition)
        }
        if let filter, filter != [:] {
            guard let condition = condition(filter) else { return nil }
            query = query.filter(condition)
        }
        if let search {
            guard case .string(let text) = search.value else { return nil }
            query = query.search(text)
        }
        for key in sort ?? [] {
            query = query.sort(key.path, key.direction == "desc" ? .descending : .ascending)
        }
        if let limitBy { query = query.limitBy(limitBy.fields, limitBy.limit) }
        if let groupBy { query = query.groupBy(groupBy) }
        for item in aggregates ?? [] {
            if item == "count" { query = query.count(); continue }
            guard case .object(let fields) = item, let (op, value) = fields.first,
                case .string(let path) = value else { return nil }
            switch op {
            // The Swift builder only exposes count() without an alias.
            case "countAs": query.options.aggregates = (query.options.aggregates ?? []) + [item]
            case "min": query = query.min(path)
            case "max": query = query.max(path)
            case "sum": query = query.sum(path)
            case "avg": query = query.avg(path)
            default: return nil
            }
        }
        if let having {
            guard let test = condition(having) else { return nil }
            query = query.having(test)
        }
        if let offset {
            guard case .number(let number) = offset, let count = Int(exactly: number) else {
                return nil
            }
            query = query.offset(count)
        }
        if let limit { query = query.limit(Int(exactly: limit) ?? .max) }
        return query
    }

    /// Returns nil for an invalid condition, which Swift code cannot write.
    private func condition(_ value: DocumentValue) -> Condition? {
        guard case .object(let object) = value else { return nil }
        for name in ["any", "all"] {
            guard case .array(var items)? = object[name] else { continue }
            // Swift code cannot write an empty object as a condition. It has no
            // effect in `all`, so it can be left out
            if name == "all" { items.removeAll { $0 == [:] } }
            let conditions = items.compactMap(condition)
            guard object.count == 1, conditions.count == items.count else { return nil }
            return name == "any" ? .any(conditions) : .all(conditions)
        }
        let fields = object.compactMap { name, value in
            constraint(value).map { Condition.field(name, $0) }
        }
        guard fields.count == object.count else { return nil }
        return fields.count == 1 ? fields[0] : .all(fields)
    }

    /// Returns nil for an invalid constraint, which Swift code cannot write.
    private func constraint(_ value: DocumentValue) -> Constraint? {
        guard case .object(var tests) = value else { return .equals(value) }
        let ignoreCase = tests.removeValue(forKey: "ignoreCase")
        guard case .bool(let ignoringCase) = ignoreCase ?? false else { return nil }
        guard tests.count == 1, let (name, value) = tests.first else {
            return ignoreCase == nil ? range(tests) : nil
        }
        switch (name, value) {
        case ("contains", .string(let text)): return .contains(text, ignoringCase: ignoringCase)
        case ("word", .string(let text)): return .contains(word: text, ignoringCase: ignoringCase)
        case ("equals", .string(let text)): return .equals(text, ignoringCase: ignoringCase)
        case ("equals", _): return .equals(value)
        case ("in", .array(let values)): return .in(values, ignoringCase: ignoringCase)
        case _ where ignoreCase != nil: return nil
        case ("exists", .bool(let expected)): return .exists(expected)
        case ("not", _): return constraint(value).map { .not($0) }
        default: return range(tests)
        }
    }

    private func range(_ bounds: [String: DocumentValue]) -> Constraint? {
        let texts = bounds.compactMapValues { value -> String? in
            if case .string(let text) = value { return text } else { return nil }
        }
        let numbers = bounds.compactMapValues { value -> Double? in
            if case .number(let number) = value { return number } else { return nil }
        }
        if texts.count == bounds.count { return range(of: texts) }
        if numbers.count == bounds.count { return range(of: numbers) }
        return nil
    }

    private func range<Bound: ConstraintBound>(of bounds: [String: Bound]) -> Constraint? {
        let names = bounds.keys.sorted()
        let values = names.map { bounds[$0]! }
        switch names {
        case ["gt"]: return .greaterThan(values[0])
        case ["gte"]: return .atLeast(values[0])
        case ["lt"]: return .lessThan(values[0])
        case ["lte"]: return .atMost(values[0])
        case ["gt", "lt"]: return .greaterThan(values[0], lessThan: values[1])
        case ["gt", "lte"]: return .greaterThan(values[0], atMost: values[1])
        case ["gte", "lt"]: return .atLeast(values[0], lessThan: values[1])
        case ["gte", "lte"]: return .atLeast(values[0], atMost: values[1])
        default: return nil
        }
    }
}

extension KeyedDecodingContainer {
    /// Reads null as a value. By default, an optional property is nil for both
    /// null and a missing key.
    fileprivate func decodeIfPresent(_ type: Query.Search.Type, forKey key: Key) throws -> Query.Search? {
        contains(key) ? Query.Search(value: try decode(DocumentValue.self, forKey: key)) : nil
    }
}
