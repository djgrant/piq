// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "notes",
    dependencies: [.package(path: "../../../packages/piq-swift")],
    targets: [
        .executableTarget(
            name: "piq-config",
            dependencies: [.product(name: "PiqConfig", package: "piq-swift")]
        )
    ]
)
