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
let release = "engine-5fe2ccf940fb"
let checksums = [
    "PiqEngine.xcframework": "c7ed87adc5325b300134a1b3ff69b3e8ddc729e44615e85e4121518e3693286d",
    "PiqEngine.artifactbundle": "39b3eb596efcb0ba010298387b7d77bed1d546477be7e480ec53c23242201353",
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
