// swift-tools-version:5.9
// Only for testing the part without a screen, on Linux or a Mac: the app itself is put together by build.py and needs no packages.
import PackageDescription
let package = Package(name: "VoisifyRemote", platforms: [.macOS(.v14)], dependencies: [.package(url: "https://github.com/apple/swift-crypto.git", "3.0.0"..<"4.0.0")], targets: [
    .target(name: "Core", dependencies: [.product(name: "Crypto", package: "swift-crypto")], path: "Core"),
    .executableTarget(name: "check", dependencies: ["Core"], path: "Check"),
])
