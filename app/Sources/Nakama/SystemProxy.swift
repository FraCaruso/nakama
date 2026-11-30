// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama
//
// Attiva/disattiva il "bonding" impostando la configurazione automatica del proxy (PAC)
// su tutti i servizi di rete del Mac. Il PAC ha il ripiego DIRECT: se il motore non gira,
// la rete continua a funzionare normalmente.

import Foundation

enum SystemProxy {
    static let pacURL = "http://127.0.0.1:1081/proxy.pac"

    /// Esegue un comando e ne restituisce codice di uscita e output.
    @discardableResult
    static func run(_ path: String, _ args: [String]) -> (status: Int32, output: String) {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: path)
        p.arguments = args
        let pipe = Pipe()
        p.standardOutput = pipe
        p.standardError = pipe
        do {
            try p.run()
        } catch {
            return (-1, error.localizedDescription)
        }
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        p.waitUntilExit()
        return (p.terminationStatus, String(decoding: data, as: UTF8.self))
    }

    /// Servizi di rete attivi (es. "Wi-Fi", "iPhone USB", "USB 10/100/1000 LAN").
    static func networkServices() -> [String] {
        parseServices(run("/usr/sbin/networksetup", ["-listallnetworkservices"]).output)
    }

    static func parseServices(_ text: String) -> [String] {
        text.split(separator: "\n")
            .map { String($0).trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty && !$0.hasPrefix("*") && !$0.hasPrefix("An asterisk") }
    }

    /// Vero se il PAC di nakama è già impostato nel sistema.
    static func isEnabled() -> Bool {
        isEnabled(scutilOutput: run("/usr/sbin/scutil", ["--proxy"]).output)
    }

    static func isEnabled(scutilOutput text: String) -> Bool {
        let flat = text.replacingOccurrences(of: " ", with: "")
        return flat.contains("ProxyAutoConfigEnable:1") && flat.contains("ProxyAutoConfigURLString:\(pacURL)")
    }

    /// Racchiude un argomento tra apici singoli per la shell.
    static func shellQuote(_ s: String) -> String {
        "'" + s.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }

    /// Testo da inserire in una stringa AppleScript.
    static func appleScriptEscape(_ s: String) -> String {
        s.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"")
    }

    static func script(enable: Bool, services: [String]) -> String {
        let ns = "/usr/sbin/networksetup"
        return services.map { svc in
            let q = shellQuote(svc)
            if enable {
                return "\(ns) -setautoproxyurl \(q) \(shellQuote(pacURL)) && \(ns) -setautoproxystate \(q) on"
            } else {
                return "\(ns) -setautoproxystate \(q) off"
            }
        }.joined(separator: "; ")
    }

    /// Applica la modifica chiedendo la password di amministratore (una richiesta per volta).
    /// Restituisce nil se è andato tutto bene, altrimenti il messaggio d'errore.
    @MainActor
    static func set(enabled: Bool) -> String? {
        let services = networkServices()
        guard !services.isEmpty else { return "Nessun servizio di rete trovato." }
        let shell = script(enable: enabled, services: services)
        let source = "do shell script \"\(appleScriptEscape(shell))\" with administrator privileges"
        var error: NSDictionary?
        NSAppleScript(source: source)?.executeAndReturnError(&error)
        if let error {
            if (error[NSAppleScript.errorNumber] as? Int) == -128 {
                return "Operazione annullata."
            }
            return (error[NSAppleScript.errorMessage] as? String) ?? "Impossibile modificare le impostazioni di rete."
        }
        return nil
    }
}
