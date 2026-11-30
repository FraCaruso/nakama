// swift-tools-version:5.9
// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama

import PackageDescription

let package = Package(
    name: "Nakama",
    platforms: [.macOS(.v13)],
    targets: [
        .executableTarget(
            name: "Nakama",
            path: "Sources/Nakama"
        ),
        .testTarget(
            name: "NakamaTests",
            dependencies: ["Nakama"],
            path: "Tests/NakamaTests"
        ),
    ]
)
