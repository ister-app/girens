// swift-tools-version: 6.0

import Foundation
import PackageDescription

// For the Mac the application is a program of its own; for the iPhone
// xtool makes one of the library. `build-macos.sh` sets this.
let mac = Context.environment["GIRENS_MACOS"] != nil

/// The version of the iOS SDK xtool builds with on Linux ("27.3"), from the
/// name of its folder; nothing where there is none, as on a Mac.
let iosSDK: String? = {
    let sdks = NSHomeDirectory()
        + "/.swiftpm/swift-sdks/darwin.artifactbundle/Developer/Platforms/iPhoneOS.platform/Developer/SDKs"
    let names = (try? FileManager.default.contentsOfDirectory(atPath: sdks)) ?? []
    return names
        .filter { $0.hasPrefix("iPhoneOS") && $0.hasSuffix(".sdk") }
        .map { String($0.dropFirst("iPhoneOS".count).dropLast(".sdk".count)) }
        .filter { !$0.isEmpty }
        .max { $0.compare($1, options: .numeric) == .orderedAscending }
}()

/// Off a Mac the linker writes the oldest iOS the app runs on as the SDK it
/// was built with, and iOS then shows the app as that version did: its bars
/// and buttons as they were. This names the SDK that was really used.
let builtWithSDK: [LinkerSetting] = iosSDK.map { sdk in
    [.unsafeFlags(
        ["-Xlinker", "-platform_version", "-Xlinker", "ios", "-Xlinker", "17.0", "-Xlinker", sdk],
        .when(platforms: [.iOS])
    )]
} ?? []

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
    dependencies: [
        // What the app says to the one on an Apple Watch (`ios/Watch`).
        .package(path: "WatchLink"),
    ],
    targets: [
        // The header of girens-bridge, which `build-core.sh` writes.
        .target(
            name: "girens_bridgeFFI"
        ),
        girens(
            name: "Girens",
            dependencies: [
                "girens_bridgeFFI",
                .product(name: "WatchLink", package: "WatchLink", condition: .when(platforms: [.iOS])),
            ],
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
            ] + builtWithSDK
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
