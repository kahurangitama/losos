// Draws the icon of the synthesizer: a keyboard under a sound wave.
// Usage: swift ext/synth/icon.swift [folder]   (macOS, from the repository root; default folder ext/synth/icons)
import AppKit

let folder = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "ext/synth/icons"
let space = CGColorSpace(name: CGColorSpace.sRGB)!
func rgb(_ v: UInt32, _ a: CGFloat = 1) -> CGColor {
    CGColor(colorSpace: space, components: [CGFloat(v >> 16 & 255) / 255, CGFloat(v >> 8 & 255) / 255, CGFloat(v & 255) / 255, a])!
}

func draw(_ side: Int) {
    let c = CGContext(data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    let big = side == 48
    c.translateBy(x: 0, y: CGFloat(side))
    c.scaleBy(x: CGFloat(side) / 48, y: -CGFloat(side) / 48)
    func round(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ r: CGFloat, _ color: CGColor) {
        c.addPath(CGPath(roundedRect: CGRect(x: x, y: y, width: w, height: h), cornerWidth: r, cornerHeight: r, transform: nil))
        c.setFillColor(color); c.fillPath()
    }
    c.addPath(CGPath(roundedRect: CGRect(x: 1, y: 1, width: 46, height: 46), cornerWidth: 12, cornerHeight: 12, transform: nil))
    c.clip()
    c.drawLinearGradient(CGGradient(colorsSpace: space, colors: [rgb(0x7a4dff), rgb(0x2b1a78)] as CFArray, locations: [0, 1])!,
                         start: CGPoint(x: 0, y: 1), end: CGPoint(x: 0, y: 47), options: [])
    // The wave: bars around a line, highest in the middle.
    let heights: [CGFloat] = big ? [3, 7, 12, 7, 16, 10, 5, 9, 3] : [6, 14, 9, 16, 6]
    let step: CGFloat = big ? 4 : 7, width: CGFloat = big ? 2 : 3
    let left = 24 - (CGFloat(heights.count - 1) * step) / 2
    for (i, h) in heights.enumerated() { round(left + CGFloat(i) * step - width / 2, 14 - h / 2, width, h, width / 2, rgb(0x6ff0ff)) }
    // The keys.
    let keys = big ? 6 : 4, all: CGFloat = 38, top: CGFloat = 25, w = all / CGFloat(keys)
    for i in 0..<keys { round(5 + CGFloat(i) * w, top, w - (big ? 1 : 2), 17, 1.5, rgb(0xfdfbff)) }
    for i in (big ? [1, 2, 4, 5] : [1, 3]) { round(5 + CGFloat(i) * w - (big ? 2.5 : 3), top, big ? 4 : 5, 10, 1, rgb(0x1a1038)) }
    try! NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "\(folder)/\(side).png"))
}
try? FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
draw(24); draw(48)
