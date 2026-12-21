import Foundation
import Piq
import XCTest

final class QueryTests: XCTestCase {
    private var base = URL(fileURLWithPath: "/")
    private var posts: DocumentCollection {
        DocumentCollection(base: base.path, path: "{year}/{slug}.md")
    }

    override func setUpWithError() throws {
        base = FileManager.default.temporaryDirectory
            .appendingPathComponent("piq-\(UUID().uuidString)")
        try write("2025/old.md", "title: Old\npriority: 1\ntags: [a]")
        try write("2026/new.md", "title: New 🎉\npriority: 3\ntitle2: x")
        try write("2026/draft.md", "title: Draft\npriority: 2\ndraft: true")
    }

    override func tearDownWithError() throws {
        try FileManager.default.removeItem(at: base)
    }

    private func write(_ name: String, _ frontmatter: String) throws {
        let file = base.appendingPathComponent(name)
        try FileManager.default.createDirectory(
            at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("---\n\(frontmatter)\n---\n\n# Body\n".utf8).write(to: file)
    }

    private struct Post: Decodable, Equatable {
        let slug: String
        let title: String
        let priority: Int
        let draft: Bool?
        let tags: [String]?
    }

    func testDecodesRows() async throws {
        let query = posts.query()
            .sort("frontmatter.priority", .descending)
            .select("params.slug", "frontmatter.title", "frontmatter.priority")
            .select("frontmatter.draft", "frontmatter.tags")
        let expected = [
            Post(slug: "new", title: "New 🎉", priority: 3, draft: nil, tags: nil),
            Post(slug: "draft", title: "Draft", priority: 2, draft: true, tags: nil),
            Post(slug: "old", title: "Old", priority: 1, draft: nil, tags: ["a"]),
        ]
        let rows = try await query.rows(as: Post.self)
        XCTAssertEqual(rows, expected)

        let first = try await query.first(as: Post.self)
        XCTAssertEqual(first, expected[0])
        let none = try await query.scan("year", .equals("1999")).first(as: Post.self)
        XCTAssertNil(none)
        let second = try await query.offset(1).limit(2).first(as: Post.self)
        XCTAssertEqual(second, expected[1])
        let past = try await query.offset(3).first(as: Post.self)
        XCTAssertNil(past)
        let zero = try await query.limit(0).first(as: Post.self)
        XCTAssertNil(zero)
    }

    private func check(
        _ expected: String..., line: UInt = #line,
        _ change: (DocumentQuery) -> DocumentQuery
    ) async throws {
        let query = posts.query().sort("params.slug").select("params.slug")
        let rows = try await change(query).rows(as: [String: String].self)
        XCTAssertEqual(rows.map { $0["slug"] }, expected, line: line)
    }

    func testConstraints() async throws {
        let two = 2
        try await check("draft") { $0.filter("priority", .equals(two)) }
        try await check("draft") { $0.filter("priority", .equals(2.0)) }
        try await check("draft") { $0.filter("draft", .equals(true)) }
        try await check() { $0.filter("title", .equals("old")) }
        try await check("old") { $0.filter("title", .equals("old", ignoringCase: true)) }
        try await check("draft") { $0.scan("slug", .contains("RAF", ignoringCase: true)) }
        try await check("old") { $0.filter("tags", .contains("a")) }

        // Literals and variables of each type compile without annotations
        let (numbers, texts, half) = ([1, 2], ["New 🎉", "Old"], 1.5)
        try await check("draft", "old") { $0.filter("priority", .in(numbers)) }
        try await check("draft", "old") { $0.filter("priority", .in([1, 2.0])) }
        try await check("new", "old") { $0.filter("title", .in(texts)) }
        try await check("old") { $0.filter("title", .in(["OLD", "x"], ignoringCase: true)) }
        try await check("draft", "old") { $0.filter("title", .in(["Old", 2, nil, "Draft"])) }
        try await check() { $0.filter("title", .in([])) }

        try await check("new") { $0.filter("priority", .greaterThan(two)) }
        try await check("draft") { $0.filter("priority", .atLeast(two, lessThan: 3)) }
        try await check("draft") { $0.filter("priority", .greaterThan(half, atMost: 2)) }
        try await check("draft") { $0.filter("priority", .greaterThan(1, lessThan: 2.5)) }
        try await check("draft") { $0.filter("title", .atLeast("Draft", lessThan: "New")) }
        try await check("old") { $0.scan("year", .lessThan(2026)) }
        try await check("old") { $0.scan("year", .atMost("2025")) }

        let (double, int64, byte) = (2.0, Int64(2), UInt8(2))
        try await check("draft") { $0.filter("priority", .equals(double)) }
        try await check("draft") { $0.filter("priority", .equals(int64)) }
        try await check("draft") { $0.filter("priority", .in([double])) }
        try await check("draft") { $0.filter("priority", .in([byte])) }
        try await check("new") { $0.filter("priority", .greaterThan(double)) }
        try await check("draft") { $0.filter("priority", .atLeast(int64, lessThan: 3)) }
        try await check("draft", "old") { $0.filter("priority", .atMost(byte)) }

        try await check("new") { $0.filter("title", .contains(word: "NEW", ignoringCase: true)) }
        try await check() { $0.filter("title", .contains(word: "raft")) }
        try await check("old") { $0.filter("tags", .exists()) }
        try await check("draft", "new") { $0.filter("tags", .exists(false)) }
        try await check("draft", "new") { $0.filter("tags", .not(.contains("a"))) }
    }

    func testGroups() async throws {
        try await check("draft", "old") {
            $0.filter(
                .any(
                    .field("title", .equals("Old")),
                    .field("draft", .exists())))
        }
        try await check("new") {
            $0.scan(.all(.field("year", .equals(2026)), .field("slug", .not(.contains("raf")))))
        }
        try await check("draft", "old") {
            $0.filter(
                .any(
                    .all(.field("priority", .atLeast(2)), .field("draft", .equals(true))),
                    .field("tags", .contains("a"))))
        }
        let years = ["2024", "2025"]
        try await check("old") { $0.scan(.any(years.map { .field("year", .equals($0)) })) }
    }

    func testRepeatedCallsAllApply() async throws {
        try await check("draft") {
            $0.filter("priority", .greaterThan(1)).filter("priority", .lessThan(3))
        }
        try await check() { $0.scan("year", .equals("2025")).scan("year", .equals("2026")) }
        try await check("new") {
            $0.scan(.any(.field("slug", .equals("old")), .field("slug", .equals("new"))))
                .scan("year", .equals("2026"))
        }
        try await check("draft") {
            $0.filter(.any(.field("priority", .equals(1)), .field("priority", .equals(2))))
                .filter(.any(.field("priority", .equals(2)), .field("priority", .equals(3))))
        }

        // A later call does not hide the error in an empty group
        for empty in [Condition.any(), .all()] {
            let query = posts.query().filter(empty).filter("priority", .equals(1))
            do {
                _ = try await query.select("params.slug").rows(as: [String: String].self)
                XCTFail("expected an error")
            } catch let error as PiqError {
                XCTAssertTrue(error.message.contains("needs at least one item"), error.message)
            }
        }
    }

    func testSummaryAliases() async throws {
        let rows = try await posts.query().groupBy("params.year", as: "y")
            .sum("frontmatter.priority", as: "total").count().having("count", .greaterThan(1))
            .rows(as: [String: DocumentValue].self)
        XCTAssertEqual(rows, [["y": "2026", "total": 5, "count": 2]])
        let selected = try await posts.query().sort("params.slug")
            .select("params.slug", as: "id").first(as: [String: String].self)
        XCTAssertEqual(selected, ["id": "draft"])
    }

    func testLimitBy() async throws {
        try write("2026/last.md", "title: Last\npriority: 3\ndraft: true")
        // By priority, the posts are last, new, draft and old
        let query = posts.query()
            .sort("frontmatter.priority", .descending).sort("params.slug")
            .select("params.slug")
        func check(
            _ expected: String..., line: UInt = #line,
            _ change: (DocumentQuery) -> DocumentQuery
        ) async throws {
            let rows = try await change(query).rows(as: [String: String].self)
            XCTAssertEqual(rows.map { $0["slug"] }, expected, line: line)
        }
        try await check("last", "old") { $0.limitBy("params.year", 1) }
        try await check("last", "new", "old") {
            $0.limitBy(["params.year", "frontmatter.draft"], 1)
        }
        try await check("last", "new", "old") { $0.limitBy("params.year", 2) }

        // The order of the calls makes no difference
        try await check("old") { $0.limit(1).offset(1).limitBy("params.year", 1) }
        try await check("new", "old") {
            $0.limitBy("params.year", 1).filter("draft", .exists(false))
        }

        let second = try await query.limitBy("params.year", 1).offset(1)
            .first(as: [String: String].self)
        XCTAssertEqual(second, ["slug": "old"])
    }

    func testLimitByReportsErrors() async throws {
        let sorted = posts.query().sort("params.slug")
        for (query, message) in [
            (posts.query().limitBy("params.year", 1), "needs a sort"),
            (sorted.limitBy("params.year", -1), "positive integer"),
            (sorted.limitBy("params.year", 1).limitBy("params.slug", 2), "once"),
            (sorted.select("params.year", as: "a.b"), "Invalid select alias"),
            (sorted.limitBy("params.*", 1), "needs the path of a field"),
            (sorted.limitBy("params.yaer", 1), "params.yaer"),
            (sorted.limitBy("", 1), "needs the path of a field"),
        ] {
            do {
                _ = try await query.select("params.slug").rows(as: [String: String].self)
                XCTFail("expected an error with \(message)")
            } catch let error as PiqError {
                XCTAssertTrue(error.message.contains(message), error.message)
            }
        }
    }

    func testNamesRowsByPathWhenNamesRepeat() async throws {
        try write("2026/both.md", "slug: other")
        let both = posts.query().scan("slug", .equals("both"))
        for other in ["frontmatter.slug", "frontmatter.*"] {
            do {
                _ = try await both.select("params.slug", other).rows(as: [String: String].self)
                XCTFail("expected an error for \(other)")
            } catch let error as PiqError {
                XCTAssertTrue(error.message.contains("can have the same name"), error.message)
            }
        }
        let query = both.select("params.slug", "frontmatter.slug")
        struct Row: Decodable, Equatable {
            let file: String
            let document: String
            enum CodingKeys: String, CodingKey {
                case file = "params.slug"
                case document = "frontmatter.slug"
            }
        }
        let rows = try await query.rows(as: Row.self, keys: .path)
        XCTAssertEqual(rows, [Row(file: "both", document: "other")])
    }

    func testFindsAccentsInFileNames() async throws {
        // On macOS, Foundation saves this as an `e` and an accent
        try write("2026/Café.md", "title: Menu")
        let query = posts.query().select("params.slug")
        for constraint in [Constraint.equals("Café"), .contains("fé")] {
            let rows = try await query.scan("slug", constraint)
                .rows(as: [String: String].self)
            XCTAssertEqual(rows.map { Array($0["slug"]!.utf8) }, [Array("Café".utf8)])
        }
    }

    func testSelectsTheBody() async throws {
        let query = posts.query().scan("slug", .equals("old")).select("body.*")
        let first = try await query.first(as: [String: DocumentValue].self)
        let row = try XCTUnwrap(first)
        XCTAssertEqual(row["raw"], "# Body\n")
        XCTAssertEqual(row["headings"], [["depth": 1, "text": "Body", "slug": "body"]])
        XCTAssertEqual(Set(row.keys), ["raw", "html", "headings"])
    }

    func testReportsErrors() async throws {
        let missing = DocumentCollection(base: "/no/such/directory", path: "{a}.md")
        do {
            _ = try await missing.query().select("params.a").rows(as: [String: String].self)
            XCTFail("expected an error")
        } catch let error as PiqError {
            XCTAssertTrue(error.message.contains("/no/such/directory"), error.message)
        }

        try Data("---\ntitle: never closed".utf8)
            .write(to: base.appendingPathComponent("2026/broken.md"))
        do {
            _ = try await posts.query().select("frontmatter.title")
                .rows(as: [String: String?].self)
            XCTFail("expected an error")
        } catch let error as PiqError {
            XCTAssertTrue(error.file?.hasSuffix("2026/broken.md") ?? false, "\(error)")
            XCTAssertEqual(error.localizedDescription, error.message)
        }
    }

    func testRunsManyQueriesAtOnce() async throws {
        let query = posts.query().select("params.slug")
        try await withThrowingTaskGroup(of: Int.self) { group in
            for _ in 0..<200 {
                group.addTask { try await query.rows(as: [String: String].self).count }
            }
            for try await count in group { XCTAssertEqual(count, 3) }
        }
    }

    /// Returns the slugs of the posts that match every search.
    private func slugs(_ searches: [String]) async throws -> [String] {
        var query = posts.query().sort("params.slug").select("params.slug")
        for search in searches { query = query.search(search) }
        return try await query.rows(as: [String: String].self).compactMap { $0["slug"] }
    }

    func testEverySearchHasToMatch() async throws {
        for (searches, expected) in [
            (["BODY"], ["draft", "new", "old"]),
            (["body draft"], ["draft"]),
            (["body", "draft"], ["draft"]),
            (["body", "new", "draft"], []),
            (["\"# body\"", "new"], ["new"]),
            (["\"body #\"", "new"], []),
        ] {
            let actual = try await slugs(searches)
            XCTAssertEqual(actual, expected, "\(searches)")
        }
    }

    func testJoiningSearchesDoesNotHideErrors() async throws {
        for searches in [
            ["", "body"], ["body", ""], ["body", " \n\u{feff}", "new"],
            // Together, these would have an even number of quotes
            ["\"body", "new\""], ["body", "\"new", "\"old"],
            // An accent after a quote is a part of the same `Character`
            ["\"\u{301}body", "new\""], ["body", "\"\""],
        ] {
            do {
                let actual = try await slugs(searches)
                XCTFail("\(searches): expected an error, and not \(actual)")
            } catch let error as PiqError {
                XCTAssertTrue(error.message.contains("Invalid search"), error.message)
            }
        }

        // JavaScript does not count U+0085 as whitespace, so this is a word
        let rows = try await slugs(["\u{85}", "body"])
        XCTAssertEqual(rows, [])
    }
}
