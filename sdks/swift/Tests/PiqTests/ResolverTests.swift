import Foundation
import Piq
import XCTest

final class ResolverTests: XCTestCase {
    private struct MailResolver: Resolver {
        let fields = [
            "params.id", "frontmatter.from", "frontmatter.n", "frontmatter.other", "body.raw",
        ]
        var searches = false
        var resolved: @Sendable (ResolverQuery) async throws -> Resolved

        func resolve(_ query: ResolverQuery) async throws -> Resolved {
            try await resolved(query)
        }
    }

    private struct Row: Decodable, Equatable {
        let id: String
        let n: Int?
    }

    private func mail(_ records: [ResolverRecord], warnings: [String] = []) -> MailResolver {
        MailResolver { _ in Resolved(records: records, warnings: warnings) }
    }

    func testReturnsRowsAndWarnings() async throws {
        let resolver = mail(
            [
                ResolverRecord(params: ["id": "a"], frontmatter: ["from": "sales@acme.com", "n": 1]),
                ResolverRecord(params: ["id": "b"], frontmatter: ["from": "sam", "n": 2]),
                ResolverRecord(params: ["id": "c"], frontmatter: ["from": "help@acme.com", "n": 3]),
            ],
            warnings: ["3 emails could not be loaded"])
        let query = resolver.query()
            .filter("from", .contains("acme"))
            .sort("frontmatter.n", .descending)
            .select("params.id", "frontmatter.n")
        let result = try await query.result(as: Row.self)
        XCTAssertEqual(result.rows, [Row(id: "c", n: 3), Row(id: "a", n: 1)])
        XCTAssertEqual(result.warnings, ["3 emails could not be loaded"])

        let second = try await query.offset(1).first(as: Row.self)
        XCTAssertEqual(second, Row(id: "a", n: 1))
    }

