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
let release = "engine-02e4dcdbb992"
let checksums = [
    "PiqEngine.xcframework": "3828cf77052820415b637b0b3057cb0a2545de8a38bedb1b23e112a60e127c7a",
    "PiqEngine.artifactbundle": "ce4371ec3999b68bd882adf857428a43cd1e4efd43963194985abdb2d4bcc5e6",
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
