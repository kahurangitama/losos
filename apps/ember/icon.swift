// Draws the icon of the game: an ember between two pillars, in the dark.
// Usage: swift apps/ember/icon.swift [folder]   (macOS, from the repository root; default folder apps/ember/icons)
import AppKit

let folder = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "apps/ember/icons"
let space = CGColorSpace(name: CGColorSpace.sRGB)!
func rgb(_ v: UInt32, _ a: CGFloat = 1) -> CGColor {
    CGColor(colorSpace: space, components: [CGFloat(v >> 16 & 255) / 255, CGFloat(v >> 8 & 255) / 255, CGFloat(v & 255) / 255, a])!
}
func draw(_ side: Int) {
    let c = CGContext(data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    c.translateBy(x: 0, y: CGFloat(side)); c.scaleBy(x: CGFloat(side) / 48, y: -CGFloat(side) / 48)
    func poly(_ p: [(CGFloat, CGFloat)], _ color: CGColor) {
        let path = CGMutablePath(); path.addLines(between: p.map { CGPoint(x: $0.0, y: $0.1) }); path.closeSubpath()
        c.addPath(path); c.setFillColor(color); c.fillPath()
    }
    func box(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ v: UInt32) { c.setFillColor(rgb(v)); c.fill(CGRect(x: x, y: y, width: w, height: h)) }
    func flame(_ k: CGFloat, _ v: UInt32) {
        let p = CGMutablePath(), x: CGFloat = 24, y: CGFloat = 38
        p.move(to: CGPoint(x: x, y: y))
        p.addCurve(to: CGPoint(x: x + 1 * k, y: y - 27 * k), control1: CGPoint(x: x - 17 * k, y: y - 2 * k), control2: CGPoint(x: x - 7 * k, y: y - 15 * k))
        p.addCurve(to: CGPoint(x: x, y: y), control1: CGPoint(x: x + 3 * k, y: y - 16 * k), control2: CGPoint(x: x + 17 * k, y: y - 3 * k))
        c.addPath(p); c.setFillColor(rgb(v)); c.fillPath()
    }
    c.addPath(CGPath(roundedRect: CGRect(x: 1, y: 1, width: 46, height: 46), cornerWidth: 12, cornerHeight: 12, transform: nil)); c.clip()
    c.drawRadialGradient(CGGradient(colorsSpace: space, colors: [rgb(0xc4541c), rgb(0x5a2030), rgb(0x150f24)] as CFArray, locations: [0, 0.5, 1])!, startCenter: CGPoint(x: 24, y: 28), startRadius: 0, endCenter: CGPoint(x: 24, y: 28), endRadius: 30, options: [.drawsAfterEndLocation])
    poly([(0, 48), (48, 48), (48, 41), (33, 37), (15, 37), (0, 41)], rgb(0x4a2c2c))
    for x in [CGFloat(3), 36] {
        box(x, 8, 9, 34, 0x3a3040); box(x == 3 ? x + 6 : x, 8, 3, 34, 0xa8643c)
        box(x - 1.5, 5, 12, 5, 0x5a4850); box(x - 1.5, 39, 12, 4, 0x5a4850)
    }
    flame(1, 0xff7a1c); flame(0.7, 0xffc43a); flame(0.38, 0xfff3c0)
    try! NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "\(folder)/\(side).png"))
}
try? FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
draw(24); draw(48)
