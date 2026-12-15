#!/usr/bin/env swift
import AppKit
import CoreGraphics
import Foundation

enum IconVariant {
    case darkA   // Scheme A: Split Layers (Dark mode)
    case lightD  // Scheme D: ONES Cobalt (Light mode)
}

func rgba(_ hex: UInt32, alpha: CGFloat = 1.0) -> CGColor {
    let r = CGFloat((hex >> 16) & 0xFF) / 255.0
    let g = CGFloat((hex >> 8) & 0xFF) / 255.0
    let b = CGFloat(hex & 0xFF) / 255.0
    return CGColor(colorSpace: CGColorSpace(name: CGColorSpace.sRGB)!, components: [r, g, b, alpha])!
}

func makeRoundedRect(_ rect: CGRect, radius: CGFloat) -> CGPath {
    CGPath(roundedRect: rect, cornerWidth: radius, cornerHeight: radius, transform: nil)
}

func drawDarkSchemeA(ctx: CGContext, cs: CGColorSpace, higMargin: Bool) {
    let squircleRect = CGRect(x: 12, y: 12, width: 232, height: 232)
    let squirclePath = makeRoundedRect(squircleRect, radius: 54)

    ctx.saveGState()
    if higMargin {
        ctx.setShadow(offset: CGSize(width: 0, height: -8), blur: 18, color: rgba(0x000000, alpha: 0.45))
    }
    ctx.addPath(squirclePath)
    ctx.setFillColor(rgba(0x161923))
    ctx.fillPath()
    ctx.restoreGState()

    ctx.saveGState()
    ctx.addPath(squirclePath)
    ctx.clip()
    let bgGrad = CGGradient(
        colorsSpace: cs,
        colors: [rgba(0x23293b), rgba(0x11141d)] as CFArray,
        locations: [0.0, 1.0]
    )!
    ctx.drawLinearGradient(bgGrad, start: CGPoint(x: 128, y: 12), end: CGPoint(x: 128, y: 244), options: [])
    ctx.restoreGState()

    ctx.saveGState()
    let rimPath = makeRoundedRect(CGRect(x: 13.25, y: 13.25, width: 229.5, height: 229.5), radius: 52.75)
    ctx.addPath(rimPath)
    ctx.setLineWidth(2.5)
    ctx.replacePathWithStrokedPath()
    ctx.clip()
    let rimGrad = CGGradient(
        colorsSpace: cs,
        colors: [rgba(0xffffff, alpha: 0.25), rgba(0xffffff, alpha: 0.04)] as CFArray,
        locations: [0.0, 1.0]
    )!
    ctx.drawLinearGradient(rimGrad, start: CGPoint(x: 128, y: 12), end: CGPoint(x: 128, y: 244), options: [])
    ctx.restoreGState()

    // Stacked batch cards
    ctx.saveGState()
    ctx.addPath(makeRoundedRect(CGRect(x: 64, y: 42, width: 128, height: 26), radius: 10))
    ctx.setFillColor(rgba(0x2d344a, alpha: 0.58))
    ctx.fillPath()

    ctx.addPath(makeRoundedRect(CGRect(x: 50, y: 54, width: 156, height: 28), radius: 12))
    ctx.setFillColor(rgba(0x343d58, alpha: 0.86))
    ctx.fillPath()
    ctx.restoreGState()

    // Front Split Diff Card
    let cardRect = CGRect(x: 38, y: 68, width: 180, height: 142)
    let cardPath = makeRoundedRect(cardRect, radius: 20)

    ctx.saveGState()
    ctx.setShadow(offset: CGSize(width: 0, height: -4), blur: 10, color: rgba(0x000000, alpha: 0.35))
    ctx.addPath(cardPath)
    ctx.setFillColor(rgba(0x181b25))
    ctx.fillPath()
    ctx.restoreGState()

    ctx.saveGState()
    ctx.addPath(makeRoundedRect(CGRect(x: 40, y: 70, width: 176, height: 138), radius: 18))
    ctx.clip()

    ctx.saveGState()
    ctx.clip(to: CGRect(x: 40, y: 70, width: 88, height: 138))
    let leftGrad = CGGradient(
        colorsSpace: cs,
        colors: [rgba(0x41212a), rgba(0x26161c)] as CFArray,
        locations: [0.0, 1.0]
    )!
    ctx.drawLinearGradient(leftGrad, start: CGPoint(x: 84, y: 70), end: CGPoint(x: 84, y: 208), options: [])
    ctx.restoreGState()

    ctx.saveGState()
    ctx.clip(to: CGRect(x: 128, y: 70, width: 88, height: 138))
    let rightGrad = CGGradient(
        colorsSpace: cs,
        colors: [rgba(0x1c3d2e), rgba(0x14261f)] as CFArray,
        locations: [0.0, 1.0]
    )!
    ctx.drawLinearGradient(rightGrad, start: CGPoint(x: 172, y: 70), end: CGPoint(x: 172, y: 208), options: [])
    ctx.restoreGState()

    ctx.saveGState()
    ctx.clip(to: CGRect(x: 126, y: 70, width: 4, height: 138))
    let divGrad = CGGradient(
        colorsSpace: cs,
        colors: [rgba(0x6ca4ff), rgba(0x3fb950)] as CFArray,
        locations: [0.0, 1.0]
    )!
    ctx.drawLinearGradient(divGrad, start: CGPoint(x: 128, y: 70), end: CGPoint(x: 128, y: 208), options: [])
    ctx.restoreGState()

    ctx.restoreGState()

    ctx.saveGState()
    ctx.addPath(cardPath)
    ctx.setStrokeColor(rgba(0x454f6e, alpha: 0.95))
    ctx.setLineWidth(2.6)
    ctx.strokePath()
    ctx.restoreGState()

    let leftBars: [(CGFloat, CGFloat, CGFloat, UInt32, CGFloat)] = [
        (96, 52, 9, 0x7d869e, 0.45),
        (117, 46, 11, 0xf47067, 1.0),
        (138, 56, 11, 0xf47067, 0.74),
        (160, 38, 9, 0x7d869e, 0.40),
        (179, 48, 9, 0x7d869e, 0.30),
    ]
    for (y, w, h, col, a) in leftBars {
        ctx.addPath(makeRoundedRect(CGRect(x: 56, y: y, width: w, height: h), radius: h / 2.0))
        ctx.setFillColor(rgba(col, alpha: a))
        ctx.fillPath()
    }

    let rightBars: [(CGFloat, CGFloat, CGFloat, UInt32, CGFloat)] = [
        (96, 52, 9, 0x7d869e, 0.45),
        (117, 58, 11, 0x4ac26b, 1.0),
        (138, 46, 11, 0x4ac26b, 1.0),
        (159, 52, 11, 0x4ac26b, 0.76),
        (180, 36, 9, 0x7d869e, 0.35),
    ]
    for (y, w, h, col, a) in rightBars {
        ctx.addPath(makeRoundedRect(CGRect(x: 144, y: y, width: w, height: h), radius: h / 2.0))
        ctx.setFillColor(rgba(col, alpha: a))
        ctx.fillPath()
    }
}

