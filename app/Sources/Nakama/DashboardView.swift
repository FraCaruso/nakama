// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama

import Charts
import SwiftUI

/// Un punto di un grafico: valore di una linea `t` secondi fa.
struct ChartPoint: Identifiable {
    let line: String
    let t: Int
    let value: Double
    var id: String { "\(line)-\(t)" }
}

func chartPoints(_ lines: [LineStatus], upload: Bool) -> [ChartPoint] {
    lines.flatMap { l -> [ChartPoint] in
        let h = upload ? l.historyUp : l.historyDown
        let n = h.count
        return h.enumerated().map { i, v in ChartPoint(line: l.seriesName, t: i - n + 1, value: v) }
    }
}

struct DashboardView: View {
    @EnvironmentObject var engine: EngineController

    var body: some View {
        ScrollView {
            VStack(spacing: 14) {
                if let problem = engine.engineProblem, engine.status == nil {
                    ProblemBanner(text: problem)
                }
                HeaderCard()
                if let s = engine.status {
                    if s.lines.isEmpty {
                        ProblemBanner(text: "Nessuna linea trovata. Collega il Wi-Fi, l'iPhone via USB o un cavo Ethernet.")
                    } else {
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 260), spacing: 14)], spacing: 14) {
                            ForEach(s.lines) { LineCard(line: $0) }
                        }
                        HStack(alignment: .top, spacing: 14) {
                            ConnectionsTable(lines: s.lines)
                            SpeedTestCard()
                                .frame(width: 280)
                        }
                    }
                }
            }
            .padding(18)
        }
        .background(Color(nsColor: .windowBackgroundColor))
        .alert("nakama", isPresented: Binding(
            get: { engine.lastError != nil },
            set: { if !$0 { engine.lastError = nil } }
        )) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(engine.lastError ?? "")
        }
    }
}

struct Card<Content: View>: View {
    @ViewBuilder var content: Content
    var body: some View {
        content
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 12).fill(Color(nsColor: .controlBackgroundColor)))
            .overlay(RoundedRectangle(cornerRadius: 12).stroke(Color.primary.opacity(0.08)))
    }
}

struct ProblemBanner: View {
    let text: String
    var body: some View {
        Label(text, systemImage: "exclamationmark.triangle.fill")
            .foregroundStyle(.orange)
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 10).fill(Color.orange.opacity(0.12)))
    }
}

struct HeaderCard: View {
    @EnvironmentObject var engine: EngineController

    private var stateText: String {
        guard let s = engine.status else { return "Avvio del motore…" }
        let base = "\(s.linesInUse) di \(s.lines.count) linee in uso"
        return engine.bondingOn ? "Attivo · \(base)" : "Spento · \(base)"
    }

    var body: some View {
        Card {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .center, spacing: 14) {
                    Text("Bonding").font(.title2.weight(.semibold))
                    Toggle("Bonding", isOn: Binding(
                        get: { engine.bondingOn },
                        set: { engine.setBonding($0) }
                    ))
                    .toggleStyle(.switch)
                    .labelsHidden()
                    .disabled(engine.applyingProxy || engine.status == nil)
                    .help("Instrada il traffico del Mac attraverso nakama (chiede la password di amministratore)")
                    if engine.applyingProxy {
                        ProgressView().controlSize(.small)
                    }
                    Text(stateText)
                        .foregroundStyle(engine.bondingOn ? Color.green : Color.secondary)
                        .font(.callout.weight(.medium))
                    Spacer()
                    Picker("Modalità", selection: Binding(
                        get: { engine.status?.mode ?? "sticky" },
                        set: { engine.setMode($0) }
                    )) {
                        Text("Sicura").tag("sticky")
                        Text("Massima velocità").tag("spread")
                    }
                    .pickerStyle(.segmented)
                    .frame(width: 260)
                    .help("Sicura: lo stesso sito resta sulla stessa linea (login e banche funzionano). Massima velocità: ogni connessione sulla linea migliore.")
                    TotalView(arrow: "arrow.down", value: engine.status?.downMbps ?? 0, caption: "Download")
                    TotalView(arrow: "arrow.up", value: engine.status?.upMbps ?? 0, caption: "Upload")
                }
                if let lines = engine.status?.lines, !lines.isEmpty {
                    HStack(spacing: 18) {
                        StackedChart(title: "Download", lines: lines, upload: false)
                        StackedChart(title: "Upload", lines: lines, upload: true)
                    }
                    .frame(height: 130)
                }
            }
        }
    }
}

struct TotalView: View {
    let arrow: String
    let value: Double
    let caption: String
    var body: some View {
        VStack(alignment: .trailing, spacing: 0) {
            HStack(alignment: .firstTextBaseline, spacing: 4) {
                Image(systemName: arrow).font(.callout)
                Text(Format.mbps(value)).font(.title.weight(.semibold)).monospacedDigit()
                Text("Mbps").font(.caption).foregroundStyle(.secondary)
            }
            Text(caption).font(.caption).foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .combine)
    }
}

struct StackedChart: View {
    let title: String
    let lines: [LineStatus]
    let upload: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(title).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
            Chart(chartPoints(lines, upload: upload)) { p in
                AreaMark(
                    x: .value("Secondi", p.t),
                    y: .value("Mbps", p.value),
                    stacking: .standard
                )
                .foregroundStyle(by: .value("Linea", p.line))
                .interpolationMethod(.monotone)
            }
            .chartForegroundStyleScale(domain: lines.map(\.seriesName), range: lines.map(\.color))
            .chartXScale(domain: -119...0)
            .chartXAxis {
                AxisMarks(values: [-120, -90, -60, -30, 0]) { v in
                    AxisGridLine()
                    AxisValueLabel { Text("\(v.as(Int.self) ?? 0)s") }
                }
            }
            .chartLegend(position: .top, alignment: .trailing)
        }
    }
}

