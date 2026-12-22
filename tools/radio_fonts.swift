// Renders the fonts and icons of the radio app (macOS, CoreText) into apps/radio/fonts/*.bin.
// Usage: swift tools/radio_fonts.swift Montserrat-Light.ttf apps/radio/fonts
// Fonts: PT Serif Bold (comes with macOS) and Montserrat Light (github.com/JulietaUla/Montserrat), both OFL. The icons are drawn here.
// File: u16 count; per glyph u16 code, u16 advance (1/16 px), u8 w, u8 h, i8 x, i8 top (rows above the baseline), u32 offset of the
// pixels from the end of the table; pixels: 4 bit opacity, high nibble first, rows start on a byte. Little endian, sorted by code.
import CoreText
import Foundation

typealias Draw = (CGContext) -> Void
struct Glyph { var code: UInt16, adv: Int, w = 0, h = 0, x = 0, top = 0, px = [UInt8]() }

func render(_ code: UInt16, _ adv: Double, _ side: Int, _ origin: Int, _ draw: Draw) -> Glyph {
    var px = [UInt8](repeating: 0, count: side * side)
    let c = CGContext(data: &px, width: side, height: side, bitsPerComponent: 8, bytesPerRow: side, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: 0)!
    c.setFillColor(gray: 1, alpha: 1)
    c.setStrokeColor(gray: 1, alpha: 1)
    c.translateBy(x: CGFloat(origin), y: CGFloat(origin))
    draw(c)
    c.flush()
    var g = Glyph(code: code, adv: Int((adv * 16).rounded()))
    let v = { (x: Int, y: Int) -> UInt8 in UInt8((Int(px[y * side + x]) * 15 + 127) / 255) }
    let ys = (0..<side).filter { y in (0..<side).contains { v($0, y) > 0 } }
    let xs = (0..<side).filter { x in (0..<side).contains { v(x, $0) > 0 } }
    guard let x0 = xs.first, let x1 = xs.last, let y0 = ys.first, let y1 = ys.last else { return g }
    (g.w, g.h, g.x, g.top) = (x1 - x0 + 1, y1 - y0 + 1, x0 - origin, side - origin - y0)
    for y in y0...y1 {
        for x in stride(from: x0, through: x1, by: 2) { g.px.append(v(x, y) << 4 | (x < x1 ? v(x + 1, y) : 0)) }
    }
    return g
}

func write(_ glyphs: [Glyph], _ path: String) {
    var table = Data(), pixels = Data()
    func u16(_ v: Int) { table.append(UInt8(v & 255)); table.append(UInt8(v >> 8 & 255)) }
    u16(glyphs.count)
    for g in glyphs.sorted(by: { $0.code < $1.code }) {
        u16(Int(g.code)); u16(g.adv)
        table.append(contentsOf: [UInt8(g.w), UInt8(g.h), UInt8(bitPattern: Int8(g.x)), UInt8(bitPattern: Int8(g.top))])
        u16(pixels.count & 0xffff); u16(pixels.count >> 16)
        pixels.append(contentsOf: g.px)
    }
    try! (table + pixels).write(to: URL(fileURLWithPath: path))
}

func text(_ font: CTFont, _ chars: String) -> [Glyph] {
    Set(chars.utf16).map { u in
        var ch = u, g = CGGlyph(0), adv = CGSize.zero
        guard CTFontGetGlyphsForCharacters(font, &ch, &g, 1) else { fatalError("no glyph \(u)") }
        CTFontGetAdvancesForGlyphs(font, .horizontal, &g, &adv, 1)
        return render(u, adv.width, 96, 24) { c in
            if let p = CTFontCreatePathForGlyph(font, g, nil) { c.addPath(p); c.fillPath() }
        }
    }
}

