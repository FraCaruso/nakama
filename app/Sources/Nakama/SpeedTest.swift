// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama
//
// Speed test: scarica in parallelo da speed.cloudflare.com passando dal proxy di nakama,
// così il traffico si distribuisce sulle linee e i grafici mostrano il contributo di ognuna.

import Foundation

final class SpeedTest: NSObject, URLSessionDataDelegate {
    struct Result: Equatable {
        let mbps: Double
        let megabytes: Double
        let seconds: Double
        let date: Date
    }

    private let lock = NSLock()
    private var bytes: Int64 = 0

    private func add(_ n: Int) {
        lock.lock()
        bytes += Int64(n)
        lock.unlock()
    }

    private func total() -> Int64 {
        lock.lock()
        defer { lock.unlock() }
        return bytes
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        add(data.count)
    }

    /// Esegue il test per `duration` secondi con `streams` download paralleli.
    func run(proxyPort: Int = 1080, duration: TimeInterval = 10, streams: Int = 8) async -> Result {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.connectionProxyDictionary = [
            kCFNetworkProxiesHTTPSEnable as String: 1,
            kCFNetworkProxiesHTTPSProxy as String: "127.0.0.1",
            kCFNetworkProxiesHTTPSPort as String: proxyPort,
        ]
        cfg.requestCachePolicy = .reloadIgnoringLocalAndRemoteCacheData
        let start = Date()
        var sessions: [URLSession] = []
        for i in 0..<streams {
            // Una sessione per download: con HTTP/2 una sessione unica userebbe una sola
            // connessione (quindi una sola linea).
            let session = URLSession(configuration: cfg, delegate: self, delegateQueue: nil)
            sessions.append(session)
            var comps = URLComponents(string: "https://speed.cloudflare.com/__down")!
            comps.queryItems = [
                URLQueryItem(name: "bytes", value: "200000000"),
                URLQueryItem(name: "n", value: "\(i)-\(UUID().uuidString.prefix(8))"),
            ]
            session.dataTask(with: comps.url!).resume()
        }
        try? await Task.sleep(nanoseconds: UInt64(duration * 1_000_000_000))
        let elapsed = Date().timeIntervalSince(start)
        let got = total()
        sessions.forEach { $0.invalidateAndCancel() }
        let mbps = elapsed > 0 ? Double(got) * 8 / 1_000_000 / elapsed : 0
        return Result(mbps: mbps, megabytes: Double(got) / 1_000_000, seconds: elapsed, date: Date())
    }
}
