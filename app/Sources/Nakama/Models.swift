// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama

import Foundation
import SwiftUI

/// Marker d'origine (vedi NOTICE): identifica il codice di nakama ovunque venga copiato.
let nakamaOriginMark = "nakama-origin:FraCaruso/nakama:b87f53873e1d"

/// Stato restituito dal motore su GET /status.
struct EngineStatus: Decodable, Equatable {
    let version: String
    let origin: String
    let proxy: String
    let mode: String
    let historyLen: Int
    let linesInUse: Int
    let downMbps: Double
    let upMbps: Double
    let lines: [LineStatus]

    static func decode(_ data: Data) throws -> EngineStatus {
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        return try d.decode(EngineStatus.self, from: data)
    }
}

struct LineStatus: Decodable, Identifiable, Equatable {
    let name: String
    let label: String
    let kind: String
    let ipv4: String?
    let ipv6: String?
    let enabled: Bool
    let up: Bool
    let latencyMs: Double?
    let lossPct: Double
    let downMbps: Double
    let upMbps: Double
    let capacityMbps: Double
    let active: Int
    let rxBytes: UInt64
    let txBytes: UInt64
    let historyDown: [Double]
    let historyUp: [Double]

    var id: String { name }

    /// Nome univoco per i grafici (due adattatori Ethernet avrebbero la stessa etichetta).
    var seriesName: String { "\(label) · \(name)" }

    var color: Color {
        switch kind {
        case "wifi": return Color(red: 0.36, green: 0.55, blue: 0.98)
        case "phone": return Color(red: 0.96, green: 0.65, blue: 0.29)
        case "ethernet": return Color(red: 0.35, green: 0.78, blue: 0.53)
        default: return Color(red: 0.70, green: 0.52, blue: 0.95)
        }
    }

    var symbol: String {
        switch kind {
        case "wifi": return "wifi"
        case "phone": return "iphone"
        case "ethernet": return "cable.connector"
        default: return "network"
        }
    }

    /// Stato sintetico per l'accessibilità e le etichette.
    var stateText: String {
        if !enabled { return "esclusa" }
        if !up { return "non raggiungibile" }
        return "attiva"
    }
}

enum Format {
    static func mbps(_ v: Double) -> String {
        if v >= 100 { return String(format: "%.0f", v) }
        if v >= 10 { return String(format: "%.1f", v) }
        return String(format: "%.2f", v)
    }

    static func ms(_ v: Double?) -> String {
        guard let v else { return "—" }
        return String(format: "%.0f ms", v)
    }

    static func pct(_ v: Double) -> String {
        String(format: "%.0f%%", v)
    }
}
