// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "BossVPNApp",
    platforms: [
        .macOS(.v14)
    ],
    products: [
        .library(name: "BossVPNCore", targets: ["BossVPNCore"]),
        .executable(name: "BossVPNApp", targets: ["BossVPNApp"])
    ],
    targets: [
        .target(
            name: "BossVPNCore",
            path: "Sources/BossVPNCore"
        ),
        .executableTarget(
            name: "BossVPNApp",
            dependencies: ["BossVPNCore"],
            path: "Sources/BossVPNApp"
        ),
        .testTarget(
            name: "BossVPNCoreTests",
            dependencies: ["BossVPNCore"],
            path: "Tests/BossVPNCoreTests"
        )
    ]
)