func poly(_ c: CGContext, _ p: [(Double, Double)]) {
    c.move(to: CGPoint(x: p[0].0, y: p[0].1))
    for q in p.dropFirst() { c.addLine(to: CGPoint(x: q.0, y: q.1)) }
    c.closePath()
    c.fillPath()
}
func disc(_ c: CGContext, _ x: Double, _ y: Double, _ r: Double) { c.fillEllipse(in: CGRect(x: x - r, y: y - r, width: 2 * r, height: 2 * r)) }
func ring(_ c: CGContext, _ x: Double, _ y: Double, _ r: Double, _ w: Double) {
    c.setLineWidth(w)
    c.strokeEllipse(in: CGRect(x: x - r, y: y - r, width: 2 * r, height: 2 * r))
}
func rounded(_ c: CGContext, _ x: Double, _ y: Double, _ w: Double, _ h: Double, _ r: Double) {
    c.addPath(CGPath(roundedRect: CGRect(x: x, y: y, width: w, height: h), cornerWidth: r, cornerHeight: r, transform: nil))
    c.fillPath()
}
func head(_ c: CGContext, _ x: Double, _ y: Double) {
    c.saveGState(); c.translateBy(x: x, y: y); c.rotate(by: 0.35)
    c.fillEllipse(in: CGRect(x: -3.9, y: -2.9, width: 7.8, height: 5.8)); c.restoreGState()
}
// 24 x 24 units, y up
let icons: [(String, Draw)] = [
    ("a", { c in // moon
        disc(c, 11.5, 12, 8.5); c.setBlendMode(.clear); disc(c, 16, 15, 7.6)
    }),
    ("b", { c in // note
        head(c, 9, 6); poly(c, [(11, 6.5), (13, 6.5), (13, 21), (11, 21)])
        poly(c, [(13, 21), (13, 16.5), (18, 13), (18.5, 16)])
    }),
    ("c", { c in // two notes
        head(c, 6.6, 5.6); head(c, 16.6, 7.2)
        poly(c, [(8.4, 6), (10.2, 6), (10.2, 19), (8.4, 19)]); poly(c, [(18.4, 7.6), (20.2, 7.6), (20.2, 21), (18.4, 21)])
        poly(c, [(8.4, 19.4), (20.2, 21.4), (20.2, 17.4), (8.4, 15.4)])
    }),
    ("d", { c in // microphone
        rounded(c, 8.8, 10, 6.4, 11, 3.2); c.setLineWidth(1.8)
        c.addArc(center: CGPoint(x: 12, y: 12.5), radius: 5.9, startAngle: .pi, endAngle: 0, clockwise: false); c.strokePath()
        poly(c, [(11.1, 3.5), (12.9, 3.5), (12.9, 7), (11.1, 7)]); rounded(c, 8, 2.6, 8, 1.8, 0.9)
    }),
    ("e", { c in poly(c, [(13.8, 22), (5.8, 11), (11, 11), (9.4, 2), (18.2, 13.6), (12.8, 13.6)]) }), // lightning
    ("f", { c in // game pad
        rounded(c, 2, 6.5, 20, 11.5, 5.4); c.setBlendMode(.clear)
        c.fill([CGRect(x: 5, y: 11.4, width: 5.4, height: 1.8), CGRect(x: 6.8, y: 9.6, width: 1.8, height: 5.4)])
        disc(c, 15, 11, 1.2); disc(c, 18, 13.6, 1.2)
    }),
    ("g", { c in ring(c, 12, 12, 8.4, 1.8); ring(c, 12, 12, 4.2, 1.5); disc(c, 12, 12, 1.6) }), // record
    ("s", { c in // star
        poly(c, (0..<10).map { i in
            let (a, r) = (Double.pi / 2 + Double(i) * .pi / 5, i % 2 == 0 ? 10.5 : 4.6)
            return (12 + r * cos(a), 11.4 + r * sin(a))
        })
    }),
    ("<", { c in poly(c, [(11.4, 5.5), (11.4, 18.5), (3, 12)]); poly(c, [(20.4, 5.5), (20.4, 18.5), (12, 12)]) }),
    (">", { c in poly(c, [(12.6, 5.5), (12.6, 18.5), (21, 12)]); poly(c, [(3.6, 5.5), (3.6, 18.5), (12, 12)]) }),
    ("(", { c in c.setLineWidth(2.6); c.move(to: CGPoint(x: 14.6, y: 18)); c.addLine(to: CGPoint(x: 8.8, y: 12)); c.addLine(to: CGPoint(x: 14.6, y: 6)); c.strokePath() }),
    (")", { c in c.setLineWidth(2.6); c.move(to: CGPoint(x: 9.4, y: 18)); c.addLine(to: CGPoint(x: 15.2, y: 12)); c.addLine(to: CGPoint(x: 9.4, y: 6)); c.strokePath() }),
]
func scaled(_ size: Double, _ set: [(String, Draw)]) -> [Glyph] {
    set.map { (name, draw) in render(name.utf16.first!, size, 160, 16) { c in c.scaleBy(x: size / 24, y: size / 24); draw(c) } }
}
let headphones: [(String, Draw)] = [
    ("a", { c in // band
        c.setLineWidth(1.3); c.addArc(center: CGPoint(x: 12, y: 13), radius: 8.4, startAngle: 0, endAngle: .pi, clockwise: false); c.strokePath()
        c.setLineWidth(0.5); c.addArc(center: CGPoint(x: 12, y: 13), radius: 7.2, startAngle: 0.15, endAngle: .pi - 0.15, clockwise: false); c.strokePath()
    }),
    ("b", { c in rounded(c, 1.4, 6.4, 3.6, 7.6, 1.2); rounded(c, 19, 6.4, 3.6, 7.6, 1.2) }), // ear pieces
    ("c", { c in // cable
        c.setLineWidth(0.45); c.move(to: CGPoint(x: 3.2, y: 6.4))
        c.addCurve(to: CGPoint(x: 12, y: 3), control1: CGPoint(x: 3.2, y: 0), control2: CGPoint(x: 9, y: 6))
        c.addCurve(to: CGPoint(x: 21, y: 0.6), control1: CGPoint(x: 15, y: 0), control2: CGPoint(x: 18, y: 0.6)); c.strokePath()
    }),
]

let light = CTFontCreateWithGraphicsFont(CGFont(CGDataProvider(url: URL(fileURLWithPath: CommandLine.arguments[1]) as CFURL)!)!, 46, nil, nil)
let out = CommandLine.arguments[2]
let serif = { (size: CGFloat) in CTFontCreateWithName("PTSerif-Bold" as CFString, size, nil) }
let ascii = String((0x20...0x7e).map { Character(UnicodeScalar($0)) })
let letters = "АБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯЁабвгґдеєжзиіїйклмнопрстуфхцчшщъыьэюяё’–·…«»№"
write(text(serif(18), ascii + letters), out + "/title.bin")
write(text(serif(36), "Радіо"), out + "/plate.bin")
write(text(serif(11), "0123456789 ,FMМГцLOS'·"), out + "/scale.bin")
write(text(light, "0123456789,_"), out + "/digits.bin")
write(scaled(16, icons), out + "/icons16.bin")
write(scaled(26, icons.filter { "abcdefg".contains($0.0) }), out + "/icons26.bin")
write(scaled(110, headphones), out + "/headphones.bin")
