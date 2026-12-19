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
let release = "engine-0b328d8065e5"
let checksums = [
    "PiqEngine.xcframework": "c92fad5ec4550c277b7c9aeba39abe448134e5229c11fba74327024c7605d1b6",
    "PiqEngine.artifactbundle": "6f843a52d302753e32571669b297d4fb839f5e4549b155b754f9aa89bd55954c",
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
