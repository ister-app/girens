import ImageIO
import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

/// Decoded pictures, by file and the size they were read for.
private let pictures: NSCache<NSString, PlatformImage> = {
    let cache = NSCache<NSString, PlatformImage>()
    // A fifth of the memory of the device at most, and never more than 256 MB.
    cache.totalCostLimit = Int(min(ProcessInfo.processInfo.physicalMemory / 5, 256 << 20))
    return cache
}()

/// The file each picture was last found in, by what was asked: to show it
/// at once the next time.
@MainActor private var files: [String: String] = [:]

/// Pictures made of BlurHashes, by hash.
private let blurs = NSCache<NSString, PlatformImage>()

/// Reads the picture in `file`, upright, no larger than about twice
/// `pixels` on its long side: a photo as the camera made it would not fit
/// in memory many times.
private func decoded(_ file: String, pixels: CGFloat) -> PlatformImage? {
    let url = URL(fileURLWithPath: file)
    guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
    let options: [CFString: Any] = [
        kCGImageSourceCreateThumbnailFromImageAlways: true,
        // Turned as the camera noted it.
        kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceShouldCacheImmediately: true,
        kCGImageSourceThumbnailMaxPixelSize: max(64, pixels * 2),
    ]
    guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else {
        return nil
    }
    return PlatformImage(cgImage: image)
}

/// The picture of an item: its cover, or with `art` the wide picture behind
/// it, with `still` the one of an episode itself and not of its series.
/// Until it is there its colours are shown, when the server told them.
struct Cover: View {
    let item: Item
    var art = false
    var still = false

    var body: some View {
        if art, let key = item.art {
            Picture(id: item.id, key: key, blur: item.artBlur)
        } else if still, let key = item.still {
            Picture(id: item.id, key: key, blur: item.stillBlur)
        } else {
            Picture(id: item.id, key: item.cover, blur: item.coverBlur)
        }
    }
}

/// The picture `key` of whatever the server knows as `id`: an item, or
/// someone of its cast. `blur` is a BlurHash of it. The server is asked for
/// no more than is painted. It fills the frame it is given: set one, or an
/// `aspectRatio`, and clip it.
struct Picture: View {
    let id: String
    let key: String?
    var blur: String?

    var body: some View {
        FetchedPicture(key: key.map { "\(id)|\($0)" }, blur: blur) { size in
            guard let key else { return nil }
            return try await bridge.cover(
                item: id, picture: key, width: UInt32(size.width), height: UInt32(size.height)
            )
        }
    }
}

/// A picture the core fetches into a file: `fetch` gives the file for the
/// size in pixels it is painted at. `key` names the picture (nothing shows
/// without one); `blur` is a BlurHash of it, shown until the picture is
/// there. With `fit` the whole picture shows rather than filling the
/// frame; `plain` leaves out what is painted behind it.
struct FetchedPicture: View {
    let key: String?
    var blur: String?
    var fit = false
    var plain = false
    let fetch: (CGSize) async throws -> String?

    @Environment(\.displayScale) private var scale
    @State private var image: PlatformImage?
    @State private var colours: PlatformImage?
    /// What `image` is the picture of.
    @State private var shownKey: String?

    private struct Asked: Hashable {
        var key: String?
        var width: Int
        var height: Int
    }

    var body: some View {
        GeometryReader { space in
            let pixels = CGSize(
                width: (space.size.width * scale).rounded(), height: (space.size.height * scale).rounded()
            )
            ZStack {
                if !plain {
                    Color(.secondarySystemFill)
                    if let colours, image == nil || shownKey != key {
                        Image(uiImage: colours).resizable()
                    }
                }
                if let image, shownKey == key {
                    Image(uiImage: image)
                        .resizable()
                        .aspectRatio(contentMode: fit ? .fit : .fill)
                        .frame(width: space.size.width, height: space.size.height)
                        .clipped()
                        .transition(.opacity)
                }
            }
            .frame(width: space.size.width, height: space.size.height)
            .task(id: Asked(key: key, width: Int(pixels.width), height: Int(pixels.height))) {
                await load(pixels)
            }
        }
    }

