// swift-tools-version:5.9
import PackageDescription

// Swift only installs packages from a manifest at the root of a repository
let package = Package(
    name: "piq",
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