func drawLightSchemeD(ctx: CGContext, cs: CGColorSpace, higMargin: Bool) {
    let squircleRect = CGRect(x: 12, y: 12, width: 232, height: 232)
    let squirclePath = makeRoundedRect(squircleRect, radius: 54)

    ctx.saveGState()
    if higMargin {
        ctx.setShadow(offset: CGSize(width: 0, height: -8), blur: 18, color: rgba(0x0b1f4d, alpha: 0.38))
    }
    ctx.addPath(squirclePath)
    ctx.setFillColor(rgba(0x1b42a8))
    ctx.fillPath()
    ctx.restoreGState()

    // ONES Cobalt diagonal gradient
    ctx.saveGState()
    ctx.addPath(squirclePath)
    ctx.clip()
    let bgGrad = CGGradient(
        colorsSpace: cs,
        colors: [rgba(0x2b6ef6), rgba(0x1b42a8), rgba(0x112255)] as CFArray,
        locations: [0.0, 0.55, 1.0]
    )!
    ctx.drawLinearGradient(bgGrad, start: CGPoint(x: 12, y: 12), end: CGPoint(x: 244, y: 244), options: [])
    ctx.restoreGState()

    // Rim highlight
    ctx.saveGState()
    let rimPath = makeRoundedRect(CGRect(x: 13.25, y: 13.25, width: 229.5, height: 229.5), radius: 52.75)
    ctx.addPath(rimPath)
    ctx.setStrokeColor(rgba(0xffffff, alpha: 0.28))
    ctx.setLineWidth(2.4)
    ctx.strokePath()
    ctx.restoreGState()

    // Stacked top repo tabs
    ctx.saveGState()
    ctx.addPath(makeRoundedRect(CGRect(x: 66, y: 46, width: 124, height: 22), radius: 9))
    ctx.setFillColor(rgba(0xffffff, alpha: 0.24))
    ctx.fillPath()

    ctx.addPath(makeRoundedRect(CGRect(x: 52, y: 58, width: 152, height: 24), radius: 10))
    ctx.setFillColor(rgba(0xffffff, alpha: 0.36))
    ctx.fillPath()
    ctx.restoreGState()

    // Two crisp frosted white side-by-side panes
    let leftPane = makeRoundedRect(CGRect(x: 42, y: 72, width: 80, height: 134), radius: 15)
    let rightPane = makeRoundedRect(CGRect(x: 134, y: 72, width: 80, height: 134), radius: 15)

    ctx.saveGState()
    ctx.setShadow(offset: CGSize(width: 0, height: -4), blur: 10, color: rgba(0x0a193d, alpha: 0.30))
    ctx.addPath(leftPane)
    ctx.setFillColor(rgba(0xffffff, alpha: 0.95))
    ctx.fillPath()
    ctx.addPath(rightPane)
    ctx.setFillColor(rgba(0xffffff, alpha: 0.95))
    ctx.fillPath()
    ctx.restoreGState()

    // Left pane diff bars (coral deleted)
    let leftBars: [(CGFloat, CGFloat, CGFloat, UInt32)] = [
        (96, 46, 9, 0xcbd5e1),
        (116, 52, 12, 0xef4444),
        (137, 40, 12, 0xfca5a5),
        (159, 48, 9, 0xcbd5e1),
        (177, 34, 9, 0xe2e8f0),
    ]
    for (y, w, h, col) in leftBars {
        ctx.addPath(makeRoundedRect(CGRect(x: 56, y: y, width: w, height: h), radius: h / 2.0))
        ctx.setFillColor(rgba(col))
        ctx.fillPath()
    }

    // Right pane diff bars (emerald added)
    let rightBars: [(CGFloat, CGFloat, CGFloat, UInt32)] = [
        (96, 46, 9, 0xcbd5e1),
        (116, 52, 12, 0x22c55e),
        (137, 48, 12, 0x22c55e),
        (158, 38, 12, 0x86efac),
        (179, 44, 9, 0xcbd5e1),
    ]
    for (y, w, h, col) in rightBars {
        ctx.addPath(makeRoundedRect(CGRect(x: 148, y: y, width: w, height: h), radius: h / 2.0))
        ctx.setFillColor(rgba(col))
        ctx.fillPath()
    }
}

