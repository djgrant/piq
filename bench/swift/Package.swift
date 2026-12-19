// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "ResolverBench",
    platforms: [.macOS(.v13)],
    dependencies: [.package(name: "piq", path: "../..")],
    targets: [
        .executableTarget(
            name: "ResolverBench", dependencies: [.product(name: "Piq", package: "piq")])
    ]
)
