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

// Linux needs Swift 6.2 for this kind of bundle
#if os(Linux)
let engine = "dist/swift/PiqEngine.artifactbundle"
#else
let engine = "dist/swift/PiqEngine.xcframework"
#endif

// `pok build swift` creates the engine. Until a release has one to download,
// the package leaves Piq out when it has not been built
if FileManager.default.fileExists(atPath: "\(Context.packageDirectory)/\(engine)") {
    package.products.append(.library(name: "Piq", targets: ["Piq"]))
    package.targets += [
        .binaryTarget(name: "PiqEngine", path: engine),
        .target(name: "Piq", dependencies: ["PiqEngine"], path: "sdks/swift/Sources/Piq"),
        .testTarget(name: "PiqTests", dependencies: ["Piq"], path: "sdks/swift/Tests/PiqTests"),
    ]
}
