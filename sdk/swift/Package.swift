// swift-tools-version: 5.9
// The SwiftUI SDK: the Rust core (MorphScreenCore, built by build-core.sh) and the
// views that render its op stream natively on iOS and macOS.
import PackageDescription

let package = Package(
    name: "MorphScreen",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [
        .library(name: "MorphScreen", targets: ["MorphScreen"]),
    ],
    targets: [
        .binaryTarget(name: "MorphScreenCore", path: "Frameworks.nosync/MorphScreenCore.xcframework"),
        .target(name: "MorphScreen", dependencies: ["MorphScreenCore"]),
        .testTarget(name: "MorphScreenTests", dependencies: ["MorphScreen"]),
    ]
)
