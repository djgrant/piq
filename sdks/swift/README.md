# PiqConfig for Swift

The library that `piq.config.swift` imports. The [CLI manual](../../docs/manual/cli.md#other-config-languages) shows how to write a config.

The `piq` command contains a copy of `Piq.swift`. It compiles the library once for each Swift version and runs configs in Swift's interpreter. Building a package with SwiftPM instead took 7 seconds for a new project and more than 1 second when nothing had changed.

To test:

```bash
swift test                    # in the root of the repository
cargo test -p piq-cli swift   # the command, with a real config
```

Keep the library to one file without `import Foundation`, so that it compiles quickly.
