// swift-tools-version: 6.0

import PackageDescription

// What the app on an Apple Watch and the app on its iPhone say to each
// other, and what the watch makes of it. Nothing of a screen or of the
// system is in here, so that it builds and is tested on any computer:
//
//     cd ios/WatchLink && swift test
let package = Package(
    name: "WatchLink",
    platforms: [
        .iOS(.v17),
        .macOS(.v15),
        .watchOS(.v10),
    ],
    products: [
        .library(name: "WatchLink", targets: ["WatchLink"]),
    ],
    targets: [
        .target(name: "WatchLink"),
        .testTarget(name: "WatchLinkTests", dependencies: ["WatchLink"]),
    ]
)
