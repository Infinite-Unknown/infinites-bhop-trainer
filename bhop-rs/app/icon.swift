// Draws the app icon. Only needed to change it:  swift app/icon.swift app/AppIcon.icns
import AppKit

func draw(_ px: Int) -> Data {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let c = NSGraphicsContext.current!.cgContext
    c.scaleBy(x: CGFloat(px) / 1024, y: CGFloat(px) / 1024)
    let body = NSBezierPath(roundedRect: NSRect(x: 100, y: 100, width: 824, height: 824), xRadius: 186, yRadius: 186)
    NSGradient(starting: NSColor(srgbRed: 1.00, green: 0.62, blue: 0.20, alpha: 1),
               ending: NSColor(srgbRed: 0.93, green: 0.27, blue: 0.10, alpha: 1))!.draw(in: body, angle: -90)
    // Bunny ears on a space bar.
    NSColor.white.setFill()
    NSBezierPath(roundedRect: NSRect(x: 262, y: 262, width: 500, height: 116), xRadius: 58, yRadius: 58).fill()
    for side in [-1.0, 1.0] {
        let ear = NSBezierPath(ovalIn: NSRect(x: -62, y: 0, width: 124, height: 350))
        ear.transform(using: AffineTransform(rotationByDegrees: -11 * side))
        ear.transform(using: AffineTransform(translationByX: 512 + 84 * side, byY: 420))
        ear.fill()
    }
    NSGraphicsContext.current!.flushGraphics()
    return rep.representation(using: .png, properties: [:])!
}

let set = FileManager.default.temporaryDirectory.appendingPathComponent("bhop-\(getpid()).iconset")
try FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
for size in [16, 32, 128, 256, 512] {
    try draw(size).write(to: set.appendingPathComponent("icon_\(size)x\(size).png"))
    try draw(size * 2).write(to: set.appendingPathComponent("icon_\(size)x\(size)@2x.png"))
}
let tool = Process()
tool.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
tool.arguments = ["-c", "icns", set.path, "-o", CommandLine.arguments[1]]
try tool.run()
tool.waitUntilExit()
try FileManager.default.removeItem(at: set)
exit(tool.terminationStatus)
