// How blurred is the middle of a screenshot (#1054)? Reads a PNG and prints the stripes' contrast there:
// the mean horizontal change of (red - blue) per pixel, over the middle tenth, plus the mean colour.
// Usage: swift glass-measure.swift shot.png
import Cocoa

let url = URL(fileURLWithPath: CommandLine.arguments[1])
guard let src = CGImageSourceCreateWithURL(url as CFURL, nil), let img = CGImageSourceCreateImageAtIndex(src, 0, nil) else {
    print("error: cannot read \(url.path)"); exit(2)
}
let w = img.width, h = img.height
var data = [UInt8](repeating: 0, count: w * h * 4)
let ctx = CGContext(data: &data, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                    space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
ctx.draw(img, in: CGRect(x: 0, y: 0, width: w, height: h))
let x0 = w * 9 / 20, x1 = w * 11 / 20, y0 = h * 9 / 20, y1 = h * 11 / 20
var change = 0.0, n = 0.0, r = 0.0, g = 0.0, b = 0.0
for y in y0..<y1 {
    for x in x0..<(x1 - 1) {
        let i = (y * w + x) * 4, j = i + 4
        let d1 = Double(data[i]) - Double(data[i + 2]), d2 = Double(data[j]) - Double(data[j + 2])
        change += abs(d1 - d2)
        r += Double(data[i]); g += Double(data[i + 1]); b += Double(data[i + 2])
        n += 1
    }
}
print(String(format: "stripe_change=%.2f mean_rgb=%.0f,%.0f,%.0f size=%dx%d", change / n, r / n, g / n, b / n, w, h))