    private func load(_ pixels: CGSize) async {
        guard let key, pixels.width > 0, pixels.height > 0 else {
            image = nil
            shownKey = nil
            return
        }
        let asked = "\(key)|\(Int(pixels.width))x\(Int(pixels.height))"
        let long = max(pixels.width, pixels.height)
        if let file = files[asked], let known = pictures.object(forKey: "\(file)|\(Int(long))" as NSString) {
            image = known
            shownKey = key
            return
        }
        if shownKey != key {
            image = nil
        }
        if let blur, !plain, colours == nil {
            colours = await Task.detached(priority: .utility) { blurred(blur) }.value
        }
        guard let file = try? await fetch(pixels), !Task.isCancelled else { return }
        files[asked] = file
        let name = "\(file)|\(Int(long))" as NSString
        var fetched = pictures.object(forKey: name)
        if fetched == nil {
            fetched = await Task.detached(priority: .userInitiated) { decoded(file, pixels: long) }.value
            if let fetched {
                let size = fetched.size
                pictures.setObject(fetched, forKey: name, cost: Int(size.width * size.height * 4))
            }
        }
        guard let fetched, !Task.isCancelled else { return }
        withAnimation(.easeOut(duration: 0.22)) {
            image = fetched
            shownKey = key
        }
    }
}

// MARK: BlurHash

private let digits = Array(
    "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz#$%*+,-.:;=?@[]^_{|}~".utf8
)

private func base83(_ text: [UInt8], _ from: Int, _ until: Int) -> Int? {
    var value = 0
    for index in from..<until {
        guard let digit = digits.firstIndex(of: text[index]) else { return nil }
        value = value * 83 + digit
    }
    return value
}

private func linear(_ value: Int) -> Float {
    let part = Float(value) / 255
    return part <= 0.04045 ? part / 12.92 : pow((part + 0.055) / 1.055, 2.4)
}

private func srgb(_ value: Float) -> UInt8 {
    let part = min(1, max(0, value))
    let out = part <= 0.0031308 ? part * 12.92 : 1.055 * pow(part, 1 / 2.4) - 0.055
    return UInt8(min(255, max(0, Int(out * 255 + 0.5))))
}

private func signedSquare(_ value: Float) -> Float {
    value < 0 ? -(value * value) : value * value
}

/// The small picture a BlurHash stands for (https://blurha.sh): a few waves
/// of colour, stretched over the place of the real picture. `nil` when the
/// text is not one.
private func blurred(_ hash: String) -> PlatformImage? {
    if let known = blurs.object(forKey: hash as NSString) {
        return known
    }
    let text = Array(hash.utf8)
    guard text.count >= 6, let sizes = base83(text, 0, 1) else { return nil }
    let across = sizes % 9 + 1
    let down = sizes / 9 + 1
    guard text.count == 4 + 2 * across * down, let most = base83(text, 1, 2) else { return nil }
    let strongest = Float(most + 1) / 166
    var waves: [[Float]] = []
    for index in 0..<(across * down) {
        if index == 0 {
            guard let colour = base83(text, 2, 6) else { return nil }
            waves.append([linear(colour >> 16), linear(colour >> 8 & 255), linear(colour & 255)])
        } else {
            guard let value = base83(text, 4 + index * 2, 6 + index * 2) else { return nil }
            waves.append([
                signedSquare(Float(value / (19 * 19) - 9) / 9) * strongest,
                signedSquare(Float(value / 19 % 19 - 9) / 9) * strongest,
                signedSquare(Float(value % 19 - 9) / 9) * strongest,
            ])
        }
    }
    let width = 32
    let height = 32
    var pixels = [UInt8](repeating: 255, count: width * height * 4)
    for y in 0..<height {
        for x in 0..<width {
            var red: Float = 0
            var green: Float = 0
            var blue: Float = 0
            for j in 0..<down {
                for i in 0..<across {
                    let weight = cos(Float.pi * Float(x * i) / Float(width))
                        * cos(Float.pi * Float(y * j) / Float(height))
                    let wave = waves[i + j * across]
                    red += wave[0] * weight
                    green += wave[1] * weight
                    blue += wave[2] * weight
                }
            }
            let at = (x + y * width) * 4
            pixels[at] = srgb(red)
            pixels[at + 1] = srgb(green)
            pixels[at + 2] = srgb(blue)
        }
    }
    guard let provider = CGDataProvider(data: Data(pixels) as CFData),
          let image = CGImage(
              width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
              bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(),
              bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
              provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent
          ) else {
        return nil
    }
    let made = PlatformImage(cgImage: image)
    blurs.setObject(made, forKey: hash as NSString)
    return made
}