func renderIcon(variant: IconVariant, size: Int, higMargin: Bool, to url: URL) {
    let cs = CGColorSpace(name: CGColorSpace.sRGB)!
    guard let ctx = CGContext(
        data: nil,
        width: size,
        height: size,
        bitsPerComponent: 8,
        bytesPerRow: 0,
        space: cs,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ) else {
        fatalError("Failed to create CGContext")
    }

    let s = CGFloat(size)
    ctx.translateBy(x: 0, y: s)
    ctx.scaleBy(x: 1, y: -1)
    ctx.setAllowsAntialiasing(true)
    ctx.setShouldAntialias(true)

    let scale: CGFloat
    let offset: CGFloat
    if higMargin {
        let margin = s * (100.0 / 1024.0)
        scale = (s - margin * 2.0) / 232.0
        offset = margin - 12.0 * scale
    } else {
        scale = s / 236.0
        offset = (s - 232.0 * scale) / 2.0 - 12.0 * scale
    }

    ctx.translateBy(x: offset, y: offset)
    ctx.scaleBy(x: scale, y: scale)

    switch variant {
    case .darkA: drawDarkSchemeA(ctx: ctx, cs: cs, higMargin: higMargin)
    case .lightD: drawLightSchemeD(ctx: ctx, cs: cs, higMargin: higMargin)
    }

    guard let cgImage = ctx.makeImage() else { fatalError("Failed to make CGImage") }
    let rep = NSBitmapImageRep(cgImage: cgImage)
    guard let pngData = rep.representation(using: .png, properties: [:]) else {
        fatalError("Failed to encode PNG")
    }
    try! pngData.write(to: url)
}

func runTool(_ path: String, _ args: [String]) {
    let proc = Process()
    proc.executableURL = URL(fileURLWithPath: path)
    proc.arguments = args
    try! proc.run()
    proc.waitUntilExit()
    if proc.terminationStatus != 0 {
        fatalError("\(path) failed with status \(proc.terminationStatus)")
    }
}

let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
let assetsDir = root.appendingPathComponent("assets")
try? FileManager.default.createDirectory(at: assetsDir, withIntermediateDirectories: true)

