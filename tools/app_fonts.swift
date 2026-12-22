// Renders the fonts and icons of the apps with a look of their own (macOS, CoreText) into apps/*/fonts/*.bin.
// Usage: swift tools/app_fonts.swift radio Montserrat-Light.ttf   or   swift tools/app_fonts.swift recorder
// Fonts: PT Serif and PT Sans (come with macOS) and Montserrat Light (github.com/JulietaUla/Montserrat), all OFL. The icons are drawn here.
// File: u16 count; per glyph u16 code, u16 advance (1/16 px), u8 w, u8 h, i8 x, i8 top (rows above the baseline), u32 offset of the
// pixels from the end of the table; pixels: 4 bit opacity, high nibble first, rows start on a byte. Little endian, sorted by code.
import CoreText
import ImageIO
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

let ascii = String((0x20...0x7e).map { Character(UnicodeScalar($0)) })
let letters = "АБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯЁабвгґдеєжзиіїйклмнопрстуфхцчшщъыьэюяё’–·…«»№"

func radio(_ ttf: String) {
    let light = CTFontCreateWithGraphicsFont(CGFont(CGDataProvider(url: URL(fileURLWithPath: ttf) as CFURL)!)!, 46, nil, nil)
    let out = "apps/radio/fonts"
    let serif = { (size: CGFloat) in CTFontCreateWithName("PTSerif-Bold" as CFString, size, nil) }
    write(text(serif(18), ascii + letters), out + "/title.bin")
    write(text(serif(36), "Радіо"), out + "/plate.bin")
    write(text(serif(11), "0123456789 ,FMМГцLOS'·"), out + "/scale.bin")
    write(text(light, "0123456789,_"), out + "/digits.bin")
    write(scaled(16, icons), out + "/icons16.bin")
    write(scaled(26, icons.filter { "abcdefg".contains($0.0) }), out + "/icons26.bin")
    write(scaled(110, headphones), out + "/headphones.bin")
}

func path(_ c: CGContext, _ w: Double, _ p: [(Double, Double)]) {
    c.setLineWidth(w); c.setLineCap(.round); c.setLineJoin(.round)
    c.move(to: CGPoint(x: p[0].0, y: p[0].1))
    for q in p.dropFirst() { c.addLine(to: CGPoint(x: q.0, y: q.1)) }
    c.strokePath()
}
func microphone(_ c: CGContext) {
    rounded(c, 8.4, 9.6, 7.2, 12.4, 3.6)
    c.setLineWidth(1.9); c.setLineCap(.round)
    c.addArc(center: CGPoint(x: 12, y: 12.4), radius: 6.4, startAngle: .pi, endAngle: 0, clockwise: false); c.strokePath()
    path(c, 1.9, [(12, 6), (12, 2.8)]); path(c, 1.9, [(8.6, 2.6), (15.4, 2.6)])
}
func waves(_ c: CGContext) {
    for (i, h) in [4.0, 9, 15, 19, 12, 16, 8, 4].enumerated() { path(c, 1.7, [(2.4 + Double(i) * 2.75, 12 - h / 2), (2.4 + Double(i) * 2.75, 12 + h / 2)]) }
}
func turn(_ c: CGContext, _ right: Bool) {
    if right { c.translateBy(x: 24, y: 0); c.scaleBy(x: -1, y: 1) }
    c.setLineWidth(2.2); c.setLineCap(.round)
    c.addArc(center: CGPoint(x: 12, y: 11), radius: 7.4, startAngle: 2.2, endAngle: 3.3, clockwise: true); c.strokePath()
    poly(c, [(9.4, 22), (3.4, 17.4), (10.4, 14.4)])
}
let recorderIcons: [(String, Draw)] = [
    ("m", microphone), ("w", waves),
    ("p", { c in poly(c, [(6, 3.5), (6, 20.5), (20.5, 12)]) }),
    ("u", { c in rounded(c, 5.6, 4, 4.6, 16, 1.2); rounded(c, 13.8, 4, 4.6, 16, 1.2) }),
    ("f", { c in path(c, 1.9, [(5.5, 2.5), (5.5, 21.5)]); poly(c, [(6, 21.6), (20, 16.8), (6, 11.8)]) }),
    ("t", { c in // bin
        path(c, 1.8, [(6, 17.6), (7, 2.8), (17, 2.8), (18, 17.6)]); path(c, 1.8, [(3.6, 18), (20.4, 18)])
        path(c, 1.8, [(9, 18.4), (9, 21.2), (15, 21.2), (15, 18.4)]); path(c, 1.6, [(10.2, 6.4), (10.2, 14)]); path(c, 1.6, [(13.8, 6.4), (13.8, 14)])
    }),
    ("k", { c in path(c, 3, [(4.4, 12), (9.8, 6.4), (19.8, 17.6)]) }),
    ("e", { c in path(c, 1.8, [(3.4, 3.4), (4.8, 8.6), (16.8, 20.6), (20.6, 16.8), (8.6, 4.8), (3.4, 3.4)]) }),
    ("n", { c in // send
        path(c, 1.7, [(18, 19), (6, 12), (18, 5)]); disc(c, 18, 19, 3); disc(c, 6, 12, 3); disc(c, 18, 5, 3)
    }),
    ("g", { c in // gear
        for i in 0..<8 { let a = Double(i) * .pi / 4; path(c, 3, [(12 + 6 * cos(a), 12 + 6 * sin(a)), (12 + 8.8 * cos(a), 12 + 8.8 * sin(a))]) }
        ring(c, 12, 12, 5, 3)
    }),
    ("i", { c in ring(c, 12, 12, 8.8, 1.8); disc(c, 12, 16.2, 1.3); path(c, 2.1, [(12, 12.6), (12, 7.6)]) }),
    ("c", { c in // memory card
        path(c, 1.8, [(5, 2.8), (19, 2.8), (19, 21.2), (10, 21.2), (5, 16.2), (5, 2.8)])
        for x in [10.0, 13, 16] { path(c, 1.6, [(x, 14.8), (x, 18)]) }
    }),
    ("b", { c in poly(c, [(4, 6), (20, 6), (17.6, 9.4), (17.2, 15), (15, 18.6), (12, 19.8), (9, 18.6), (6.8, 15), (6.4, 9.4)]); disc(c, 12, 4.2, 2); disc(c, 12, 20, 1.6) }),
    ("o", { c in ring(c, 12, 12, 8.8, 1.8); path(c, 1.8, [(12, 17.4), (12, 12), (15.8, 9.8)]) }),
    ("l", { c in path(c, 1.8, [(3.6, 4.6), (13.6, 4.6), (20.6, 12), (13.6, 19.4), (3.6, 19.4), (3.6, 4.6)]); disc(c, 13.2, 12, 1.7) }),
    ("q", { c in ring(c, 12, 12, 8.8, 1.8); path(c, 1.9, [(9.6, 8.6), (9.6, 15.4)]); path(c, 1.9, [(14.4, 8.6), (14.4, 15.4)]) }),
    ("z", { c in path(c, 1.9, [(2.4, 12), (6, 12), (8.4, 17), (12, 7.4), (15, 14.4), (17, 12), (21.6, 12)]) }),
    ("v", { c in // loudspeaker
        poly(c, [(2.6, 8.8), (6.4, 8.8), (11.6, 4.2), (11.6, 19.8), (6.4, 15.2), (2.6, 15.2)])
        c.setLineWidth(1.8); c.setLineCap(.round)
        for r in [4.2, 8.0] { c.addArc(center: CGPoint(x: 12, y: 12), radius: r, startAngle: -0.8, endAngle: 0.8, clockwise: false); c.strokePath() }
    }),
    ("[", { c in turn(c, false) }), ("]", { c in turn(c, true) }),
    ("<", { c in path(c, 2.6, [(14.6, 18), (8.8, 12), (14.6, 6)]) }), (">", { c in path(c, 2.6, [(9.4, 18), (15.2, 12), (9.4, 6)]) }),
]

