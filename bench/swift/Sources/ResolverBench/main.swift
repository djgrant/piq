import Foundation
import Piq

// Times the same queries on the records of a custom resolver and on files. The
// resolver has its records in memory, so its times only include the work of piq.

let arguments = CommandLine.arguments.dropFirst().compactMap { Int($0) }
let count = arguments.first ?? 50_000
let runs = arguments.dropFirst().first ?? 15

struct MemoryResolver: Resolver {
    let fields = [
        "params.id", "frontmatter.from", "frontmatter.subject", "frontmatter.date",
        "frontmatter.size", "frontmatter.to",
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

let directory = FileManager.default.temporaryDirectory
    .appendingPathComponent("piq-bench-\(UUID().uuidString)")
try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
defer { try? FileManager.default.removeItem(at: directory) }

var records: [ResolverRecord] = []
for i in 0..<count {
    // The same width for every name, as files are in the order of their paths
    let id = "m\(1_000_000 + i)"
    let values = frontmatter(i)
    records.append(ResolverRecord(params: ["id": .string(id)], frontmatter: values))
    // JSON is also YAML
    let lines = try values.map { name, value in
        "\(name): \(String(decoding: try JSONEncoder().encode(value), as: UTF8.self))\n"
    }
    try Data("---\n\(lines.joined())---\n".utf8)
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
    ("every field of every record", { $0.select("params.id").select(MemoryResolver(records: []).fields) }),
]

print("\(count) records, median of \(runs) runs\n")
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
        let milliseconds = String(format: "%.0f", Double(median.components.attoseconds) / 1e15
            + Double(median.components.seconds) * 1e3)
        print("\(name) | \(source) | \(milliseconds) ms | \(results.last!.count) rows")
    }
    precondition(results[0] == results[1], "The sources returned different rows")
}
