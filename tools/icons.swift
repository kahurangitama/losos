// Draws the icons of the design system (os/nui/icons/*.svg, exported from the Figma file) for the phone.
// Usage: swift tools/icons.swift   (macOS, from the repository root), then tools/icons_to_bin.py
//  - app icons: 48 and 24 px tiles with a vertical gradient, corner radius 12 (6) and a white glyph of 26 (13) px,
//    into apps/*/icons/{48,24}.png and, for the OS's own tiles, os/shell/assets/icons/*.png (tools/icons_to_bin.py packs those);
//  - interface icons: 12, 16, 24 and 32 px opacity masks, 4 bits per pixel, high nibble first, into os/nui/src/icons.bin and icons.rs.
import AppKit

struct Tile { let out: String, glyph: String, top: UInt32, bottom: UInt32 }
let own = "os/shell/assets/icons/"
func app(_ n: String, _ g: String, _ t: UInt32, _ b: UInt32) -> Tile { Tile(out: "apps/\(n)/icons/", glyph: g, top: t, bottom: b) }
let tiles = [
    // from the Figma file, page "Дизайн-система", "Плитки застосунків"
    Tile(out: own + "messages_", glyph: "message", top: 0x38db86, bottom: 0x108a51),
    Tile(out: own + "contacts_", glyph: "person", top: 0x5179ff, bottom: 0x283cae),
    Tile(out: own + "phone_", glyph: "phone", top: 0x30c39e, bottom: 0x107561),
    Tile(out: own + "settings_", glyph: "settings", top: 0x9e5dff, bottom: 0x4924a6),
    Tile(out: own + "caviar_", glyph: "download", top: 0xff7a3c, bottom: 0xa82a1c),
    app("music", "note", 0xff51be, 0x8e28a6),
    app("radio", "radio", 0xff8a38, 0xae3820),
    app("calendar", "calendar", 0xff5969, 0xa62049),
    app("clock", "alarm", 0xffcb49, 0xbe7110),
    app("calculator", "calculator", 0x8e9ab6, 0x495169),
    app("recorder", "mic", 0xff3c30, 0x8e1420),
    app("files", "folder", 0x00b6e7, 0x105d9e),
    app("nes", "games", 0x59d359, 0x207930),
    // apps the design has no tile for: same recipe, own colours; the glyphs camera, book, cube and handheld are ours
    app("camera", "camera", 0xff7d61, 0xa63041),
    app("gallery", "image", 0x00c7b6, 0x106d75),
    app("video", "play", 0xc75dff, 0x6120a6),
    app("books", "book", 0xd79a5d, 0x7d4920),
    app("gb", "handheld", 0x8ec749, 0x417d20),
    app("racer", "flag", 0xff9e28, 0xb64510),
    app("keys", "keypad", 0x7186a6, 0x344561),
    app("demo3d", "cube", 0x38b6ff, 0x1c5dae),
]

