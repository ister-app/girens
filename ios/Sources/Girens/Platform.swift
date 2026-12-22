import SwiftUI

// What differs between the iPhone and the Mac, in one place: the pages are
// written once and ask here for what the two name differently.

/// A folder of the app for what it keeps or for what it can fetch again. An
/// iPhone gives every app folders of its own; on a Mac they are shared, and
/// the app takes one in them under its name.
func ownFolder(_ kind: FileManager.SearchPathDirectory) -> URL {
    let shared = FileManager.default.urls(for: kind, in: .userDomainMask)[0]
    #if os(macOS)
    let own = shared.appendingPathComponent("nl.g4d.Girens")
    try? FileManager.default.createDirectory(at: own, withIntermediateDirectories: true)
    return own
    #else
    return shared
    #endif
}

/// Where the texts of the app are. In an application for the Mac they are
/// among its resources, where the system looks for what an app is made of.
let texts: Bundle = {
    #if os(macOS)
    if let inside = Bundle.main.resourceURL?.appendingPathComponent("Girens_Girens.bundle"),
       let bundle = Bundle(url: inside) {
        return bundle
    }
    #endif
    return .module
}()

#if os(macOS)
import AppKit
import IOKit.pwr_mgt

/// A picture as the system holds it.
typealias PlatformImage = NSImage

extension NSImage {
    convenience init(cgImage: CGImage) {
        self.init(cgImage: cgImage, size: NSSize(width: cgImage.width, height: cgImage.height))
    }

    var cgImage: CGImage? { cgImage(forProposedRect: nil, context: nil, hints: nil) }
}

extension Image {
    init(uiImage: NSImage) { self.init(nsImage: uiImage) }
}

extension Color {
    /// The colour of a page and of what is written on it.
    static let pageBackground = Color(nsColor: .windowBackgroundColor)
    static let pageText = Color(nsColor: .labelColor)
    static let secondPageBackground = Color(nsColor: .controlBackgroundColor)

    /// One colour on a dark page and another on a light one.
    init(dark: (Double, Double, Double), light: (Double, Double, Double)) {
        self.init(nsColor: NSColor(name: nil) { appearance in
            let (red, green, blue) =
                appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? dark : light
            return NSColor(red: red, green: green, blue: blue, alpha: 1)
        })
    }
}

// The greys of an iPhone that a Mac calls otherwise.
extension NSColor {
    static var separator: NSColor { .separatorColor }
    static var tertiaryLabel: NSColor { .tertiaryLabelColor }
    static var systemGray3: NSColor { .systemGray }
    static var secondarySystemGroupedBackground: NSColor { .controlBackgroundColor }
}

/// What the user calls this computer.
@MainActor
var deviceName: String { Host.current().localizedName ?? "Mac" }

/// Keeps the screen on while a film plays or photos pass by.
@MainActor
enum Awake {
    private static var held: IOPMAssertionID = 0
    private static var holding = false

    static func keep(_ on: Bool) {
        guard on != holding else { return }
        if on {
            holding = IOPMAssertionCreateWithName(
                kIOPMAssertionTypePreventUserIdleDisplaySleep as CFString,
                IOPMAssertionLevel(kIOPMAssertionLevelOn),
                "Girens plays" as CFString,
                &held
            ) == kIOReturnSuccess
        } else {
            IOPMAssertionRelease(held)
            holding = false
        }
    }
}

/// Opens an address in the browser of the user.
@MainActor
func openOutside(_ url: URL) { NSWorkspace.shared.open(url) }

// What only an iPhone has to be told; a Mac has no bar or keyboard to say
// it about.
enum TitleDisplayMode { case automatic, inline, large }
enum KeyboardKind {
    case `default`, URL, emailAddress, numberPad, decimalPad, asciiCapable, webSearch, numbersAndPunctuation
}
enum Capitals { case never, words, sentences, characters }

extension View {
    func navigationBarTitleDisplayMode(_ mode: TitleDisplayMode) -> some View { self }
    func keyboardType(_ kind: KeyboardKind) -> some View { self }
    func textInputAutocapitalization(_ capitals: Capitals?) -> some View { self }
    func statusBarHidden(_ hidden: Bool = true) -> some View { self }
}

private struct SheetSize: ViewModifier {
    func body(content: Content) -> some View {
        content.frame(minWidth: 460, idealWidth: 520, minHeight: 420, idealHeight: 560)
    }
}

