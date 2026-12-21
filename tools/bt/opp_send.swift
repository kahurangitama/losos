// Host-side OBEX Object Push client over RFCOMM, to test the phone's receiver.
// Usage: swiftc -o /tmp/opp_send tools/bt/opp_send.swift -framework IOBluetooth && /tmp/opp_send AA-BB-CC-DD-EE-FF file
import Foundation
import IOBluetooth

func log(_ s: String) { FileHandle.standardError.write((s + "\n").data(using: .utf8)!) }
final class Sink: NSObject, IOBluetoothRFCOMMChannelDelegate {
    var buf = [UInt8]()
    @objc func rfcommChannelData(_ c: IOBluetoothRFCOMMChannel!, data p: UnsafeMutableRawPointer!, length: Int) {
        log("rx \(length) bytes")
        buf += Array(UnsafeBufferPointer(start: p.assumingMemoryBound(to: UInt8.self), count: length))
    }
    @objc func rfcommChannelOpenComplete(_ c: IOBluetoothRFCOMMChannel!, status: IOReturn) { log("open complete \(status)") }
    @objc func rfcommChannelClosed(_ c: IOBluetoothRFCOMMChannel!) { log("closed") }
    @objc func rfcommChannelWriteComplete(_ c: IOBluetoothRFCOMMChannel!, refcon: UnsafeMutableRawPointer!, status: IOReturn) { log("write complete \(status)") }
    func wait(_ secs: Double) -> [UInt8]? {
        let end = Date().addingTimeInterval(secs)
        while Date() < end {
            RunLoop.current.run(until: Date().addingTimeInterval(0.05))
            if buf.count >= 3 {
                let n = Int(buf[1]) << 8 | Int(buf[2])
                if buf.count >= n { let r = Array(buf[..<n]); buf.removeFirst(n); return r }
            }
        }
        return nil
    }
}

let a = CommandLine.arguments
guard a.count == 3, let dev = IOBluetoothDevice(addressString: a[1]), let data = FileManager.default.contents(atPath: a[2]) else {
    log("usage: opp_send ADDRESS FILE"); exit(2)
}
var r = dev.openConnection()
log("connection: \(String(format: "0x%x", r))")
if r != kIOReturnSuccess { exit(1) }
dev.performSDPQuery(nil)
RunLoop.current.run(until: Date().addingTimeInterval(4))
var chan: UInt8 = 0
guard let rec = dev.getServiceRecord(for: IOBluetoothSDPUUID(uuid16: 0x1105)), rec.getRFCOMMChannelID(&chan) == kIOReturnSuccess else {
    log("no OBEX Object Push record"); exit(1)
}
log("SDP: channel \(chan)")
let sink = Sink()
var ch: IOBluetoothRFCOMMChannel? = nil
r = dev.openRFCOMMChannelSync(&ch, withChannelID: chan, delegate: sink)
log("rfcomm: \(String(format: "0x%x", r))")
if r != kIOReturnSuccess { exit(1) }
RunLoop.current.run(until: Date().addingTimeInterval(0.5)) // writes before "open complete" are lost
let mtu = Int(ch!.getMTU())
func send(_ p: [UInt8]) {
    var q = p
    q[1] = UInt8(p.count >> 8); q[2] = UInt8(p.count & 255)
    var off = 0
    while off < q.count {
        let n = min(mtu, q.count - off)
        var part = Array(q[off..<off + n])
        _ = ch!.writeSync(&part, length: UInt16(n))
        off += n
    }
}
send([0x80, 0, 0, 0x10, 0, 0x20, 0])
guard let c = sink.wait(5), c[0] == 0xa0 else { log("connect failed: \(sink.buf)"); exit(1) }
log("OBEX connected")
let name = Array((URL(fileURLWithPath: a[2]).lastPathComponent + "\0").utf16).flatMap { [UInt8($0 >> 8), UInt8($0 & 255)] }
var off = 0
// Leave room for the first packet's name and size headers.
let chunk = (Int(c[5]) << 8 | Int(c[6])) - 24 - name.count
var began = Date()
while true {
    var p: [UInt8] = [0x02, 0, 0]
    if off == 0 {
        p += [0x01, UInt8((name.count + 3) >> 8), UInt8((name.count + 3) & 255)] + name
        let n = UInt32(data.count)
        p += [0xc3, UInt8(n >> 24), UInt8(n >> 16 & 255), UInt8(n >> 8 & 255), UInt8(n & 255)]
    }
    let n = min(chunk, data.count - off)
    let last = off + n == data.count
    p += [last ? 0x49 : 0x48, UInt8((n + 3) >> 8), UInt8((n + 3) & 255)] + data[off..<off + n]
    if last { p[0] = 0x82 }
    send(p)
    // The phone may ask its user first: allow a long wait.
    guard let resp = sink.wait(40) else { log("no response to put"); exit(1) }
    log(String(format: "put response 0x%02x", resp[0]))
    if resp[0] != 0x90 && resp[0] != 0xa0 { exit(1) }
    if off == 0 { began = Date() }
    off += n
    if last { break }
}
send([0x81, 0, 0]); _ = sink.wait(2)
let secs = Date().timeIntervalSince(began)
log(String(format: "sent %d bytes, %.1f s, %.1f KB/s after the first answer", data.count, secs, Double(data.count - chunk) / 1024 / secs))
ch!.close(); dev.closeConnection()