/// The icon in the menu: a red record button in a steel ring on a dark tile.
func launcher(_ side: Int) {
    let space = CGColorSpace(name: CGColorSpace.sRGB)!
    let c = CGContext(data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    c.scaleBy(x: Double(side) / 64, y: Double(side) / 64)
    let rgb = { (v: Int) in CGColor(colorSpace: space, components: [Double(v >> 16) / 255, Double(v >> 8 & 255) / 255, Double(v & 255) / 255, 1])! }
    let shade = { (a: Int, b: Int, y0: Double, y1: Double) in
        let g = CGGradient(colorsSpace: space, colors: [rgb(a), rgb(b)] as CFArray, locations: nil)!
        c.drawLinearGradient(g, start: CGPoint(x: 0, y: y1), end: CGPoint(x: 0, y: y0), options: [])
    }
    let within = { (p: CGPath, draw: () -> Void) in c.saveGState(); c.addPath(p); c.clip(); draw(); c.restoreGState() }
    let circle = { (r: Double) in CGPath(ellipseIn: CGRect(x: 32 - r, y: 32 - r, width: 2 * r, height: 2 * r), transform: nil) }
    within(CGPath(roundedRect: CGRect(x: 1, y: 1, width: 62, height: 62), cornerWidth: 14, cornerHeight: 14, transform: nil)) { shade(0x3a3f46, 0x101215, 1, 63) }
    within(circle(25)) { shade(0xf2f3f5, 0x7b8088, 7, 57) }
    within(circle(20.5)) { shade(0x2a0806, 0x5a1410, 11, 53) }
    within(circle(18.5)) { shade(0xff6a5a, 0xc4201a, 13, 51) }
    c.setFillColor(rgb(0xffffff)); c.setStrokeColor(rgb(0xffffff))
    c.translateBy(x: 32 - 12 * 0.95, y: 32 - 12.2 * 0.95); c.scaleBy(x: 0.95, y: 0.95)
    microphone(c)
    let url = URL(fileURLWithPath: "apps/recorder/icons/\(side).png")
    let d = CGImageDestinationCreateWithURL(url as CFURL, "public.png" as CFString, 1, nil)!
    CGImageDestinationAddImage(d, c.makeImage()!, nil)
    guard CGImageDestinationFinalize(d) else { fatalError("cannot write \(url)") }
}

func recorder() {
    let out = "apps/recorder/fonts"
    let bold = { (size: CGFloat) in CTFontCreateWithName("PTSans-CaptionBold" as CFString, size, nil) }
    write(text(bold(17), ascii + letters), out + "/title.bin")
    write(text(bold(13), ascii + letters + "≈×−"), out + "/text.bin")
    write(text(bold(30), "Диктофон"), out + "/plate.bin")
    write(scaled(15, recorderIcons), out + "/icons15.bin")
    write(scaled(26, recorderIcons.filter { "mputkcw".contains($0.0) }), out + "/icons26.bin")
    [24, 32, 48, 64, 128].forEach(launcher)
}

switch CommandLine.arguments.dropFirst().first {
case "radio": radio(CommandLine.arguments[2])
case "recorder": recorder()
default: fatalError("which app?")
}
