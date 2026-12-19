import Foundation
import Piq

// Times the same queries on the records of a custom resolver and on files. The
// resolver has its records in memory, so its times only include the work of piq.

let arguments = CommandLine.arguments.dropFirst().compactMap { Int($0) }
let count = arguments.first ?? 50_000
let runs = arguments.dropFirst().first ?? 15
let bodyBytes = arguments.dropFirst(2).first ?? 2_000

struct MemoryResolver: Resolver {
    let fields = [
        "params.id", "frontmatter.from", "frontmatter.subject", "frontmatter.date",
        "frontmatter.size", "frontmatter.to", "body.raw",
    ]
    let records: [ResolverRecord]

    func resolve(_ query: ResolverQuery) async throws -> Resolved { Resolved(records: records) }
}

func frontmatter(_ i: Int) -> [String: DocumentValue] {
    let senders = ["sales@acme.com", "sam@example.com", "alex@example.org", "billing@host.net"]
    let date = "\(2020 + i % 6)-\(10 + i % 3)-\(10 + i % 19)"
    return [
        "from": .string(senders[i % senders.count]),
        "subject": .string("Notes about order \(i * 7919 % count)"),
        "date": .string(date),
        "size": .number(Double(i * 31 % 100_000)),
        "to": ["team@example.com", .string("person\(i % 100)@example.com")],
    ]
}

/// Lines of about 80 characters. The text of each body starts at another word.
func body(_ i: Int) -> String {
    let words = "the quarterly report covers shipping delays and new pricing for every region"
        .split(separator: " ")
    var body = ""
    var lineLength = 0
    var next = i
    while body.utf8.count < bodyBytes {
        let word = words[next % words.count]
        body += word
        lineLength += word.utf8.count + 1
        body += lineLength > 72 ? "\n" : " "
        if lineLength > 72 { lineLength = 0 }
        next += 1
    }
    return body
}

let directory = FileManager.default.temporaryDirectory
    .appendingPathComponent("piq-bench-\(UUID().uuidString)")
try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
defer { try? FileManager.default.removeItem(at: directory) }

var records: [ResolverRecord] = []
for i in 0..<count {
    // The same width for every name, as files are in the order of their paths
    let id = "m\(1_000_000 + i)"
    let values = frontmatter(i)
    let text = body(i)
    records.append(
        ResolverRecord(params: ["id": .string(id)], frontmatter: values, body: ["raw": .string(text)]))
    // JSON is also YAML
    let lines = try values.map { name, value in
        "\(name): \(String(decoding: try JSONEncoder().encode(value), as: UTF8.self))\n"
    }
    try Data("---\n\(lines.joined())---\n\(text)".utf8)
        .write(to: directory.appendingPathComponent("\(id).md"))
}

let sources = [
    ("records", MemoryResolver(records: records).query()),
    ("files", DocumentCollection(base: directory.path, path: "{id}.md").query()),
]
let queries: [(String, (DocumentQuery) -> DocumentQuery)] = [
    (
        "filter, sort, 10 rows",
        {
            $0.filter("from", .contains("acme")).sort("frontmatter.date", .descending)
                .sort("params.id").limit(10).select("params.id", "frontmatter.subject")
        }
    ),
    (
        "filter, sort, every match",
        {
            $0.filter("from", .contains("acme")).sort("frontmatter.date", .descending)
                .sort("params.id").select("params.id", "frontmatter.subject")
        }
    ),
    (
        "every field except the body",
        { $0.select(MemoryResolver(records: []).fields.filter { $0 != "body.raw" }) }
    ),
    ("search, no match", { $0.search("absent").select("params.id") }),
    ("search, words in every body", { $0.search("shipping delays").select("params.id") }),
    ("search, phrase", { $0.search("\"shipping delays\"").select("params.id") }),
    (
        "search, latest 10",
        {
            $0.search("shipping delays").sort("params.id", .descending).limit(10)
                .select("params.id")
        }
    ),
]

print("\(count) records, \(bodyBytes) byte bodies, median of \(runs) runs\n")
for (name, change) in queries {
    var results: [[[String: DocumentValue]]] = []
    for (source, query) in sources {
        let query = change(query)
        // The first run reads the files into the system's cache
        results.append(try await query.rows(as: [String: DocumentValue].self))
        var times: [Duration] = []
        for _ in 0..<runs {
            let start = ContinuousClock.now
            _ = try await query.rows(as: [String: DocumentValue].self)
            times.append(ContinuousClock.now - start)
        }
        let median = times.sorted()[runs / 2]
        let milliseconds = String(format: "%.1f", Double(median.components.attoseconds) / 1e15
            + Double(median.components.seconds) * 1e3)
        print("\(name) | \(source) | \(milliseconds) ms | \(results.last!.count) rows")
    }
    precondition(results[0] == results[1], "The sources returned different rows")
}
