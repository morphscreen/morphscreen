// swift-tools-version: 5.9
// The SwiftUI SDK: the Rust core (HoundCore, built by build-core.sh) and the
// views that render its op stream natively on iOS and macOS.
import PackageDescription

let package = Package(
    name: "HoundUI",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [
        .library(name: "HoundUI", targets: ["HoundUI"]),
    ],
    targets: [
        .binaryTarget(name: "HoundCore", path: "Frameworks.nosync/HoundCore.xcframework"),
        .target(name: "HoundUI", dependencies: ["HoundCore"]),
        .testTarget(name: "HoundUITests", dependencies: ["HoundUI"]),
    ]
)
