// Draws the CraftDrop icon with CoreGraphics.
//
//   swift render_icon.swift <size> <margin 0..1> <out.png|out.rgba>
//
// margin: share of the canvas left empty around the tile (macOS app icons use
// about 0.1; Windows and tray icons fill the canvas). A .rgba output is raw
// straight-alpha RGBA8 bytes, embedded into the binary for runtime icons.
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let args = CommandLine.arguments
guard args.count == 4, let size = Int(args[1]), let margin = Double(args[2]) else {
    FileHandle.standardError.write("usage: render_icon.swift <size> <margin> <out>\n".data(using: .utf8)!)
    exit(2)
}
let out = args[3]

let space = CGColorSpace(name: CGColorSpace.sRGB)!
let ctx = CGContext(
    data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: size * 4,
    space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
ctx.setShouldAntialias(true)
ctx.interpolationQuality = .high

func rgb(_ hex: UInt32, _ a: CGFloat = 1) -> CGColor {
    CGColor(
        srgbRed: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255,
        blue: CGFloat(hex & 0xFF) / 255, alpha: a)
}

// Work in a 1000×1000 design space with y pointing down.
let s = CGFloat(size) / 1000
ctx.translateBy(x: 0, y: CGFloat(size))
ctx.scaleBy(x: s, y: -s)

let inset = CGFloat(margin) * 1000
let tile = CGRect(x: inset, y: inset, width: 1000 - 2 * inset, height: 1000 - 2 * inset)
let t = tile.width / 1000  // scale of the artwork inside the tile
func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: tile.minX + x * t, y: tile.minY + y * t) }

// Tile: rounded square, indigo → cyan diagonal gradient.
let tilePath = CGPath(roundedRect: tile, cornerWidth: 225 * t, cornerHeight: 225 * t, transform: nil)
ctx.saveGState()
ctx.addPath(tilePath)
ctx.clip()
let bg = CGGradient(
    colorsSpace: space, colors: [rgb(0x4F46E5), rgb(0x2563EB), rgb(0x06B6D4)] as CFArray,
    locations: [0, 0.5, 1])!
ctx.drawLinearGradient(bg, start: p(0, 0), end: p(1000, 1000), options: [])
// Soft light from the top.
let glow = CGGradient(
    colorsSpace: space, colors: [rgb(0xFFFFFF, 0.22), rgb(0xFFFFFF, 0)] as CFArray, locations: [0, 1])!
ctx.drawRadialGradient(
    glow, startCenter: p(300, 120), startRadius: 0, endCenter: p(300, 120), endRadius: 700 * t, options: [])
ctx.restoreGState()

// Tray: white open box with a notch in the rim, drawn as a thick rounded stroke.
let tray = CGMutablePath()
tray.move(to: p(225, 620))
tray.addLine(to: p(370, 620))
tray.addLine(to: p(420, 690))
tray.addLine(to: p(580, 690))
tray.addLine(to: p(630, 620))
tray.addLine(to: p(775, 620))
let box = CGPath(
    roundedRect: CGRect(x: p(210, 0).x, y: p(0, 470).y, width: 580 * t, height: 330 * t),
    cornerWidth: 70 * t, cornerHeight: 70 * t, transform: nil)

ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: 18 * t), blur: 40 * t, color: rgb(0x1E1B4B, 0.35))
ctx.setStrokeColor(rgb(0xFFFFFF))
ctx.setLineWidth(70 * t)
ctx.setLineJoin(.round)
ctx.setLineCap(.butt)
ctx.beginTransparencyLayer(auxiliaryInfo: nil)
ctx.addPath(box)
ctx.strokePath()
ctx.addPath(tray)
ctx.strokePath()
ctx.endTransparencyLayer()
ctx.restoreGState()

// Arrow: warm orange gradient, pointing down into the tray.
let arrow = CGMutablePath()
arrow.move(to: p(440, 140))
arrow.addLine(to: p(560, 140))
arrow.addLine(to: p(560, 380))
arrow.addLine(to: p(680, 380))
arrow.addLine(to: p(500, 590))
arrow.addLine(to: p(320, 380))
arrow.addLine(to: p(440, 380))
arrow.closeSubpath()
// Round the corners a little by stroking the same outline in the fill colour.
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: 16 * t), blur: 34 * t, color: rgb(0x7C2D12, 0.35))
ctx.beginTransparencyLayer(auxiliaryInfo: nil)
let warm = CGGradient(
    colorsSpace: space, colors: [rgb(0xFDE047), rgb(0xFB923C), rgb(0xF97316)] as CFArray,
    locations: [0, 0.55, 1])!
for pass in 0..<2 {
    ctx.saveGState()
    ctx.addPath(arrow)
    if pass == 0 {
        ctx.setLineWidth(40 * t)
        ctx.setLineJoin(.round)
        ctx.replacePathWithStrokedPath()
    }
    ctx.clip()
    ctx.drawLinearGradient(warm, start: p(500, 110), end: p(500, 610), options: [])
    ctx.restoreGState()
}
ctx.endTransparencyLayer()
ctx.restoreGState()

let image = ctx.makeImage()!
if out.hasSuffix(".rgba") {
    // Un-premultiply for straight-alpha consumers (egui, tray-icon).
    let data = ctx.data!.bindMemory(to: UInt8.self, capacity: size * size * 4)
    var bytes = [UInt8](repeating: 0, count: size * size * 4)
    for i in 0..<(size * size) {
        let a = Int(data[i * 4 + 3])
        for c in 0..<3 {
            let v = Int(data[i * 4 + c])
            bytes[i * 4 + c] = a == 0 ? 0 : UInt8(min(255, (v * 255 + a / 2) / a))
        }
        bytes[i * 4 + 3] = UInt8(a)
    }
    FileManager.default.createFile(atPath: out, contents: Data(bytes))
} else {
    let dest = CGImageDestinationCreateWithURL(
        URL(fileURLWithPath: out) as CFURL, UTType.png.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(dest, image, nil)
    CGImageDestinationFinalize(dest)
}
