import AppKit
import ImageIO
import UniformTypeIdentifiers

// Dock icons keep their own transparent margin; macOS does not mask .icns files.
// Render each representation from geometry, including the 1024px Retina image.
func renderIcon(pixels: Int, to url: URL) throws {
    let space = CGColorSpace(name: CGColorSpace.sRGB)!
    guard let context = CGContext(data: nil, width: pixels, height: pixels,
                                  bitsPerComponent: 8, bytesPerRow: 0, space: space,
                                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else {
        throw NSError(domain: "RelayIcon", code: 1)
    }
    context.scaleBy(x: CGFloat(pixels) / 1024, y: CGFloat(pixels) / 1024)
    let plate = CGPath(roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824),
                       cornerWidth: 184, cornerHeight: 184, transform: nil)
    context.saveGState()
    context.setShadow(offset: CGSize(width: 0, height: -10), blur: 20,
                      color: CGColor(gray: 0, alpha: 0.18))
    context.setFillColor(CGColor(red: 23/255, green: 32/255, blue: 29/255, alpha: 1))
    context.addPath(plate)
    context.fillPath()
    context.restoreGState()

    // Preserve the website's two connected squares and lime accent.
    context.translateBy(x: 100, y: 924)
    context.scaleBy(x: 824/40, y: -824/40)
    let accent = CGColor(red: 187/255, green: 247/255, blue: 115/255, alpha: 1)
    context.setFillColor(accent)
    context.fill(CGRect(x: 11, y: 13, width: 7, height: 7))
    context.fill(CGRect(x: 22, y: 20, width: 7, height: 7))
    context.setStrokeColor(accent)
    context.setLineWidth(2)
    context.move(to: CGPoint(x: 18, y: 16))
    context.addLine(to: CGPoint(x: 26, y: 24))
    context.strokePath()

    guard let image = context.makeImage(),
          let destination = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil) else {
        throw NSError(domain: "RelayIcon", code: 2)
    }
    CGImageDestinationAddImage(destination, image, nil)
    guard CGImageDestinationFinalize(destination) else { throw NSError(domain: "RelayIcon", code: 3) }
}

let output = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
for size in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let suffix = scale == 2 ? "@2x" : ""
        try renderIcon(pixels: size * scale, to: output.appendingPathComponent("icon_\(size)x\(size)\(suffix).png"))
    }
}