    func testFilesHaveNoWarnings() async throws {
        let content = URL(fileURLWithPath: #filePath)
            .appendingPathComponent("../../../../../spec/projects/content").standardizedFileURL
        let notes = DocumentCollection(base: content.path, path: "{year}/{slug}.md")
        let result = try await notes.query().select("params.slug").result(as: [String: String].self)
        XCTAssertEqual(result.rows.count, 3)
        XCTAssertEqual(result.warnings, [])
    }

    func testResolverCanReadTheWholeQuery() async throws {
        let resolver = MailResolver { query in
            XCTAssertEqual(
                Set(query.fields),
                ["params.id", "frontmatter.from", "frontmatter.n", "body.raw"])
            XCTAssertEqual(query.scan, [.field("id", .in(["a", "b"]))])
            XCTAssertEqual(query.sort.map(\.path), ["frontmatter.n"])
            XCTAssertEqual(query.sort.map(\.direction), [.descending])
            XCTAssertEqual(query.limit, 15)

            // Each call is a condition of its own
            XCTAssertEqual(query.filter.count, 2)
            guard case .field("n", let range) = query.filter[0],
                case .range(let lower?, let upper?) = range.test,
                case .any(let items) = query.filter[1],
                case .field("from", let contains) = items[0],
                case .contains("acme", ignoringCase: true) = contains.test,
                case .field("from", let not) = items[1],
                case .not(let inner) = not.test,
                case .exists(true) = inner.test
            else {
                XCTFail("unexpected \(query.filter)")
                return Resolved(records: [])
            }
            XCTAssertEqual(lower.value, 1)
            XCTAssertTrue(lower.isIncluded)
            XCTAssertEqual(upper.value, 5)
            XCTAssertFalse(upper.isIncluded)
            return Resolved(records: [])
        }
        let rows = try await resolver.query()
            .scan("id", .in(["a", "b"]))
            .filter("n", .atLeast(1, lessThan: 5))
            .filter(
                .any(
                    .field("from", .contains("acme", ignoringCase: true)),
                    .field("from", .not(.exists()))))
            .sort("frontmatter.n", .descending)
            .offset(5).limit(10)
            .select("body.raw")
            .rows(as: [String: String].self)
        XCTAssertEqual(rows, [])
    }

    func testResolverCanSearch() async throws {
        let resolver = MailResolver(searches: true) { query in
            XCTAssertEqual(query.search, "\"door code\" berlin")
            XCTAssertEqual(Set(query.fields), ["params.id", "frontmatter.n"])
            XCTAssertEqual(query.limit, 5)
            return Resolved(records: [
                ResolverRecord(params: ["id": "a"], frontmatter: ["n": 1]),
                ResolverRecord(params: ["id": "b"], frontmatter: ["n": 2]),
                // Piq ignores values that the query does not need
                ResolverRecord(
                    params: ["id": "c"], frontmatter: ["n": 3], body: ["raw": .number(.nan)]),
            ])
        }
        let rows = try await resolver.query()
            .search("\"door code\"")
            .search("berlin")
            .filter("n", .atLeast(2))
            .limit(5)
            .select("params.id")
            .rows(as: Row.self)
        XCTAssertEqual(rows.map(\.id), ["b", "c"])
    }

    func testPiqSearchesRecords() async throws {
        let resolver = mail([
            ResolverRecord(params: ["id": "a"], body: ["raw": "The door code is 1234"]),
            ResolverRecord(params: ["id": "b"], frontmatter: ["from": "door"], body: ["raw": "Code"]),
            ResolverRecord(params: ["id": "c"], body: ["raw": ""]),
        ])
        let query = resolver.query().select("params.id")
        let rows = try await query.search("door code").rows(as: Row.self)
        XCTAssertEqual(rows.map(\.id), ["a", "b"])

        // Piq gives no limit, as the resolver would stop before the matches
        let stopping = MailResolver { query in
            let records = ["a", "b"].map {
                ResolverRecord(params: ["id": .string($0)], body: ["raw": .string($0)])
            }
            return Resolved(records: Array(records.prefix(query.limit ?? .max)))
        }
        let last = try await stopping.query().search("b").limit(1).select("params.id")
            .rows(as: Row.self)
        XCTAssertEqual(last.map(\.id), ["b"])

        // Piq finds an invalid search before it calls the resolver
        let uncalled = MailResolver { query in
            XCTFail("the resolver was called")
            return Resolved(records: [])
        }
        do {
            _ = try await uncalled.query().search("").select("params.id").rows(as: Row.self)
            XCTFail("expected an error")
        } catch let error as PiqError {
            XCTAssertTrue(error.message.contains("Invalid search"), error.message)
        }
    }

    func testRecordsAreUnique() async throws {
        // The resolver stops at its limit, so the query would miss rows if it got one
        let stopping = MailResolver(searches: true) { query in
            XCTAssertEqual(Set(query.fields), ["params.id", "frontmatter.from", "frontmatter.n"])
            XCTAssertNil(query.limit)
            let records = [("a", "sam", 4), ("b", "sam", 3), ("c", "alex", 2), ("d", nil, 1)].map {
                ResolverRecord(
                    params: ["id": .string($0.0)],
                    frontmatter: [
                        "from": $0.1.map(DocumentValue.string) ?? .null, "n": .number($0.2),
                    ])
            }
            return Resolved(records: Array(records.prefix(query.limit ?? .max)))
        }
        let query = stopping.query()
            .sort("frontmatter.n", .descending)
            .unique(by: "frontmatter.from")
            .select("params.id")
        let rows = try await query.limit(2).rows(as: Row.self)
        XCTAssertEqual(rows.map(\.id), ["a", "c"])
        // The resolver does the search, and piq still keeps the unique rows
        let searched = try await query.search("door").offset(1).rows(as: Row.self)
        XCTAssertEqual(searched.map(\.id), ["c", "d"])
        let second = try await query.offset(1).first(as: Row.self)
        XCTAssertEqual(second?.id, "c")

        // Piq finds these before it calls the resolver
        let uncalled = MailResolver { _ in
            XCTFail("the resolver was called")
            return Resolved(records: [])
        }
        for (query, message) in [
            (uncalled.query().unique(by: "params.id"), "needs a sort"),
            (uncalled.query().sort("params.id").unique(by: "frontmatter.form"), "frontmatter.form"),
        ] {
            do {
                _ = try await query.select("params.id").rows(as: Row.self)
                XCTFail("expected an error with \(message)")
            } catch let error as PiqError {
                XCTAssertTrue(error.message.contains(message), error.message)
            }
        }
    }

    func testResolverRunsWithoutAQuery() async throws {
        let resolver = MailResolver { query in
            XCTAssertEqual(query.scan, [])
            XCTAssertNil(query.search)
            XCTAssertNil(query.limit)
            return Resolved(records: [], warnings: query.fields + query.sort.map(\.path))
        }
        let resolved = try await resolver.resolve(
            ResolverQuery(
                fields: ["params.id"], filter: [.field("from", .contains("acme"))],
                sort: [.init(path: "frontmatter.n", direction: .descending)]))
        XCTAssertEqual(resolved.warnings, ["params.id", "frontmatter.n"])
    }

    func testErrors() async throws {
        struct Offline: Error {}
        let offline = MailResolver { _ in throw Offline() }
        do {
            _ = try await offline.query().select("params.id").rows(as: Row.self)
            XCTFail("expected an error")
        } catch {
            XCTAssertTrue(error is Offline, "\(error)")
        }

        // Piq finds these before it calls the resolver
        for (path, message) in [
            ("frontmatter.form", "frontmatter.form"), ("frontmatter.*", "can have the same name"),
        ] {
            do {
                _ = try await offline.query().select("params.id", path).rows(as: Row.self)
                XCTFail("expected an error")
            } catch let error as PiqError {
                XCTAssertTrue(error.message.contains(message), error.message)
            }
        }
    }

    func testValuesDoNotChange() async throws {
        let values: [DocumentValue] = [
            nil, true, false, 0, 1, -1, 1.5, 1700000059.4987845, 1e21, 5e-324, 9007199254740991,
            .number(9223372036854775808), "", "é e\u{301} 🎉 日本", "\" \\ / \u{0} \n \u{1f} \u{7f} \u{2028}", ",",
            [], [:], [1, [], [:], "a,"], ["a \"b\"": [nil, ["c": ","]], "": false],
        ]
        let records = values.map { ResolverRecord(frontmatter: ["other": $0]) }
        let rows = try await mail(records).query().select("frontmatter.other")
            .rows(as: [String: DocumentValue].self)
        // `==` ignores the form of accents
        func bytes(_ value: DocumentValue?) -> [UInt8]? {
            if case .string(let text)? = value { return Array(text.utf8) } else { return nil }
        }
        XCTAssertEqual(rows.count, values.count)
        for (row, value) in zip(rows, values) {
            XCTAssertEqual(row["other"], value)
            XCTAssertEqual(bytes(row["other"]), bytes(value))
        }

        // Foundation makes this text, which does not store its characters as UTF-8
        let bridged = NSString(format: "%@ \"é\"", "日本") as String
        let text = try await mail([ResolverRecord(params: ["id": .string(bridged)])]).query()
            .scan("id", .equals(bridged)).select("params.id").rows(as: [String: String].self)
        XCTAssertEqual(text, [["id": "日本 \"é\""]])
    }

    func testNumbersThatJSONCannotRepresent() async throws {
        for number in [Double.nan, .infinity] {
            let resolver = mail([ResolverRecord(params: ["id": "a"], frontmatter: ["n": .number(number)])])
            do {
                _ = try await resolver.query().select("frontmatter.n").rows(as: [String: Double].self)
                XCTFail("expected an error")
            } catch let error as PiqError {
                XCTAssertTrue(error.message.contains("\(number)"), error.message)
            }
            // The query does not need the value
            let rows = try await resolver.query().select("params.id").rows(as: Row.self)
            XCTAssertEqual(rows.count, 1)
        }
    }
}
