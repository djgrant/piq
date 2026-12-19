import Piq

struct Note: Decodable {
    let slug: String
    let priority: Int
}

let notes = DocumentCollection(base: CommandLine.arguments[1], path: "{year}/{slug}.md")
let rows = try await notes.query()
    .sort("params.slug", .ascending)
    .select("params.slug", "frontmatter.priority")
    .rows(as: Note.self)
for note in rows { print(note.slug, note.priority) }
