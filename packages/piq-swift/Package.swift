// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "piq",
    products: [
        .library(name: "PiqConfig", targets: ["PiqConfig"])
    ],
    targets: [
        .target(name: "PiqConfig"),
        .testTarget(name: "PiqConfigTests", dependencies: ["PiqConfig"]),
    ]
)
