/// What the piq command needs to know about a project. See `spec/README.md`
/// in the piq repository for the format.
struct Manifest: Encodable {
    var version = 1
    var inputs: [Input]
    var collections: [String: Collection]
}

/// Something the collections depend on, which piq checks before it reuses a
/// manifest.
enum Input: Encodable, Hashable {
    case file(path: String)
    case env(name: String)

    private enum CodingKeys: String, CodingKey {
        case type, path, name
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .file(let path):
            try container.encode("file", forKey: .type)
            try container.encode(path, forKey: .path)
        case .env(let name):
            try container.encode("env", forKey: .type)
            try container.encode(name, forKey: .name)
        }
    }
}
