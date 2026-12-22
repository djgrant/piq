// swift-tools-version:5.9
import Foundation
import PackageDescription

// Swift only installs packages from a manifest at the root of a repository
let package = Package(
    name: "piq",
    platforms: [.macOS(.v11)],
    products: [
        .library(name: "PiqConfig", targets: ["PiqConfig"])
    ],
    targets: [
        .target(name: "PiqConfig", path: "sdks/swift/Sources/PiqConfig"),
        .testTarget(
            name: "PiqConfigTests",
            dependencies: ["PiqConfig"],
            path: "sdks/swift/Tests/PiqConfigTests"
        ),
    ]
)

// The engine that apps download. `pok swift release` writes these values
let release = "engine-59287c8826d3"
let checksums = [
    "PiqEngine.xcframework": "1462a656cf55e9c546d082cd6d6c85d8755bf887635f254d80f6b97e533a6bdf",
    "PiqEngine.artifactbundle": "99c7693cb70b4d27529194048adeff368f0d0007661d4d3369c4395d6770bfd7",
]

#if os(Linux)
let engine = "PiqEngine.artifactbundle"
#else
let engine = "PiqEngine.xcframework"
#endif

var engineTarget: Target?
// Older versions of Swift cannot read the engine for Linux
#if !os(Linux) || compiler(>=6.2)
if FileManager.default.fileExists(atPath: "\(Context.packageDirectory)/dist/swift/\(engine)") {
    // Created by `pok build swift`, to work on the engine
    engineTarget = .binaryTarget(name: "PiqEngine", path: "dist/swift/\(engine)")
} else if !release.isEmpty {
    engineTarget = .binaryTarget(
        name: "PiqEngine",
        url: "https://github.com/djgrant/piq/releases/download/\(release)/\(engine).zip",
        checksum: checksums[engine]!
    )
}
#endif

if let engineTarget {
    package.products.append(.library(name: "Piq", targets: ["Piq"]))
    package.targets += [
        engineTarget,
        .target(name: "Piq", dependencies: ["PiqEngine"], path: "sdks/swift/Sources/Piq"),
        .testTarget(name: "PiqTests", dependencies: ["Piq"], path: "sdks/swift/Tests/PiqTests"),
    ]
}
