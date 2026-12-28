// Draws the icons of the design system (os/nui/icons/*.svg, exported from the Figma file) for the phone.
// Usage: swift tools/icons.swift   (macOS, from the repository root), then tools/icons_to_bin.py
//  - app icons: 48 and 24 px tiles with a vertical gradient, corner radius 12 (6) and a white glyph of 26 (13) px,
//    into apps/*/icons/{48,24}.png and, for the OS's own tiles, os/shell/assets/icons/*.png (tools/icons_to_bin.py packs those);
//  - interface icons: outlines, which the phone draws at any size, into os/nui/src/icons.bin and icons.rs.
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
    // extensions
    Tile(out: "ext/lang-uk/icons/", glyph: "language", top: 0x00b6e7, bottom: 0x105d9e),
    Tile(out: "ext/input-uk/icons/", glyph: "keypad", top: 0x5179ff, bottom: 0x283cae),
    Tile(out: "ext/input-en/icons/", glyph: "keypad", top: 0x30c39e, bottom: 0x107561),
    Tile(out: "ext/wallpapers/icons/", glyph: "image", top: 0xff51be, bottom: 0x8e28a6),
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

/// The glyph as one outline without overlaps, to be filled, in the 16 px cell: lines become the shapes a pen of their width leaves.
func outline(_ name: String, _ part: Part = .all) -> CGPath {
    var all: CGPath = CGMutablePath()
    if name == "language" {
        let f = NSFont(name: "PTSans-Caption", size: 9)! as CTFont, l = CTLineCreateWithAttributedString(NSAttributedString(string: "Aa", attributes: [.font: f]))
        var x = 8 - CTLineGetTypographicBounds(l, nil, nil, nil) / 2
        for u in Array("Aa".utf16) {
            var u = u, g = CGGlyph(0), size = CGSize()
            CTFontGetGlyphsForCharacters(f, &u, &g, 1)
            CTFontGetAdvancesForGlyphs(f, .horizontal, &g, &size, 1)
            var t = CGAffineTransform(a: 1, b: 0, c: 0, d: -1, tx: x, ty: 11.86)
            all = all.union(CTFontCreatePathForGlyph(f, g, &t)!)
            x += size.width
        }
    }
    let at = offsets[name] ?? .zero
    var move = CGAffineTransform(translationX: at.x, y: at.y)
    for (i, e) in try! String(contentsOfFile: "os/nui/icons/\(name).svg", encoding: .utf8).components(separatedBy: "<path").dropFirst().enumerated() {
        if i == 0 && part == .top { continue }
        let e = " " + e.prefix { $0 != ">" }, p = path(attr(e, "d")!).copy(using: &move)!
        if i == 0 && part == .solid { all = all.union(p) }
        if attr(e, "stroke") != nil {
            all = all.union(p.copy(strokingWithWidth: CGFloat(Double(attr(e, "stroke-width") ?? "1")!), lineCap: attr(e, "stroke-linecap") == "round" ? .round : .butt,
                                   lineJoin: attr(e, "stroke-linejoin") == "round" ? .round : .miter, miterLimit: 10))
        } else {
            all = all.union(p.normalized(using: attr(e, "fill-rule") == "evenodd" ? .evenOdd : .winding))
        }
    }
    return all
}
/// The form the phone reads (os/nui/src/svf.rs, `icon`): one byte a coordinate, 13 to a pixel of the cell, which begins at 26.
/// 1 x y: begin, 2 x y: line, 3 cx cy x y: curve; every shape is closed; 0: end.
func packed(_ name: String, _ p: CGPath) -> [UInt8] {
    var off: CGFloat = 0
    defer { if off > 0.05 { print("\(name): cut by \(off) px of the cell") } }
    var out = [UInt8](), cur = CGPoint.zero, last: [UInt8] = []
    func b(_ q: CGPoint) -> [UInt8] { [q.x, q.y].map { v in
        let u = Int(((v + 2) * 13).rounded())
        if !(0...255).contains(u) { off = max(off, abs(v < 0 ? v + 2 : v - 17.6)) }
        return UInt8(clamping: u)
    } }
    func line(_ q: CGPoint) { if b(q) != last { out += [2] + b(q); last = b(q) } }
    func curve(_ a: CGPoint, _ c: CGPoint, _ q: CGPoint) {
        // flatter than half a step: a line will do
        let bend = hypot(a.x - 2 * c.x + q.x, a.y - 2 * c.y + q.y) / 4
        if bend < 0.03 { return line(q) }
        if b(q) != last || b(c) != last { out += [3] + b(c) + b(q); last = b(q) }
    }
    p.applyWithBlock { e in
        let q = e.pointee.points
        switch e.pointee.type {
        case .moveToPoint: out += [1] + b(q[0]); cur = q[0]; last = b(q[0])
        case .addLineToPoint: line(q[0]); cur = q[0]
        case .addQuadCurveToPoint: curve(cur, q[0], q[1]); cur = q[1]
        case .addCurveToPoint:
            // a cubic as quadratics: as many as keep it within 0.03 px of the cell
            let (a, c, d, z) = (cur, q[0], q[1], q[2])
            let off = hypot(z.x - 3 * d.x + 3 * c.x - a.x, z.y - 3 * d.y + 3 * c.y - a.y) * 0.0481
            let n = max(1, Int(pow(off / 0.03, 1.0 / 3).rounded(.up)))
            func at(_ t: CGFloat) -> CGPoint {
                let u = 1 - t, k = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t]
                return CGPoint(x: k[0] * a.x + k[1] * c.x + k[2] * d.x + k[3] * z.x, y: k[0] * a.y + k[1] * c.y + k[2] * d.y + k[3] * z.y)
            }
            func slope(_ t: CGFloat) -> CGPoint {
                let u = 1 - t, k = [3 * u * u, 6 * u * t, 3 * t * t]
                return CGPoint(x: k[0] * (c.x - a.x) + k[1] * (d.x - c.x) + k[2] * (z.x - d.x), y: k[0] * (c.y - a.y) + k[1] * (d.y - c.y) + k[2] * (z.y - d.y))
            }
            for i in 0..<n {
                let (t0, t1) = (CGFloat(i) / CGFloat(n), CGFloat(i + 1) / CGFloat(n)), h = (t1 - t0) / 4
                let (p0, p1, s0, s1) = (at(t0), at(t1), slope(t0), slope(t1))
                // the mean of the two control points a quadratic through the ends would have
                curve(p0, CGPoint(x: (p0.x + p1.x) / 2 + (s0.x - s1.x) * h, y: (p0.y + p1.y) / 2 + (s0.y - s1.y) * h), p1)
            }
            cur = z
        default: break
        }
    }
    return out + [0]
}