extension ToolbarItemPlacement {
    static var topBarTrailing: ToolbarItemPlacement { .primaryAction }
    static var topBarLeading: ToolbarItemPlacement { .navigation }
    /// Under the page on an iPhone; a Mac has one bar, at the top.
    static var belowPage: ToolbarItemPlacement { .automatic }
}

extension SearchFieldPlacement {
    /// Always in sight under the title on an iPhone; in the bar of a Mac.
    static var underTitle: SearchFieldPlacement { .automatic }
}

extension View {
    /// A sheet of a size that fits a list or a form: a Mac makes a sheet as
    /// small as what is in it lets it.
    func sizedSheet<Content: View>(
        isPresented: Binding<Bool>, onDismiss: (() -> Void)? = nil, @ViewBuilder content: @escaping () -> Content
    ) -> some View {
        sheet(isPresented: isPresented, onDismiss: onDismiss) { content().modifier(SheetSize()) }
    }

    func sizedSheet<Item: Identifiable, Content: View>(
        item: Binding<Item?>, onDismiss: (() -> Void)? = nil, @ViewBuilder content: @escaping (Item) -> Content
    ) -> some View {
        sheet(item: item, onDismiss: onDismiss) { content($0).modifier(SheetSize()) }
    }

    /// Shows `cover` over the whole window while `shown` is set: a film, a
    /// photo or a book, with nothing of the app around it.
    func covered<Cover: View>(
        _ shown: Binding<Bool>, backed: Bool = true, @ViewBuilder by cover: @escaping () -> Cover
    ) -> some View {
        // Only the cover fades: an animation on all of the window would
        // have the pages under it move through each other as it closes.
        overlay {
            ZStack {
                if shown.wrappedValue {
                    cover()
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        // Without it the pages show where the cover is dragged away from.
                        .background(backed ? Color.pageBackground : Color.clear)
                        .transition(.opacity)
                }
            }
            .animation(.easeInOut(duration: 0.2), value: shown.wrappedValue)
        }
    }
}
#else
import UIKit

typealias PlatformImage = UIImage

extension Color {
    static let pageBackground = Color(.systemBackground)
    static let pageText = Color(.label)
    static let secondPageBackground = Color(.secondarySystemBackground)

    init(dark: (Double, Double, Double), light: (Double, Double, Double)) {
        self.init(UIColor { traits in
            let (red, green, blue) = traits.userInterfaceStyle == .dark ? dark : light
            return UIColor(red: red, green: green, blue: blue, alpha: 1)
        })
    }
}

@MainActor
var deviceName: String { UIDevice.current.name }

@MainActor
enum Awake {
    static func keep(_ on: Bool) { UIApplication.shared.isIdleTimerDisabled = on }
}

@MainActor
func openOutside(_ url: URL) { UIApplication.shared.open(url) }

extension ToolbarItemPlacement {
    static var belowPage: ToolbarItemPlacement { .bottomBar }
}

extension SearchFieldPlacement {
    static var underTitle: SearchFieldPlacement { .navigationBarDrawer(displayMode: .always) }
}

extension View {
    func sizedSheet<Content: View>(
        isPresented: Binding<Bool>, onDismiss: (() -> Void)? = nil, @ViewBuilder content: @escaping () -> Content
    ) -> some View {
        sheet(isPresented: isPresented, onDismiss: onDismiss, content: content)
    }

    func sizedSheet<Item: Identifiable, Content: View>(
        item: Binding<Item?>, onDismiss: (() -> Void)? = nil, @ViewBuilder content: @escaping (Item) -> Content
    ) -> some View {
        sheet(item: item, onDismiss: onDismiss, content: content)
    }

    /// Shows `cover` over the whole screen while `shown` is set.
    func covered<Cover: View>(
        _ shown: Binding<Bool>, backed: Bool = true, @ViewBuilder by cover: @escaping () -> Cover
    ) -> some View {
        // On a view of its own: one view presents one thing.
        background { Color.clear.fullScreenCover(isPresented: shown, content: cover) }
    }
}
#endif

/// Settings with what belongs to them under each other: a list on an
/// iPhone, and on a Mac a form in groups as the settings of the system are.
struct SettingsList<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        #if os(macOS)
        Form { content }
        #else
        List { content }
        #endif
    }
}
