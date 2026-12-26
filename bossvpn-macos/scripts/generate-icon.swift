#!/usr/bin/env swift
import AppKit
import CoreGraphics
import Foundation

let scriptURL = URL(fileURLWithPath: CommandLine.arguments[0]).standardized
let scriptsDir = scriptURL.deletingLastPathComponent()
let macosDir = scriptsDir.deletingLastPathComponent()
let resourcesDir = macosDir.appendingPathComponent("BossVPNApp/Resources")
let iconsetDir = resourcesDir.appendingPathComponent("AppIcon.iconset")
let outputIcns = resourcesDir.appendingPathComponent("AppIcon.icns")

let fm = FileManager.default
try? fm.removeItem(at: iconsetDir)
try fm.createDirectory(at: iconsetDir, withIntermediateDirectories: true)

func renderIcon(size: Int) -> NSBitmapImageRep {
    let s = CGFloat(size)
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil,
        pixelsWide: size,
        pixelsHigh: size,
        bitsPerSample: 8,
        samplesPerPixel: 4,
        hasAlpha: true,
        isPlanar: false,
        colorSpaceName: .deviceRGB,
        bytesPerRow: 0,
        bitsPerPixel: 0
    )!
    rep.size = NSSize(width: s, height: s)

    NSGraphicsContext.saveGraphicsState()
    let nsCtx = NSGraphicsContext(bitmapImageRep: rep)!
    NSGraphicsContext.current = nsCtx
    let ctx = nsCtx.cgContext
    ctx.setAllowsAntialiasing(true)
    ctx.interpolationQuality = .high

    // macOS standard inset squircle (~82.4% canvas)
    let inset = s * 0.088
    let rect = CGRect(x: inset, y: inset, width: s - inset * 2, height: s - inset * 2)
    let cornerRadius = rect.width * 0.225
    let squircle = CGPath(roundedRect: rect, cornerWidth: cornerRadius, cornerHeight: cornerRadius, transform: nil)

    // Subtle outer drop shadow (visible on larger sizes)
    ctx.saveGState()
    if size >= 64 {
        ctx.setShadow(
            offset: CGSize(width: 0, height: -s * 0.018),
            blur: s * 0.042,
            color: NSColor(calibratedWhite: 0.0, alpha: 0.34).cgColor
        )
    }
    ctx.addPath(squircle)
    ctx.setFillColor(NSColor(srgbRed: 0.06, green: 0.09, blue: 0.16, alpha: 1.0).cgColor)
    ctx.fillPath()
    ctx.restoreGState()

    // Diagonal background gradient: #0F172A -> #1E3A5F -> #0F766E
    ctx.saveGState()
    ctx.addPath(squircle)
    ctx.clip()

    let colorSpace = CGColorSpaceCreateDeviceRGB()
    let gradColors = [
        NSColor(srgbRed: 0.059, green: 0.090, blue: 0.165, alpha: 1.0).cgColor, // #0F172A
        NSColor(srgbRed: 0.118, green: 0.227, blue: 0.373, alpha: 1.0).cgColor, // #1E3A5F
        NSColor(srgbRed: 0.059, green: 0.463, blue: 0.431, alpha: 1.0).cgColor, // #0F766E
    ] as CFArray
    let grad = CGGradient(colorsSpace: colorSpace, colors: gradColors, locations: [0.0, 0.52, 1.0])!
    ctx.drawLinearGradient(
        grad,
        start: CGPoint(x: rect.minX, y: rect.maxY),
        end: CGPoint(x: rect.maxX, y: rect.minY),
        options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
    )

    // Soft radial emerald glow behind shield
    let glowColors = [
        NSColor(srgbRed: 0.204, green: 0.827, blue: 0.600, alpha: 0.26).cgColor, // #34D399
        NSColor(srgbRed: 0.204, green: 0.827, blue: 0.600, alpha: 0.0).cgColor,
    ] as CFArray
    let glow = CGGradient(colorsSpace: colorSpace, colors: glowColors, locations: [0.0, 1.0])!
    let center = CGPoint(x: s * 0.5, y: s * 0.52)
    ctx.drawRadialGradient(
        glow,
        startCenter: center,
        startRadius: 0,
        endCenter: center,
        endRadius: rect.width * 0.52,
        options: []
    )

    // Subtle network ring arcs inside background
    if size >= 64 {
        ctx.setStrokeColor(NSColor(srgbRed: 0.80, green: 0.98, blue: 0.92, alpha: 0.08).cgColor)
        ctx.setLineWidth(max(1.0, s * 0.008))
        for factor in [0.34, 0.44] {
            let r = rect.width * factor
            ctx.strokeEllipse(in: CGRect(x: center.x - r, y: center.y - r, width: r * 2, height: r * 2))
        }
    }
    ctx.restoreGState()

    // 1px inner glass highlight border
    ctx.saveGState()
    ctx.addPath(squircle)
    ctx.setStrokeColor(NSColor(srgbRed: 1.0, green: 1.0, blue: 1.0, alpha: 0.20).cgColor)
    ctx.setLineWidth(max(1.0, s * 0.012))
    ctx.strokePath()
    ctx.restoreGState()

    // Geometric crisp white shield
    let cx = s * 0.5
    let shieldTop = s * 0.765
    let shieldBottom = s * 0.225
    let shieldHalfW = s * 0.255
    let shieldShoulderY = s * 0.675
    let shieldCurveStartY = s * 0.485

    let shield = CGMutablePath()
    shield.move(to: CGPoint(x: cx, y: shieldTop))
    shield.addLine(to: CGPoint(x: cx + shieldHalfW, y: shieldShoulderY))
    shield.addLine(to: CGPoint(x: cx + shieldHalfW, y: shieldCurveStartY))
    shield.addCurve(
        to: CGPoint(x: cx, y: shieldBottom),
        control1: CGPoint(x: cx + shieldHalfW, y: s * 0.34),
        control2: CGPoint(x: cx + s * 0.115, y: s * 0.255)
    )
    shield.addCurve(
        to: CGPoint(x: cx - shieldHalfW, y: shieldCurveStartY),
        control1: CGPoint(x: cx - s * 0.115, y: s * 0.255),
        control2: CGPoint(x: cx - shieldHalfW, y: s * 0.34)
    )
    shield.addLine(to: CGPoint(x: cx - shieldHalfW, y: shieldShoulderY))
    shield.closeSubpath()

    ctx.saveGState()
    if size >= 64 {
        ctx.setShadow(
            offset: CGSize(width: 0, height: -s * 0.014),
            blur: s * 0.028,
            color: NSColor(calibratedWhite: 0.0, alpha: 0.28).cgColor
        )
    }
    ctx.addPath(shield)
    let shieldGradColors = [
        NSColor(srgbRed: 1.0, green: 1.0, blue: 1.0, alpha: 0.98).cgColor,
        NSColor(srgbRed: 0.88, green: 0.95, blue: 0.97, alpha: 0.94).cgColor,
    ] as CFArray
    let shieldGrad = CGGradient(colorsSpace: colorSpace, colors: shieldGradColors, locations: [0.0, 1.0])!
    ctx.clip()
    ctx.drawLinearGradient(
        shieldGrad,
        start: CGPoint(x: cx, y: shieldTop),
        end: CGPoint(x: cx, y: shieldBottom),
        options: []
    )
    ctx.restoreGState()

    // Inner dark-teal tunnel shield cutout for crisp depth
    let scale: CGFloat = 0.72
    var t = CGAffineTransform.identity
    t = t.translatedBy(x: cx, y: s * 0.50)
    t = t.scaledBy(x: scale, y: scale)
    t = t.translatedBy(x: -cx, y: -s * 0.50)
    if let innerShield = shield.copy(using: &t) {
        ctx.saveGState()
        ctx.addPath(innerShield)
        ctx.clip()
        let innerGradColors = [
            NSColor(srgbRed: 0.075, green: 0.165, blue: 0.286, alpha: 1.0).cgColor,
            NSColor(srgbRed: 0.043, green: 0.345, blue: 0.325, alpha: 1.0).cgColor,
        ] as CFArray
        let innerGrad = CGGradient(colorsSpace: colorSpace, colors: innerGradColors, locations: [0.0, 1.0])!
        ctx.drawLinearGradient(
            innerGrad,
            start: CGPoint(x: cx, y: shieldTop),
            end: CGPoint(x: cx, y: shieldBottom),
            options: []
        )
        ctx.restoreGState()
    }

    // Glowing emerald tunnel nodes + lock core (#34D399)
    let emerald = NSColor(srgbRed: 0.204, green: 0.827, blue: 0.600, alpha: 1.0).cgColor
    let brightEmerald = NSColor(srgbRed: 0.655, green: 0.953, blue: 0.816, alpha: 1.0).cgColor

    let nodeY = s * 0.515
    let leftNode = CGPoint(x: cx - s * 0.092, y: nodeY - s * 0.015)
    let rightNode = CGPoint(x: cx + s * 0.092, y: nodeY - s * 0.015)
    let topNode = CGPoint(x: cx, y: nodeY + s * 0.082)
    let coreNode = CGPoint(x: cx, y: nodeY - s * 0.055)

    // Tunnel connection lines
    ctx.saveGState()
    ctx.setStrokeColor(emerald)
    ctx.setLineWidth(max(1.2, s * 0.022))
    ctx.setLineCap(.round)
    ctx.setLineJoin(.round)
    if size >= 64 {
        ctx.setShadow(offset: .zero, blur: s * 0.02, color: NSColor(srgbRed: 0.204, green: 0.827, blue: 0.600, alpha: 0.65).cgColor)
    }
    ctx.move(to: leftNode)
    ctx.addLine(to: topNode)
    ctx.addLine(to: rightNode)
    ctx.addLine(to: coreNode)
    ctx.closePath()
    ctx.strokePath()
    ctx.restoreGState()

    // Nodes
    let dotR = max(1.0, s * 0.032)
    let centerR = max(1.3, s * 0.042)
    for (pt, r, fill) in [
        (leftNode, dotR, emerald),
        (rightNode, dotR, emerald),
        (topNode, dotR, brightEmerald),
        (coreNode, centerR, brightEmerald),
    ] {
        ctx.saveGState()
        ctx.setFillColor(fill)
        ctx.fillEllipse(in: CGRect(x: pt.x - r, y: pt.y - r, width: r * 2, height: r * 2))
        ctx.restoreGState()
    }

    NSGraphicsContext.restoreGraphicsState()
    return rep
}

let entries: [(String, Int)] = [
    ("icon_16x16.png", 16),
    ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32),
    ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512),
    ("icon_512x512@2x.png", 1024),
]

for (filename, size) in entries {
    let rep = renderIcon(size: size)
    let png = rep.representation(using: .png, properties: [:])!
    try png.write(to: iconsetDir.appendingPathComponent(filename))
}

let proc = Process()
proc.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
proc.arguments = ["-c", "icns", iconsetDir.path, "-o", outputIcns.path]
try proc.run()
proc.waitUntilExit()
guard proc.terminationStatus == 0 else {
    fputs("iconutil failed with status \(proc.terminationStatus)\n", stderr)
    exit(1)
}
print("Generated \(outputIcns.path)")
