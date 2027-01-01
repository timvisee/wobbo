// swift-tools-version: 6.0
// What the app does apart from its looks. Without anything of Apple, so that it's tested on Linux too.
import PackageDescription

let package = Package(
    name: "WobboCore",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [.library(name: "WobboCore", targets: ["WobboCore"])],
    dependencies: [
        // Only for Linux, as Apple's systems have CryptoKit.
        .package(url: "https://github.com/apple/swift-crypto.git", "3.0.0"..<"5.0.0"),
    ],
    targets: [
        .target(name: "WobboCore", dependencies: [.product(name: "Crypto", package: "swift-crypto", condition: .when(platforms: [.linux]))]),
        .testTarget(name: "WobboCoreTests", dependencies: ["WobboCore"]),
    ]
)
