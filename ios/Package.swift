// swift-tools-version: 6.0

import PackageDescription

// For the Mac the application is a program of its own; for the iPhone
// xtool makes one of the library. `build-macos.sh` sets this.
let mac = Context.environment["GIRENS_MACOS"] != nil

let package = Package(
    name: "Girens",
    defaultLocalization: "en",
    platforms: [
        .iOS(.v17),
        .macOS(.v15),
    ],
    products: [
        // The application; xtool or `build-macos.sh` makes the bundle around it.
        mac
            ? .executable(name: "Girens", targets: ["Girens"])
            : .library(name: "Girens", targets: ["Girens"]),
    ],
    targets: [
        // The header of girens-bridge, which `build-core.sh` writes.
        .target(
            name: "girens_bridgeFFI"
        ),
        girens(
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
                .unsafeFlags(["-L\(Context.packageDirectory)/.core/lib"], .when(platforms: [.iOS])),
                .unsafeFlags(["-L\(Context.packageDirectory)/.core/lib-macos"], .when(platforms: [.macOS])),
                .linkedLibrary("girens_bridge"),
                .linkedLibrary("iconv"),
                .linkedFramework("Security"),
                .linkedFramework("CoreFoundation"),
                .linkedFramework("SystemConfiguration"),
            ]
        ),
    ]
)

/// The target of the application: a program for the Mac, a library for xtool.
func girens(
    name: String, dependencies: [Target.Dependency], resources: [Resource], swiftSettings: [SwiftSetting],
    linkerSettings: [LinkerSetting]
) -> Target {
    mac
        ? .executableTarget(
            name: name, dependencies: dependencies, resources: resources, swiftSettings: swiftSettings,
            linkerSettings: linkerSettings
        )
        : .target(
            name: name, dependencies: dependencies, resources: resources, swiftSettings: swiftSettings,
            linkerSettings: linkerSettings
        )
}
