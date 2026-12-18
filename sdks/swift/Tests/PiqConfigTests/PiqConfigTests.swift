import Foundation
import XCTest

@testable import PiqConfig

private typealias Field = Piq.Collection.Field

private func fields<T: Decodable>(
    of type: T.Type, descriptions: [String: String] = [:]
) throws -> [Field] {
    try Piq.Collection.markdown(
        base: "", path: "", frontmatter: type, descriptions: descriptions
    ).fields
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
            let pinned: Bool
            let subtitle: String?
            let archived: Bool?
            let previous: Status?
            let updated: Date?
        }
        XCTAssertEqual(
            try fields(of: Post.self),
            [
                Field(name: "title", type: .string),
                Field(name: "status", type: .string),
                Field(name: "priority", type: .number),
                Field(name: "score", type: .number, optional: true),
                Field(name: "tags", type: .array),
                Field(name: "date"),
                Field(name: "author", type: .object),
                Field(name: "related", type: .object, optional: true),
                Field(name: "pinned", type: .boolean),
                Field(name: "subtitle", type: .string, optional: true),
                Field(name: "archived", type: .boolean, optional: true),
                Field(name: "previous", type: .string, optional: true),
                Field(name: "updated", optional: true),
            ]
        )
    }

    func testReadsFieldsOfCustomDecoding() throws {
        struct Post: Decodable {
            let title: String
            let count: Int?
            enum CodingKeys: CodingKey { case title, count }
            init(from decoder: Decoder) throws {
                let values = try decoder.container(keyedBy: CodingKeys.self)
                title = try values.decodeIfPresent(String.self, forKey: .title) ?? "Untitled"
                count = try values.decodeNil(forKey: .count)
                    ? nil : values.decode(Int.self, forKey: .count)
            }
        }
        XCTAssertEqual(
            try fields(of: Post.self),
            [Field(name: "title", type: .string, optional: true), Field(name: "count")]
        )
    }

    func testAddsDescriptions() throws {
        struct Post: Decodable { let title: String }
        XCTAssertEqual(
            try fields(of: Post.self, descriptions: ["title": "The heading"]),
            [Field(name: "title", type: .string, description: "The heading")]
        )
        XCTAssertThrowsError(try fields(of: Post.self, descriptions: ["titel": ""])) { error in
            XCTAssertTrue(String(describing: error).contains("'titel'"), "\(error)")
        }
    }

    func testUsesCodingKeys() throws {
        struct Message: Decodable {
            let messageId: String
            enum CodingKeys: String, CodingKey { case messageId = "message-id" }
        }
        XCTAssertEqual(try fields(of: Message.self), [Field(name: "message-id", type: .string)])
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
        struct Note: Decodable { let title: String? }
        let base = "quote \" backslash \\ tab \t newline \n é 🎉"
        let collection = try Piq.Collection.markdown(
            base: base, path: "{a}.md", frontmatter: Note.self, descriptions: ["title": base], body: [.raw, .headings])
        let inputs = Piq.Inputs()
        _ = inputs.env("A")
        let text = Piq.manifest(collections: ["b": collection, "a": collection], inputs: inputs)
        let json = try JSONSerialization.jsonObject(with: Data(text.utf8)) as? NSDictionary
        let expected: NSDictionary = [
            "base": base, "path": "{a}.md", "body": ["raw", "headings"],
            "fields": [["name": "title", "type": "string", "optional": true, "description": base]],
        ]
        XCTAssertEqual(
            json,
            [
                "version": 1, "inputs": [["type": "env", "name": "A"]],
                "collections": ["a": expected, "b": expected],
            ]
        )
    }
}