func context(_ side: Int) -> CGContext {
    CGContext(data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: side * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
              bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
}
func alpha(_ c: CGContext, _ side: Int) -> [Int] {
    let p = c.data!.assumingMemoryBound(to: UInt8.self)
    return (0..<side * side).map { Int(p[$0 * 4 + 3]) }
}
func attr(_ e: String, _ n: String) -> String? {
    guard let r = e.range(of: " \(n)=\"") else { return nil }
    return String(e[r.upperBound...].prefix { $0 != "\"" })
}
/// The path data the export uses: absolute M L H V C Z only.
func path(_ d: String) -> CGPath {
    let p = CGMutablePath(), s = Scanner(string: d)
    s.charactersToBeSkipped = CharacterSet(charactersIn: " ,\n")
    var op: Character = "M"
    func n() -> CGFloat { CGFloat(s.scanDouble()!) }
    while !s.isAtEnd {
        let at = s.currentIndex
        if let c = s.scanCharacter() { if c.isLetter { op = c } else { s.currentIndex = at } }
        switch op {
        case "M": p.move(to: CGPoint(x: n(), y: n()))
        case "L": p.addLine(to: CGPoint(x: n(), y: n()))
        case "H": p.addLine(to: CGPoint(x: n(), y: p.currentPoint.y))
        case "V": p.addLine(to: CGPoint(x: p.currentPoint.x, y: n()))
        case "C":
            let a = CGPoint(x: n(), y: n()), b = CGPoint(x: n(), y: n())
            p.addCurve(to: CGPoint(x: n(), y: n()), control1: a, control2: b)
        case "Z": p.closeSubpath()
        default: fatalError("path command \(op)")
        }
    }
    return p
}
let offsets: [String: CGPoint] = {
    var o = [String: CGPoint]()
    for l in try! String(contentsOfFile: "os/nui/icons/offsets.txt", encoding: .utf8).split(separator: "\n") where !l.hasPrefix("#") {
        let f = l.split(separator: " ")
        o[String(f[0])] = CGPoint(x: Double(f[1])!, y: Double(f[2])!)
    }
    return o
}()
/// What of a glyph is drawn: all of it as exported, its outline filled as well, or all but its first shape.
enum Part { case all, solid, top }
/// Coverage of the glyph drawn `size` px high in the middle of a `side` px square.
func glyph(_ name: String, _ side: Int, _ size: CGFloat, _ left: CGFloat? = nil, _ part: Part = .all) -> [Int] {
    let c = context(side), k = size / 16, o = (CGFloat(side) - size) / 2, at = offsets[name] ?? .zero
    c.translateBy(x: 0, y: CGFloat(side))
    c.scaleBy(x: 1, y: -1)
    c.translateBy(x: left ?? o, y: o)
    c.scaleBy(x: k, y: k)
    if name == "language" {
        // the export has the two letters as text: PT Sans Caption 9 px, centred, first baseline
        let t = NSAttributedString(string: "Aa", attributes: [.font: NSFont(name: "PTSans-Caption", size: 9)!])
        let l = CTLineCreateWithAttributedString(t), w = CTLineGetTypographicBounds(l, nil, nil, nil)
        c.textMatrix = CGAffineTransform(scaleX: 1, y: -1)
        c.textPosition = CGPoint(x: 8 - w / 2, y: 11.86)
        CTLineDraw(l, c)
    }
    c.translateBy(x: at.x, y: at.y)
    for (i, e) in try! String(contentsOfFile: "os/nui/icons/\(name).svg", encoding: .utf8).components(separatedBy: "<path").dropFirst().enumerated() {
        if i == 0 && part == .top { continue }
        let e = " " + e.prefix { $0 != ">" }
        if i == 0 && part == .solid {
            c.addPath(path(attr(e, "d")!))
            c.fillPath()
        }
        c.addPath(path(attr(e, "d")!))
        if attr(e, "stroke") != nil {
            c.setLineWidth(CGFloat(Double(attr(e, "stroke-width") ?? "1")!))
            c.setLineCap(attr(e, "stroke-linecap") == "round" ? .round : .butt)
            c.setLineJoin(attr(e, "stroke-linejoin") == "round" ? .round : .miter)
            c.strokePath()
        } else {
            c.fillPath(using: attr(e, "fill-rule") == "evenodd" ? .evenOdd : .winding)
        }
    }
    return alpha(c, side)
}
func level(_ v: Double, _ max: Double) -> Int { Int((v * max / 255).rounded()) }

for t in tiles {
    for (side, radius, size) in [(48, 12.0, 26.0), (24, 6.0, 13.0)] {
        let c = context(side)
        c.addPath(CGPath(roundedRect: CGRect(x: 0, y: 0, width: side, height: side), cornerWidth: radius, cornerHeight: radius, transform: nil))
        c.fillPath()
        let shape = alpha(c, side), ink = glyph(t.glyph, side, size)
        var px = [UInt8]()
        for y in 0..<side {
            for x in 0..<side {
                let f = (Double(y) + 0.5) / Double(side), a = Double(ink[y * side + x]) / 255
                func ch(_ s: UInt32) -> Double {
                    let p = Double(t.top >> s & 255), q = Double(t.bottom >> s & 255)
                    return (p + (q - p) * f) * (1 - a) + 255 * a
                }
                // the nearest colour the 16-bit screen has
                let (r, g, b) = (level(ch(16), 31), level(ch(8), 63), level(ch(0), 31))
                px += [UInt8(r << 3 | r >> 2), UInt8(g << 2 | g >> 4), UInt8(b << 3 | b >> 2), UInt8(shape[y * side + x])]
            }
        }
        let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: side, pixelsHigh: side, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true,
                                   isPlanar: false, colorSpaceName: .deviceRGB, bitmapFormat: .alphaNonpremultiplied, bytesPerRow: side * 4, bitsPerPixel: 32)!
        for i in 0..<px.count { rep.bitmapData![i] = px[i] }
        try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: t.out + "\(side).png"))
    }
}

