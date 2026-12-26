// Draws the icon of the game: a castle at sunset that rises out of its golden frame.
// Usage: swift apps/kingdoms/icon.swift [folder]   (macOS, from the repository root; default folder apps/kingdoms/icons)
// Both sizes are drawn on a 48-unit canvas, y down; 24 px leaves out what would turn to noise there.
import AppKit

let folder = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "apps/kingdoms/icons"
let space = CGColorSpace(name: CGColorSpace.sRGB)!

func rgb(_ v: UInt32, _ a: CGFloat = 1) -> CGColor {
    CGColor(colorSpace: space, components: [CGFloat(v >> 16 & 255) / 255, CGFloat(v >> 8 & 255) / 255, CGFloat(v & 255) / 255, a])!
}
func gradient(_ stops: [(CGFloat, CGColor)]) -> CGGradient {
    CGGradient(colorsSpace: space, colors: stops.map { $0.1 } as CFArray, locations: stops.map { $0.0 })!
}
func poly(_ p: [(CGFloat, CGFloat)]) -> CGPath {
    let path = CGMutablePath()
    path.addLines(between: p.map { CGPoint(x: $0.0, y: $0.1) })
    path.closeSubpath()
    return path
}

func draw(_ side: Int) {
    let c = CGContext(data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    let big = side == 48
    c.translateBy(x: 0, y: CGFloat(side))
    c.scaleBy(x: CGFloat(side) / 48, y: -CGFloat(side) / 48)

    func fill(_ p: CGPath, _ color: CGColor) { c.addPath(p); c.setFillColor(color); c.fillPath() }
    func box(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ color: CGColor) { c.setFillColor(color); c.fill(CGRect(x: x, y: y, width: w, height: h)) }
    func vertical(_ p: CGPath, _ y0: CGFloat, _ y1: CGFloat, _ stops: [(CGFloat, CGColor)]) {
        c.saveGState(); c.addPath(p); c.clip()
        c.drawLinearGradient(gradient(stops), start: CGPoint(x: 0, y: y0), end: CGPoint(x: 0, y: y1), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
        c.restoreGState()
    }

    let frame = CGRect(x: 0, y: 4, width: 48, height: 44)
    let tile = CGPath(roundedRect: frame, cornerWidth: 12, cornerHeight: 12, transform: nil)

    // The golden frame, then everything else inside it.
    vertical(tile, 4, 48, [(0, rgb(0xfff3b0)), (0.45, rgb(0xffc23d)), (1, rgb(0xa8581a))])
    let edge: CGFloat = 2
    let inner = CGPath(roundedRect: frame.insetBy(dx: edge, dy: edge), cornerWidth: 10, cornerHeight: 10, transform: nil)
    c.saveGState()
    c.addPath(inner); c.clip()
    vertical(inner, 6, 38, [(0, rgb(0x35188c)), (0.4, rgb(0xa526a0)), (0.72, rgb(0xff5a66)), (1, rgb(0xffb347))])

    // Sun with rays.
    let sun = CGPoint(x: 24, y: 24)
    if big {
        for i in 0..<12 {
            let a = CGFloat(i) * .pi / 6 + .pi / 12
            fill(poly([(sun.x, sun.y), (sun.x + 40 * cos(a - 0.11), sun.y + 40 * sin(a - 0.11)), (sun.x + 40 * cos(a + 0.11), sun.y + 40 * sin(a + 0.11))]), rgb(0xff7ac0, 0.28))
        }
    }
    c.drawRadialGradient(gradient([(0, rgb(0xffd05a, 1)), (0.35, rgb(0xff8a4a, 0.75)), (1, rgb(0xff3f8e, 0))]), startCenter: sun, startRadius: 8, endCenter: sun, endRadius: 25, options: [])
    c.setFillColor(rgb(0xfff2b5)); c.fillEllipse(in: CGRect(x: sun.x - 14, y: sun.y - 14, width: 28, height: 28))

    if big {
        for (x, y) in [(8, 12), (38, 11), (33, 8)] as [(CGFloat, CGFloat)] { box(x, y, 1, 1, rgb(0xffffff, 0.9)) }
    }
    // Mountains and hills.
    fill(poly([(0, 36), (7, 27), (12, 33), (16, 30), (24, 38), (33, 30), (36, 33), (42, 26), (48, 34), (48, 48), (0, 48)]), rgb(0x7c2a8e))
    let hill = CGMutablePath()
    hill.move(to: CGPoint(x: 0, y: 39)); hill.addQuadCurve(to: CGPoint(x: 48, y: 39), control: CGPoint(x: 24, y: 32))
    hill.addLine(to: CGPoint(x: 48, y: 48)); hill.addLine(to: CGPoint(x: 0, y: 48)); hill.closeSubpath()
    vertical(hill, 35, 47, [(0, rgb(0xa6ec55)), (0.5, rgb(0x35b65a)), (1, rgb(0x0f6e55))])
    // The road to the gate.
    let road = CGMutablePath()
    road.move(to: CGPoint(x: 21.5, y: 39))
    road.addCurve(to: CGPoint(x: 15, y: 48), control1: CGPoint(x: 22, y: 43), control2: CGPoint(x: 16, y: 43))
    road.addLine(to: CGPoint(x: 25, y: 48))
    road.addCurve(to: CGPoint(x: 26.5, y: 39), control1: CGPoint(x: 25, y: 44), control2: CGPoint(x: 28, y: 43))
    road.closeSubpath()
    fill(road, rgb(0xffe3a0))
    c.restoreGState()

    // The castle: light from the left, shade on the right.
    let light = rgb(0xfff6e0), stone = rgb(0xf0cfae), shade = rgb(0xb27a86)
    func tower(_ x: CGFloat, _ w: CGFloat, _ top: CGFloat, _ bottom: CGFloat, _ apex: CGFloat, _ eave: CGFloat) {
        let l = (w / 3).rounded()
        box(x, top, w, bottom - top, stone)
        box(x, top, l, bottom - top, light)
        box(x + w - l, top, l, bottom - top, shade)
        let m = x + w / 2
        fill(poly([(m, apex), (x + w + eave, top), (x - eave, top)]), rgb(0x2f7bff))
        fill(poly([(m, apex), (m, top), (x - eave, top)]), rgb(0x66c4ff))
        fill(poly([(m, apex), (x + w + eave, top), (x + w * 0.72, top)]), rgb(0x1b3fb8))
        if big { box(x, top, w, 1, rgb(0x6a3a6e, 0.55)) }
    }
    box(14, 31, 10, 9, stone); box(24, 31, 10, 9, shade)
    let eaves: CGFloat = big ? 25 : 26
    tower(8, 8, eaves, 40, 14, 2)
    tower(32, 8, eaves, 40, 14, 2)
    tower(18, 12, 20, 40, 6, 2)

    // Gate and windows, lit from inside.
    let gate = CGMutablePath()
    gate.move(to: CGPoint(x: 21, y: 40)); gate.addLine(to: CGPoint(x: 21, y: 34))
    gate.addArc(center: CGPoint(x: 24, y: 34), radius: 3, startAngle: .pi, endAngle: 0, clockwise: false)
    gate.addLine(to: CGPoint(x: 27, y: 40)); gate.closeSubpath()
    fill(gate, rgb(0x4a1c4c))
    if big {
        box(22, 35, 4, 5, rgb(0xff9d2e)); box(23, 36, 2, 4, rgb(0xffe27a))
        for (x, y) in [(23, 24), (11, 29), (35, 29)] as [(CGFloat, CGFloat)] {
            box(x, y, 2, 4, rgb(0x4a1c4c)); box(x, y + 1, 2, 2, rgb(0xffb52e))
        }
    } else {
        box(22, 36, 4, 4, rgb(0xffb52e)); box(22, 24, 4, 4, rgb(0x4a1c4c))
    }

    // The banner flies above the frame.
    box(big ? 23 : 22, 0, big ? 1 : 2, big ? 8 : 6, rgb(0xffe9a8))
    fill(poly(big ? [(24, 0), (34, 2.5), (24, 5)] : [(24, 0), (32, 0), (30, 2), (32, 4), (24, 4)]), rgb(0xff2f4e))

    // Trees in front.
    if big {
        for (x, y) in [(6, 44), (41.5, 44), (36.5, 45)] as [(CGFloat, CGFloat)] {
            fill(poly([(x, y - 8), (x + 3, y), (x - 3, y)]), rgb(0x0b5a4c)); fill(poly([(x, y - 8), (x, y), (x - 3, y)]), rgb(0x1f9a5c))
        }
    }

    let png = NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!
    try! png.write(to: URL(fileURLWithPath: "\(folder)/\(side).png"))
}
draw(48)
draw(24)
