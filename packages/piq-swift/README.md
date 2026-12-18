# PiqConfig for Swift

Describes a project's piq collections with Swift types, so an app and the `piq` command can share one definition.

Add an executable target to your package that depends on `PiqConfig`:

```swift
import PiqConfig

struct Note: Decodable {
    let title: String
    let tags: [String]?
}

try configurePiq { inputs in
    [
        "notes": try .markdown(
            base: inputs.env("NOTES_DIR") ?? "notes",
            path: "{year}/{slug}.md",
            frontmatter: Note.self
        )
    ]
}
```

Then name the executable in `piq.json`:

```json
{ "generator": { "command": ["swift", "run", "--quiet", "piq-config"] } }
```

piq builds and runs the package once, then saves the result. It runs the package again when its sources change, or when a value read through `inputs` changes.

- Read environment variables and files through `inputs`. piq does not notice values read in other ways.
- Enums used as field types must be `CaseIterable`.
- Only sources in this package are tracked. If the types live in another local package, run `piq` with `--no-cache` after changing them.
