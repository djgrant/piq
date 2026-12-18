import Foundation
import XCTest

@testable import PiqConfig

private func fields<T: Decodable>(of type: T.Type) throws -> [String] {
    try Piq.Collection.markdown(base: "", path: "", frontmatter: type).fields
}

final class FieldTests: XCTestCase {
    func testListsFieldsInOrder() throws {
        enum Status: String, Decodable, CaseIterable { case draft, published }
        struct Author: Decodable { let name: String }
        struct Post: Decodable {
            let title: String
            let status: Status
            let priority: Int
            let score: Double?
            let tags: [String]
            let date: Date
            let author: Author
            let related: [String: Status]?
        }
        XCTAssertEqual(
            try fields(of: Post.self),
            ["title", "status", "priority", "score", "tags", "date", "author", "related"]
        )
    }

    func testUsesCodingKeys() throws {
        struct Message: Decodable {
            let messageId: String
            enum CodingKeys: String, CodingKey { case messageId = "message-id" }
        }
        XCTAssertEqual(try fields(of: Message.self), ["message-id"])
    }

    func testExplainsAnEnumItCannotFill() {
        enum Status: String, Decodable { case draft }
        struct Post: Decodable {
            let title: String
            let status: Status
        }
        XCTAssertThrowsError(try fields(of: Post.self)) { error in
            let message = String(describing: error)
            XCTAssertTrue(message.contains("after the field 'status'"), message)
            XCTAssertTrue(message.contains("CaseIterable"), message)
        }
    }
}

final class ManifestTests: XCTestCase {
    func testRecordsWhatTheConfigReads() throws {
        let file = FileManager.default.temporaryDirectory
            .appendingPathComponent("piq-\(UUID().uuidString)").path
        try "héllo".write(toFile: file, atomically: true, encoding: .utf8)
        defer { try? FileManager.default.removeItem(atPath: file) }

        let inputs = Piq.Inputs()
        XCTAssertNotNil(inputs.env("PATH"))
        XCTAssertNil(inputs.env("PIQ_TEST_UNSET"))
        XCTAssertEqual(try inputs.file(file), "héllo")
        XCTAssertThrowsError(try inputs.file("/no/such/file"))
        XCTAssertEqual(
            inputs.recorded,
            [.env("PATH"), .env("PIQ_TEST_UNSET"), .file(file), .file("/no/such/file")]
        )
    }

    func testWritesValidJSON() throws {
        struct Empty: Decodable {}
        let base = "quote \" backslash \\ tab \t newline \n é 🎉"
        let collection = try Piq.Collection.markdown(
            base: base, path: "{a}.md", frontmatter: Empty.self, body: [.raw, .headings])
        let inputs = Piq.Inputs()
        _ = inputs.env("A")
        let text = Piq.manifest(collections: ["b": collection, "a": collection], inputs: inputs)
        let json = try JSONSerialization.jsonObject(with: Data(text.utf8)) as? NSDictionary
        let expected: NSDictionary = ["base": base, "path": "{a}.md", "fields": [], "body": ["raw", "headings"]]
        XCTAssertEqual(
            json,
            [
                "version": 1, "inputs": [["type": "env", "name": "A"]],
                "collections": ["a": expected, "b": expected],
            ]
        )
    }
}