// 1. Export both Dark (Scheme A) & Light (Scheme D) standalone 1024px PNGs and 128px titlebar logos
renderIcon(variant: .darkA, size: 1024, higMargin: true, to: assetsDir.appendingPathComponent("app-icon-dark.png"))
renderIcon(variant: .darkA, size: 128, higMargin: false, to: assetsDir.appendingPathComponent("app-logo-dark.png"))
renderIcon(variant: .lightD, size: 1024, higMargin: true, to: assetsDir.appendingPathComponent("app-icon-light.png"))
renderIcon(variant: .lightD, size: 128, higMargin: false, to: assetsDir.appendingPathComponent("app-logo-light.png"))

// Keep default app-icon.png / app-logo.png pointing to Dark A for convenience
renderIcon(variant: .darkA, size: 1024, higMargin: true, to: assetsDir.appendingPathComponent("app-icon.png"))
renderIcon(variant: .darkA, size: 128, higMargin: false, to: assetsDir.appendingPathComponent("app-logo.png"))

// 2. Build macOS Adaptive Asset Catalog (Any/Light = Scheme D, Dark = Scheme A) -> Assets.car + AppIcon.icns
let tmpRoot = FileManager.default.temporaryDirectory.appendingPathComponent("BatchDiffXcassets")
let xcassets = tmpRoot.appendingPathComponent("Assets.xcassets")
let appiconset = xcassets.appendingPathComponent("AppIcon.appiconset")
let compiledDir = tmpRoot.appendingPathComponent("compiled")

try? FileManager.default.removeItem(at: tmpRoot)
try! FileManager.default.createDirectory(at: appiconset, withIntermediateDirectories: true)
try! FileManager.default.createDirectory(at: compiledDir, withIntermediateDirectories: true)

let rootContents = """
{
  "info": { "author": "xcode", "version": 1 }
}
"""
try! rootContents.write(to: xcassets.appendingPathComponent("Contents.json"), atomically: true, encoding: .utf8)

let specs: [(String, Int, String)] = [
    ("16x16", 16, "1x"),
    ("16x16", 32, "2x"),
    ("32x32", 32, "1x"),
    ("32x32", 64, "2x"),
    ("128x128", 128, "1x"),
    ("128x128", 256, "2x"),
    ("256x256", 256, "1x"),
    ("256x256", 512, "2x"),
    ("512x512", 512, "1x"),
    ("512x512", 1024, "2x"),
]

var imagesJson: [[String: Any]] = []
for (pt, px, scale) in specs {
    // Light / Default -> Scheme D
    let lightFile = "icon_\(pt)@\(scale)_light.png"
    renderIcon(variant: .lightD, size: px, higMargin: true, to: appiconset.appendingPathComponent(lightFile))
    imagesJson.append([
        "filename": lightFile,
        "idiom": "mac",
        "scale": scale,
        "size": pt,
    ])

    // Dark -> Scheme A
    let darkFile = "icon_\(pt)@\(scale)_dark.png"
    renderIcon(variant: .darkA, size: px, higMargin: true, to: appiconset.appendingPathComponent(darkFile))
    imagesJson.append([
        "appearances": [
            ["appearance": "luminosity", "value": "dark"]
        ],
        "filename": darkFile,
        "idiom": "mac",
        "scale": scale,
        "size": pt,
    ])
}

let catalogObj: [String: Any] = [
    "images": imagesJson,
    "info": ["author": "xcode", "version": 1],
]
let catalogData = try! JSONSerialization.data(withJSONObject: catalogObj, options: [.prettyPrinted, .sortedKeys])
try! catalogData.write(to: appiconset.appendingPathComponent("Contents.json"))

// Compile Assets.car + AppIcon.icns via actool
let plistOut = tmpRoot.appendingPathComponent("assetcatalog_generated_info.plist")
runTool("/usr/bin/xcrun", [
    "actool",
    xcassets.path,
    "--compile", compiledDir.path,
    "--platform", "macosx",
    "--minimum-deployment-target", "13.0",
    "--app-icon", "AppIcon",
    "--output-partial-info-plist", plistOut.path,
])

let fm = FileManager.default
for name in ["Assets.car", "AppIcon.icns"] {
    let src = compiledDir.appendingPathComponent(name)
    let dst = assetsDir.appendingPathComponent(name)
    if fm.fileExists(atPath: src.path) {
        try? fm.removeItem(at: dst)
        try! fm.copyItem(at: src, to: dst)
    }
}

try? fm.removeItem(at: tmpRoot)
print("Built adaptive macOS icon catalog: Assets.car (Light=D, Dark=A) + AppIcon.icns + light/dark PNGs")
