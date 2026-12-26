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
let release = "engine-d60736bee523"
let checksums = [
    "PiqEngine.xcframework": "9cc3c718c679054c72d511a9d893ece3b0ce5c5576ef44f06963e5fa1a05991a",
    "PiqEngine.artifactbundle": "345392a8325ee07b52560dae5fd92c71a9ec498c0777d812c2e60e8845aacf65",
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
