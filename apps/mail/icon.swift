// Draws the icon of the mail app: an envelope with a badge.
// Usage: swift apps/mail/icon.swift [folder]   (macOS, from the repository root; default folder apps/mail/icons)
import AppKit

let folder = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "apps/mail/icons"
let space = CGColorSpace(name: CGColorSpace.sRGB)!
func rgb(_ v: UInt32, _ a: CGFloat = 1) -> CGColor {
    CGColor(colorSpace: space, components: [CGFloat(v >> 16 & 255) / 255, CGFloat(v >> 8 & 255) / 255, CGFloat(v & 255) / 255, a])!
}
func draw(_ side: Int) {
    let c = CGContext(data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    let big = side == 48
    c.translateBy(x: 0, y: CGFloat(side)); c.scaleBy(x: CGFloat(side) / 48, y: -CGFloat(side) / 48)
    func round(_ r: CGRect, _ k: CGFloat) -> CGPath { CGPath(roundedRect: r, cornerWidth: k, cornerHeight: k, transform: nil) }
    func poly(_ p: [(CGFloat, CGFloat)], _ color: CGColor) {
        let path = CGMutablePath(); path.addLines(between: p.map { CGPoint(x: $0.0, y: $0.1) }); path.closeSubpath()
        c.addPath(path); c.setFillColor(color); c.fillPath()
    }
    c.saveGState()
    c.addPath(round(CGRect(x: 1, y: 1, width: 46, height: 46), 12)); c.clip()
    c.drawLinearGradient(CGGradient(colorsSpace: space, colors: [rgb(0x27c9c2), rgb(0x0b4f86)] as CFArray, locations: [0, 1])!, start: CGPoint(x: 0, y: 1), end: CGPoint(x: 0, y: 47), options: [])
    let e = CGRect(x: 8, y: 14, width: 32, height: 23)
    c.addPath(round(e, 3.5)); c.clip()
    c.setFillColor(rgb(0xffffff)); c.fill(e)
    // the folds, then the flap over them
    c.setStrokeColor(rgb(0xa9c9dc)); c.setLineWidth(big ? 1.6 : 2.2)
    c.move(to: CGPoint(x: 8, y: 37)); c.addLine(to: CGPoint(x: 20, y: 26)); c.move(to: CGPoint(x: 40, y: 37)); c.addLine(to: CGPoint(x: 28, y: 26)); c.strokePath()
    poly([(6, 12), (42, 12), (24, 29)], rgb(0x9fc4da))
    poly([(8, 12), (40, 12), (24, 26.5)], rgb(0xeaf6fb))
    c.restoreGState()
    c.setFillColor(rgb(0x0f6d95)); c.fillEllipse(in: CGRect(x: 32, y: 7, width: 13, height: 13))
    c.setFillColor(rgb(0xffc83d)); c.fillEllipse(in: CGRect(x: 33.5, y: 8.5, width: 10, height: 10))
    try! NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "\(folder)/\(side).png"))
}
try? FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
draw(24); draw(48)
