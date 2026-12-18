import PiqConfig

enum Status: String, Decodable, CaseIterable {
    case draft, published
}

struct Note: Decodable {
    let title: String
    let status: Status
    let priority: Int
    let summary: String?
    let tags: [String]?
}

try configurePiq { _ in
    [
        "notes": try .markdown(
            base: "content",
            path: "{year}/{slug}.md",
            frontmatter: Note.self
        )
    ]
}