struct LineCard: View {
    @EnvironmentObject var engine: EngineController
    let line: LineStatus

    var body: some View {
        Card {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    RoundedRectangle(cornerRadius: 2).fill(line.color).frame(width: 4, height: 18)
                    Image(systemName: line.symbol)
                    Text(line.label).font(.headline)
                    Text(line.name).font(.caption).foregroundStyle(.secondary)
                    Spacer()
                    Circle()
                        .fill(line.enabled && line.up ? Color.green : (line.enabled ? Color.red : Color.gray))
                        .frame(width: 8, height: 8)
                        .accessibilityLabel(line.stateText)
                }
                MiniChart(title: "Download", value: line.downMbps, values: line.historyDown, color: line.color)
                MiniChart(title: "Upload", value: line.upMbps, values: line.historyUp, color: line.color)
                HStack {
                    Text("Latenza \(Format.ms(line.latencyMs))")
                    Text("·")
                    Text("Perdita \(Format.pct(line.lossPct))")
                    Spacer()
                    Text("\(line.active) conn.")
                }
                .font(.caption)
                .foregroundStyle(.secondary)
            }
        }
        .opacity(line.enabled ? 1 : 0.55)
    }
}

struct MiniChart: View {
    let title: String
    let value: Double
    let values: [Double]
    let color: Color

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(alignment: .firstTextBaseline, spacing: 4) {
                Text(title).font(.caption).foregroundStyle(.secondary)
                Text(Format.mbps(value)).font(.callout.weight(.semibold)).monospacedDigit()
                Text("Mbps").font(.caption2).foregroundStyle(.secondary)
            }
            Chart(Array(values.enumerated()), id: \.offset) { i, v in
                LineMark(x: .value("t", i), y: .value("Mbps", v))
                    .foregroundStyle(color)
                    .interpolationMethod(.monotone)
                AreaMark(x: .value("t", i), y: .value("Mbps", v))
                    .foregroundStyle(color.opacity(0.18))
                    .interpolationMethod(.monotone)
            }
            .chartXAxis(.hidden)
            .chartYAxis {
                AxisMarks(position: .leading, values: .automatic(desiredCount: 3))
            }
            .frame(height: 54)
        }
    }
}

struct ConnectionsTable: View {
    @EnvironmentObject var engine: EngineController
    let lines: [LineStatus]

    var body: some View {
        Card {
            VStack(alignment: .leading, spacing: 8) {
                Text("Connessioni").font(.headline)
                Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 8) {
                    GridRow {
                        Text("")
                        Text("Linea")
                        Text("Down Mbps").gridColumnAlignment(.trailing)
                        Text("Up Mbps").gridColumnAlignment(.trailing)
                        Text("Latenza").gridColumnAlignment(.trailing)
                        Text("Perdita").gridColumnAlignment(.trailing)
                    }
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    ForEach(lines) { l in
                        GridRow {
                            Toggle(l.label, isOn: Binding(
                                get: { l.enabled },
                                set: { engine.setLine(l.name, enabled: $0) }
                            ))
                            .labelsHidden()
                            .help("Includi o escludi questa linea")
                            HStack(spacing: 6) {
                                RoundedRectangle(cornerRadius: 2).fill(l.color).frame(width: 3, height: 14)
                                Image(systemName: l.symbol)
                                VStack(alignment: .leading, spacing: 0) {
                                    Text(l.label)
                                    Text(l.name).font(.caption2).foregroundStyle(.secondary)
                                }
                            }
                            Text(Format.mbps(l.downMbps)).monospacedDigit()
                            Text(Format.mbps(l.upMbps)).monospacedDigit()
                            Text(Format.ms(l.latencyMs)).monospacedDigit()
                            Text(Format.pct(l.lossPct))
                                .monospacedDigit()
                                .foregroundStyle(l.lossPct >= 20 ? Color.red : Color.primary)
                        }
                    }
                }
            }
        }
    }
}

struct SpeedTestCard: View {
    @EnvironmentObject var engine: EngineController

    var body: some View {
        Card {
            VStack(alignment: .leading, spacing: 10) {
                Text("Speed test").font(.headline)
                if let r = engine.speedResult {
                    HStack(alignment: .firstTextBaseline, spacing: 4) {
                        Text(Format.mbps(r.mbps)).font(.largeTitle.weight(.semibold)).monospacedDigit()
                        Text("Mbps").foregroundStyle(.secondary)
                    }
                    Text(String(format: "%.0f MB in %.0f s, tutte le linee insieme", r.megabytes, r.seconds))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                } else {
                    Text("Misura la velocità sommando tutte le linee attive.")
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
                Button {
                    engine.runSpeedTest()
                } label: {
                    HStack {
                        if engine.speedRunning { ProgressView().controlSize(.small) }
                        Text(engine.speedRunning ? "Test in corso…" : "Avvia speed test")
                    }
                    .frame(maxWidth: .infinity)
                }
                .controlSize(.large)
                .disabled(engine.speedRunning || engine.status == nil)
                Text("Circa 10 secondi, usa dati anche sulle linee mobili.")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
        }
    }
}
