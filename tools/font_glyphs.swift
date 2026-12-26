// Adds characters that os/nui/fonts/ui.svf lacks, from the PT Sans Caption that comes with macOS (OFL).
// Usage (repository root): swift tools/font_glyphs.swift "–—‘’“”„…"
// SVF v1: u16 units per em at 8; u16 glyphs, u16 characters at 16; u32 offsets of the character map, the glyph records and the outlines at 20.
import AppKit

let file = "os/nui/fonts/ui.svf"
let d = [UInt8](try! Data(contentsOf: URL(fileURLWithPath: file)))
func u16(_ i: Int) -> Int { Int(d[i]) | Int(d[i + 1]) << 8 }
func u32(_ i: Int) -> Int { u16(i) | u16(i + 2) << 16 }
func le16(_ v: Int) -> [UInt8] { [UInt8(v & 255), UInt8(v >> 8 & 255)] }
func le32(_ v: Int) -> [UInt8] { le16(v & 0xffff) + le16(v >> 16) }

let em = u16(8), (glyphs, chars) = (u16(16), u16(18)), (map, records, outlines) = (u32(20), u32(24), u32(28))
let font = CTFontCreateWithName("PTSans-Caption" as CFString, CGFloat(em), nil)
precondition(CTFontCopyPostScriptName(font) as String == "PTSans-Caption" && CTFontGetUnitsPerEm(font) == em)

/// The outline as the file has it, the advance, the left edge and the height.
func glyph(_ c: UInt16) -> (path: [UInt8], sizes: [UInt8]) {
    var ch = c, g = CGGlyph(), size = CGSize()
    precondition(CTFontGetGlyphsForCharacters(font, &ch, &g, 1), "no glyph")
    CTFontGetAdvancesForGlyphs(font, .horizontal, &g, &size, 1)
    let p = CTFontCreatePathForGlyph(font, g, nil)!
    var out = [UInt8]()
    p.applyWithBlock { e in
        let (kind, n): (UInt8, Int) = switch e.pointee.type {
        case .moveToPoint: (1, 1)
        case .addLineToPoint: (2, 1)
        case .addQuadCurveToPoint: (3, 2)
        case .closeSubpath: (4, 0)
        default: fatalError("cubic curve")
        }
        out.append(kind)
        for i in 0..<n { out += le16(Int(e.pointee.points[i].x.rounded())) + le16(Int(e.pointee.points[i].y.rounded())) }
    }
    let b = p.boundingBoxOfPath
    return (out + [0], le16(Int(size.width.rounded())) + le16(Int(b.minX.rounded())) + le16(Int(b.maxY.rounded())))
}

if CommandLine.arguments[1] == "check" { // the letters in the file, against the font
    for c in "xH,.-Жґ".utf16 {
        let i = (0..<chars).first { u32(map + 6 * $0) == Int(c) }!, r = records + 12 * u16(map + 6 * i + 4), at = outlines + u32(r)
        let g = glyph(c)
        print(c, g.path == Array(d[at..<at + u16(r + 4)]), g.sizes, Array(d[r + 6..<r + 12]))
    }
    exit(0)
}
var all = (0..<chars).map { (u32(map + 6 * $0), u16(map + 6 * $0 + 4)) }, rec = Array(d[records..<records + 12 * glyphs]), paths = Array(d[outlines...])
var count = glyphs
for c in CommandLine.arguments[1].utf16 where !all.contains(where: { $0.0 == Int(c) }) {
    let g = glyph(c)
    rec += le32(paths.count) + le16(g.path.count) + g.sizes
    paths += g.path
    all.append((Int(c), count))
    count += 1
}
all.sort { $0.0 < $1.0 }
let (r, o) = (32 + 6 * all.count, 32 + 6 * all.count + rec.count)
let head = Array(d[0..<16]) + le16(count) + le16(all.count) + le32(32) + le32(r) + le32(o)
try! Data(head + all.flatMap { le32($0.0) + le16($0.1) } + rec + paths).write(to: URL(fileURLWithPath: file))
print(all.count, "characters,", count, "glyphs")