var bin = Data(), rs = "// Generated by tools/icons.swift from os/nui/icons/*.svg. Do not edit.\nuse crate::icon::{icon, Icon};\n\n"
let names = try! FileManager.default.contentsOfDirectory(atPath: "os/nui/icons").filter { $0.hasSuffix(".svg") }.map { String($0.dropLast(4)) }.sorted()
for n in names {
    let id = n.reduce("") { $0 + ($1 == "-" ? "_" : $1.isUppercase ? "_\($1)" : $1.uppercased()) }
    // the arrows of the rows have odd sizes: one pixel more of canvas, the arrow at its left and half a pixel down
    let small = n.hasPrefix("chev") ? [8, 9] : n.hasPrefix("tri") ? [7] : ["phone", "volume", "brightness", "transfer", "bluetooth", "clock", "language", "shield", "info", "person", "calendar", "alarm", "radio", "note", "message"].contains(n) ? [13] : []
    let sides: [(Int, CGFloat)] = n == "signal" ? [(12, 11), (14, 13), (16, 16), (24, 24)]
        : n.hasPrefix("battery") && n != "battery" ? [(16, 16), (24, 24)] : (small + [10, 12, 14, 16, 24, 32]).map { ($0 + $0 % 2, CGFloat($0)) }
    for (side, size) in sides {
        let odd = small.contains(Int(size)) && side != Int(size)
        rs += "pub static \(id)_\(odd || (n == "signal" && side == 14) ? Int(size) : side): Icon = icon!(\(side), \(bin.count));\n"
        let a = glyph(n, side, size, odd ? 0 : nil).map { UInt8(($0 * 15 + 127) / 255) }
        for i in stride(from: 0, to: a.count, by: 2) { bin.append(a[i] << 4 | a[i + 1]) }
    }
}
// the icons in two colours: a ground and what lies on it; and the outlines that are filled on the tiles of the settings
for (n, part, size) in [("image", Part.solid, 14), ("language", .solid, 14), ("sun", .top, 14), ("bell", .top, 14), ("lock", .top, 14), ("edit", .solid, 14),
                        ("language", .solid, 13), ("clock", .solid, 13), ("shield", .solid, 13), ("brightness", .solid, 13)] {
    rs += "pub static \(n.uppercased())_\(part == .solid ? "SOLID" : "TOP")_\(size): Icon = icon!(14, \(bin.count));\n"
    let a = glyph(n, 14, CGFloat(size), size == 13 ? 0 : nil, part).map { UInt8(($0 * 15 + 127) / 255) }
    for i in stride(from: 0, to: a.count, by: 2) { bin.append(a[i] << 4 | a[i + 1]) }
}
try! bin.write(to: URL(fileURLWithPath: "os/nui/src/icons.bin"))
try! rs.write(toFile: "os/nui/src/icons.rs", atomically: true, encoding: .utf8)
