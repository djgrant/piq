import Foundation
import XCTest

@testable import PiqConfig

final class FieldNamesTests: XCTestCase {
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
            try fieldNames(of: Post.self),
            ["title", "status", "priority", "score", "tags", "date", "author", "related"]
        )
    }

    func testUsesCodingKeys() throws {
        struct Message: Decodable {
            let messageId: String
            enum CodingKeys: String, CodingKey { case messageId = "message-id" }
        }
        XCTAssertEqual(try fieldNames(of: Message.self), ["message-id"])
    }

    func testExplainsAnEnumItCannotFill() {
        enum Status: String, Decodable { case draft }
        struct Post: Decodable {
            let title: String
            let status: Status
        }
        XCTAssertThrowsError(try fieldNames(of: Post.self)) { error in
            let message = String(describing: error)
            XCTAssertTrue(message.contains("after the field 'status'"), message)
            XCTAssertTrue(message.contains("CaseIterable"), message)
        }
    }
}

final class InputsTests: XCTestCase {
    func testRecordsWhatTheConfigReads() throws {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("piq-inputs-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        try "hello".write(
            to: root.appendingPathComponent("a.txt"), atomically: true, encoding: .utf8)

        let inputs = Inputs(root: root, environment: ["SET": "yes"])
        XCTAssertEqual(inputs.env("SET"), "yes")
        XCTAssertNil(inputs.env("UNSET"))
        XCTAssertEqual(try inputs.file("a.txt"), "hello")
        XCTAssertEqual(
            inputs.recorded, [.env(name: "SET"), .env(name: "UNSET"), .file(path: "a.txt")])
    }

    func testTracksThePackageThatHoldsTheConfig() {
        let inputs = packageSources(containing: URL(fileURLWithPath: #filePath))
        let paths = inputs.map { input -> String in
            guard case .file(let path) = input else { return "" }
            return path
        }
        XCTAssertTrue(paths.contains { $0.hasSuffix("piq-swift/Package.swift") })
        XCTAssertTrue(paths.contains { $0.hasSuffix("Sources/PiqConfig") })
        XCTAssertTrue(paths.contains { $0.hasSuffix("Sources/PiqConfig/Inputs.swift") })
    }
}
