// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama

import XCTest
@testable import Nakama

final class NakamaTests: XCTestCase {
    func testDecodesEngineStatus() throws {
        let json = """
        {"version":"0.1.0","origin":"nakama-origin:FraCaruso/nakama:b87f53873e1d","proxy":"127.0.0.1:1080",
         "mode":"sticky","history_len":3,"lines_in_use":1,"down_mbps":12.5,"up_mbps":1,
         "lines":[{"name":"en0","label":"Wi-Fi","kind":"wifi","ipv4":"192.168.1.20","ipv6":null,
         "enabled":true,"up":true,"latency_ms":null,"loss_pct":0,"down_mbps":12.5,"up_mbps":1,
         "capacity_mbps":30,"active":4,"rx_bytes":1000,"tx_bytes":200,
         "history_down":[0,1,2],"history_up":[0,0,1]}]}
        """
        let s = try EngineStatus.decode(Data(json.utf8))
        XCTAssertEqual(s.lines.count, 1)
        XCTAssertEqual(s.lines[0].label, "Wi-Fi")
        XCTAssertNil(s.lines[0].latencyMs)
        XCTAssertEqual(s.lines[0].historyDown, [0, 1, 2])
        XCTAssertEqual(s.origin, nakamaOriginMark)
    }

    func testChartPointsAreAlignedToNow() {
        let json = """
        {"version":"x","origin":"x","proxy":"x","mode":"spread","history_len":2,"lines_in_use":1,
         "down_mbps":0,"up_mbps":0,"lines":[{"name":"en7","label":"iPhone (USB)","kind":"phone",
         "ipv4":null,"ipv6":"2001:db8::1","enabled":true,"up":false,"latency_ms":40,"loss_pct":50,
         "down_mbps":0,"up_mbps":0,"capacity_mbps":0,"active":0,"rx_bytes":0,"tx_bytes":0,
         "history_down":[5,6],"history_up":[1,2]}]}
        """
        let s = try! EngineStatus.decode(Data(json.utf8))
        let pts = chartPoints(s.lines, upload: false)
        XCTAssertEqual(pts.map(\.t), [-1, 0])
        XCTAssertEqual(pts.last?.value, 6)
        XCTAssertEqual(s.lines[0].stateText, "non raggiungibile")
    }

    func testParsesNetworkServices() {
        let text = """
        An asterisk (*) denotes that a network service is disabled.
        Wi-Fi
        iPhone USB
        *Thunderbolt Bridge
        USB 10/100/1000 LAN
        """
        XCTAssertEqual(SystemProxy.parseServices(text), ["Wi-Fi", "iPhone USB", "USB 10/100/1000 LAN"])
    }

    func testDetectsPacInScutil() {
        let on = """
        <dictionary> {
          ProxyAutoConfigEnable : 1
          ProxyAutoConfigURLString : http://127.0.0.1:1081/proxy.pac
        }
        """
        XCTAssertTrue(SystemProxy.isEnabled(scutilOutput: on))
        XCTAssertFalse(SystemProxy.isEnabled(scutilOutput: "<dictionary> {\n  HTTPEnable : 0\n}"))
    }

    func testShellQuotingIsSafe() {
        XCTAssertEqual(SystemProxy.shellQuote("Wi-Fi"), "'Wi-Fi'")
        XCTAssertEqual(SystemProxy.shellQuote("a'b; rm -rf /"), "'a'\\''b; rm -rf /'")
        let script = SystemProxy.script(enable: true, services: ["Wi-Fi"])
        XCTAssertTrue(script.contains("-setautoproxyurl 'Wi-Fi' 'http://127.0.0.1:1081/proxy.pac'"))
        XCTAssertTrue(SystemProxy.script(enable: false, services: ["Wi-Fi"]).contains("-setautoproxystate 'Wi-Fi' off"))
        XCTAssertEqual(SystemProxy.appleScriptEscape("a\"b\\c"), "a\\\"b\\\\c")
    }

    func testFormat() {
        XCTAssertEqual(Format.mbps(0.812), "0.81")
        XCTAssertEqual(Format.mbps(12.34), "12.3")
        XCTAssertEqual(Format.mbps(512.7), "513")
        XCTAssertEqual(Format.ms(nil), "—")
        XCTAssertEqual(Format.pct(10), "10%")
    }
}
