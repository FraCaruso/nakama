// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama
//
// Avvia il motore (binario `nakama-engine` dentro l'app), legge lo stato ogni secondo e
// inoltra i comandi dell'interfaccia.

import Foundation
import SwiftUI

@MainActor
final class EngineController: ObservableObject {
    static let shared = EngineController()

    @Published private(set) var status: EngineStatus?
    @Published private(set) var engineProblem: String?
    @Published private(set) var bondingOn = false
    @Published private(set) var applyingProxy = false
    @Published var lastError: String?
    @Published private(set) var speedRunning = false
    @Published private(set) var speedResult: SpeedTest.Result?

    private let base = URL(string: "http://127.0.0.1:1081")!
    private let session: URLSession
    private var process: Process?
    private var pollTask: Task<Void, Never>?
    private var restarts = 0
    private var stopping = false

    var appVersion: String {
        let info = Bundle.main.infoDictionary
        return (info?["NakamaFullVersion"] as? String)
            ?? (info?["CFBundleShortVersionString"] as? String)
            ?? "dev"
    }

    private init() {
        let cfg = URLSessionConfiguration.ephemeral
        // Le chiamate al motore non devono mai passare da un proxy.
        cfg.connectionProxyDictionary = [:]
        cfg.timeoutIntervalForRequest = 2
        session = URLSession(configuration: cfg)
    }

    // MARK: - Ciclo di vita

    func start() {
        bondingOn = SystemProxy.isEnabled()
        launchEngine()
        guard pollTask == nil else { return }
        pollTask = Task { [weak self] in
            while !Task.isCancelled {
                await self?.refresh()
                try? await Task.sleep(nanoseconds: 1_000_000_000)
            }
        }
    }

    /// Chiusura dell'app: disattiva il bonding (se attivo) e ferma il motore.
    func shutdown() {
        stopping = true
        pollTask?.cancel()
        if bondingOn {
            _ = SystemProxy.set(enabled: false)
        }
        process?.terminate()
    }

    private func engineURL() -> URL? {
        if let env = ProcessInfo.processInfo.environment["NAKAMA_ENGINE"] {
            return URL(fileURLWithPath: env)
        }
        return Bundle.main.url(forResource: "nakama-engine", withExtension: nil)
    }

    private func launchEngine() {
        guard process == nil, let url = engineURL() else {
            if engineURL() == nil {
                engineProblem = "Motore non trovato nell'app. Reinstalla nakama."
            }
            return
        }
        let p = Process()
        p.executableURL = url
        p.arguments = ["run"]
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        p.terminationHandler = { _ in
            Task { @MainActor in
                EngineController.shared.engineDidExit()
            }
        }
        do {
            try p.run()
            process = p
        } catch {
            engineProblem = "Impossibile avviare il motore: \(error.localizedDescription)"
        }
    }

    private func engineDidExit() {
        process = nil
        guard !stopping else { return }
        // Se un altro motore è già in ascolto sulle porte lo usiamo; altrimenti riproviamo.
        restarts += 1
        if restarts <= 5 {
            Task { [weak self] in
                try? await Task.sleep(nanoseconds: 2_000_000_000)
                self?.launchEngine()
            }
        } else if status == nil {
            engineProblem = "Il motore si è fermato più volte. Le porte 1080/1081 potrebbero essere occupate."
        }
    }

    // MARK: - Stato

    func refresh() async {
        do {
            let (data, resp) = try await session.data(from: base.appendingPathComponent("status"))
            guard (resp as? HTTPURLResponse)?.statusCode == 200 else { return }
            let s = try EngineStatus.decode(data)
            if s != status { status = s }
            engineProblem = nil
            restarts = 0
        } catch {
            if process == nil && status == nil && engineProblem == nil {
                engineProblem = "Motore non raggiungibile."
            }
        }
    }

    private func post(_ path: String) async {
        var req = URLRequest(url: base.appendingPathComponent(path))
        req.httpMethod = "POST"
        req.setValue("1", forHTTPHeaderField: "X-Nakama")
        _ = try? await session.data(for: req)
        await refresh()
    }

    // MARK: - Comandi

    func setBonding(_ on: Bool) {
        guard !applyingProxy, on != bondingOn else { return }
        applyingProxy = true
        // La richiesta della password blocca l'interfaccia: la rimandiamo al prossimo giro.
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            let err = SystemProxy.set(enabled: on)
            self.applyingProxy = false
            if let err {
                self.lastError = err
            } else {
                self.bondingOn = SystemProxy.isEnabled()
            }
        }
    }

    func setLine(_ name: String, enabled: Bool) {
        Task { await post("lines/\(name)/\(enabled ? "enable" : "disable")") }
    }

    func setMode(_ mode: String) {
        Task { await post("mode/\(mode)") }
    }

    func runSpeedTest() {
        guard !speedRunning else { return }
        speedRunning = true
        let previousMode = status?.mode ?? "sticky"
        Task {
            // Durante il test ogni connessione può usare una linea diversa.
            await post("mode/spread")
            let result = await SpeedTest().run()
            await post("mode/\(previousMode)")
            speedResult = result
            speedRunning = false
        }
    }
}
