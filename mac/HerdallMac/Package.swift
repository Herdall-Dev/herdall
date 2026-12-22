// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "HerdallMac",
    platforms: [
        .macOS(.v14),
    ],
    products: [
        .library(name: "HerdallMacCore", targets: ["HerdallMacCore"]),
        .executable(name: "HerdallMac", targets: ["HerdallMac"]),
    ],
    targets: [
        .target(
            name: "HerdallMacCore",
            path: "Sources/HerdallMacCore"
        ),
        .executableTarget(
            name: "HerdallMac",
            dependencies: ["HerdallMacCore"],
            path: "Sources/HerdallMac"
        ),
        .testTarget(
            name: "HerdallMacCoreTests",
            dependencies: ["HerdallMacCore"],
            path: "Tests/HerdallMacCoreTests"
        ),
    ]
)