var bin = Data(), shapes = "", rs = ""
func shape(_ id: String, _ name: String, _ part: Part = .all) {
    let d = packed(id, outline(name, part))
    shapes += "static \(id): [u8; \(d.count)] = cut(\(bin.count));\n"
    bin.append(contentsOf: d)
}
func icon(_ id: String, _ shape: String, _ side: Int, _ size: Int, _ odd: Bool) {
    rs += "pub static \(id): Icon = Icon { side: \(side), size: \(size), odd: \(odd), shape: &\(shape) };\n"
}
let names = try! FileManager.default.contentsOfDirectory(atPath: "os/nui/icons").filter { $0.hasSuffix(".svg") }.map { String($0.dropLast(4)) }.sorted()
for n in names {
    let id = n.reduce("") { $0 + ($1 == "-" ? "_" : $1.isUppercase ? "_\($1)" : $1.uppercased()) }
    shape(id, n)
    // the arrows of the rows have odd sizes: one pixel more of canvas, the arrow at its left and half a pixel down
    let small = n.hasPrefix("chev") ? [8, 9] : n.hasPrefix("tri") ? [7] : ["phone", "volume", "brightness", "transfer", "bluetooth", "clock", "language", "shield", "info", "person", "calendar", "alarm", "radio", "note", "message"].contains(n) ? [13] : []
    let sides: [(Int, Int)] = n == "signal" ? [(12, 11), (14, 13), (16, 16), (24, 24)]
        : n.hasPrefix("battery") && n != "battery" ? [(16, 16), (24, 24)] : (small + [10, 12, 14, 16, 24, 32]).map { ($0 + $0 % 2, $0) }
    for (side, size) in sides {
        let odd = small.contains(size) && side != size
        icon("\(id)_\(odd || (n == "signal" && side == 14) ? size : side)", id, side, size, odd)
    }
}
// the icons in two colours: a ground and what lies on it; and the outlines that are filled on the tiles of the settings
var done = Set<String>()
for (n, part, size) in [("image", Part.solid, 14), ("language", .solid, 14), ("sun", .top, 14), ("bell", .top, 14), ("lock", .top, 14), ("edit", .solid, 14),
                        ("language", .solid, 13), ("clock", .solid, 13), ("shield", .solid, 13), ("brightness", .solid, 13)] {
    let id = "\(n.uppercased())_\(part == .solid ? "SOLID" : "TOP")"
    if done.insert(id).inserted { shape(id, n, part) }
    icon("\(id)_\(size)", id, 14, size, size == 13)
}
try! bin.write(to: URL(fileURLWithPath: "os/nui/src/icons.bin"))
try! ("// Generated by tools/icons.swift from os/nui/icons/*.svg. Do not edit.\nuse crate::icon::{cut, Icon};\n\n" + shapes + "\n" + rs)
    .write(toFile: "os/nui/src/icons.rs", atomically: true, encoding: .utf8)
print("\(bin.count) bytes of outlines")
