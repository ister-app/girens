// swift-tools-version: 6.0

import PackageDescription

let package = Package(
    name: "Girens",
    defaultLocalization: "en",
    platforms: [
        .iOS(.v17),
    ],
    products: [
        // The application; xtool makes the bundle around it.
        .library(
            name: "Girens",
            targets: ["Girens"]
        ),
    ],
    targets: [
        // The header of girens-bridge, which `build-core.sh` writes.
        .target(
            name: "girens_bridgeFFI"
        ),
        .target(
            name: "Girens",
            dependencies: ["girens_bridgeFFI"],
            // The texts, which `make-strings.py` writes.
            resources: [.process("Resources")],
            swiftSettings: [
                // The bindings are generated for Swift 5.
                .swiftLanguageMode(.v5),
            ],
            linkerSettings: [
                // Where `build-core.sh` puts libgirens_bridge.a.
                .unsafeFlags(["-L\(Context.packageDirectory)/.core/lib"]),
                .linkedLibrary("girens_bridge"),
                .linkedLibrary("iconv"),
                .linkedFramework("Security"),
                .linkedFramework("CoreFoundation"),
                .linkedFramework("SystemConfiguration"),
            ]
        ),
    ]
)
