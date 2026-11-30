// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama

import AppKit
import SwiftUI

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        EngineController.shared.start()
    }

    func applicationWillTerminate(_ notification: Notification) {
        EngineController.shared.shutdown()
    }
}

@main
struct NakamaApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @StateObject private var engine = EngineController.shared

    var body: some Scene {
        MenuBarExtra {
            MenuContent()
                .environmentObject(engine)
        } label: {
            Image(systemName: engine.bondingOn ? "point.3.filled.connected.trianglepath.dotted" : "point.3.connected.trianglepath.dotted")
                .accessibilityLabel("nakama")
        }

        Window("nakama", id: "dashboard") {
            DashboardView()
                .environmentObject(engine)
                .frame(minWidth: 860, minHeight: 640)
        }
        .defaultSize(width: 1040, height: 760)

        Window("Informazioni su nakama", id: "about") {
            AboutView()
                .environmentObject(engine)
        }
        .windowResizability(.contentSize)
    }
}

/// Voci del menu nella barra in alto.
struct MenuContent: View {
    @EnvironmentObject var engine: EngineController
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        if let s = engine.status {
            Text("↓ \(Format.mbps(s.downMbps)) Mbps   ↑ \(Format.mbps(s.upMbps)) Mbps")
            Text("\(s.linesInUse) di \(s.lines.count) linee in uso")
        } else {
            Text(engine.engineProblem ?? "Avvio del motore…")
        }
        Divider()
        Toggle("Bonding attivo", isOn: Binding(
            get: { engine.bondingOn },
            set: { engine.setBonding($0) }
        ))
        .disabled(engine.applyingProxy)
        Button("Apri pannello…") {
            open("dashboard")
        }
        .keyboardShortcut("d")
        Divider()
        Button("Informazioni su nakama") {
            open("about")
        }
        Button("Esci") {
            NSApp.terminate(nil)
        }
        .keyboardShortcut("q")
    }

    private func open(_ id: String) {
        NSApp.activate(ignoringOtherApps: true)
        openWindow(id: id)
    }
}

struct AboutView: View {
    @EnvironmentObject var engine: EngineController

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 12) {
                Image(systemName: "point.3.filled.connected.trianglepath.dotted")
                    .font(.system(size: 34))
                    .foregroundStyle(.tint)
                VStack(alignment: .leading) {
                    Text("nakama").font(.title2.bold())
                    Text("Versione \(engine.appVersion) · motore \(engine.status?.version ?? "—")")
                        .foregroundStyle(.secondary)
                }
            }
            Text("Unisce le tue connessioni per andare più veloce ovunque.")
            Text("© 2026 Francesco Caruso. Gratis per uso non commerciale (PolyForm Noncommercial 1.0.0). Ogni uso commerciale richiede una licenza scritta.")
                .font(.callout)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            Link("github.com/FraCaruso/nakama", destination: URL(string: "https://github.com/FraCaruso/nakama")!)
            Text(nakamaOriginMark)
                .font(.caption.monospaced())
                .foregroundStyle(.tertiary)
                .textSelection(.enabled)
        }
        .padding(20)
        .frame(width: 420)
    }
}
