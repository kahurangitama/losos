// Renders the Cyrillic glyphs that LVGL's Montserrat tables lack (macOS, CoreText), as input for tools/gen_fonts.py.
// Usage: swift tools/cyrillic_glyphs.swift Montserrat-Medium.ttf > os/nui/fonts/cyrillic.txt   (font: github.com/JulietaUla/Montserrat, OFL)
// One line per glyph: size, code point, advance in 1/16 px, w, h, x offset, y offset (as in LVGL), then w*h hex digits of opacity.
import CoreText
import Foundation

let data = CGDataProvider(url: URL(fileURLWithPath: CommandLine.arguments[1]) as CFURL)!
let face = CGFont(data)!
let extra = CommandLine.arguments.count > 2 ? CommandLine.arguments[2] : ""
let text = extra.isEmpty ? "ЁЄІЇАБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдежзийклмнопрстуфхцчшщъыьэюяёєіїҐґ«»–—’…№" : extra
for size in [12, 14, 16, 18] {
    let font = CTFontCreateWithGraphicsFont(face, CGFloat(size), nil, nil)
    for u in text.utf16.sorted() {
        var ch = u
        var g = CGGlyph(0)
        guard CTFontGetGlyphsForCharacters(font, &ch, &g, 1) else { fatalError("no glyph \(u)") }
        var adv = CGSize.zero
        CTFontGetAdvancesForGlyphs(font, .horizontal, &g, &adv, 1)
        let side = 48, origin = 16
        var px = [UInt8](repeating: 0, count: side * side)
        let c = CGContext(data: &px, width: side, height: side, bitsPerComponent: 8, bytesPerRow: side, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: 0)!
        c.setAllowsFontSmoothing(false)
        c.setFillColor(gray: 1, alpha: 1)
        // the outline, not the glyph: no hinting, no smoothing
        var at = CGAffineTransform(translationX: CGFloat(origin), y: CGFloat(origin))
        c.addPath(CTFontCreatePathForGlyph(font, g, &at)!)
        c.fillPath()
        let v = { (x: Int, y: Int) in (Int(px[y * side + x]) * 15 + 127) / 255 } // row 0 is the top one
        let ys = (0..<side).filter { y in (0..<side).contains { v($0, y) > 0 } }
        let xs = (0..<side).filter { x in (0..<side).contains { v(x, $0) > 0 } }
        let (x0, x1, y0, y1) = (xs.first!, xs.last!, ys.first!, ys.last!)
        var hex = ""
        for y in y0...y1 { for x in x0...x1 { hex += String(v(x, y), radix: 16) } }
        print(size, u, Int((adv.width * 16).rounded()), x1 - x0 + 1, y1 - y0 + 1, x0 - origin, side - 1 - y1 - origin, hex)
    }
}
