// swift-tools-version:6.2
import PackageDescription

// `pok test swift` builds this app with Swift's Static Linux SDK
let package = Package(
    name: "StaticApp",
    dependencies: [.package(name: "piq", path: "../../../..")],
    targets: [
        .executableTarget(
            name: "StaticApp", dependencies: [.product(name: "Piq", package: "piq")])
    ]
)
