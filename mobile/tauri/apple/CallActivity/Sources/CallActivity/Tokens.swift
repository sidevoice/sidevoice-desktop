import CoreText
import SwiftUI

// The visual tokens (HANDOVER §2; the numbers are spec/GEOMETRY.md's, from the gallery). The island is always dark; the
// Lock Screen card follows the system's appearance.

extension Color {
    init(hex: UInt32, alpha: Double = 1) {
        self.init(
            .sRGB,
            red: Double((hex >> 16) & 0xff) / 255,
            green: Double((hex >> 8) & 0xff) / 255,
            blue: Double(hex & 0xff) / 255,
            opacity: alpha)
    }
}

/// A state's two colours, the app's own (sidevoice-web, ui/styles/tokens.css): `icon`, what its icon is drawn in, and `light`, the
/// light the app's stage puts round the creature for it (the tile's glow, the minimal's ring, the keyline, the dot beside the
/// words). They differ only in the person's turn, whose icon is the app's pill (violet) under the stage's green light. The words
/// are never tinted, as in the app.
struct Tone {
    var icon: Color
    var light: Color

    /// Light: the app's colour, but for the two that would not reach 3:1 on a light card where the icon stands alone: can't
    /// receive (#e0a82e, 1.9:1) takes the app's warning ink, idle (#b9b3c4, 1.9:1) the offline grey.
    static func of(_ phase: CallState.Phase, dark: Bool) -> Tone {
        switch phase {
        case .listening, .transcribing, .said:
            return Tone(icon: Palette(dark: dark).pillInk, light: Color(hex: dark ? 0x82d3b0 : 0x2fb67c))
        case .speaking:
            return Tone(Color(hex: dark ? 0x8bb9fe : 0x3d8bfd))
        case .working:
            return Tone(Color(hex: dark ? 0xa695e8 : 0x6b4fd8))
        case .holding:
            return Tone(icon: Color(hex: dark ? 0xeccb82 : 0x9d5000), light: Color(hex: dark ? 0xeccb82 : 0xe0a82e))
        case .idle:
            return Tone(icon: Color(hex: dark ? 0xb9b3c4 : 0x8a8594), light: Color(hex: 0xb9b3c4))
        case .offline:
            return Tone(Color(hex: 0x8a8594))
        }
    }

    init(icon: Color, light: Color) {
        self.icon = icon
        self.light = light
    }

    init(_ both: Color) {
        self.init(icon: both, light: both)
    }
}

/// The light or dark palette of a presentation.
struct Palette {
    var dark: Bool
    var text: Color { dark ? Color(hex: 0xfafafa) : Color(hex: 0x1b1d24) }
    var text2: Color { dark ? Color(hex: 0xb8b8c0) : Color(hex: 0x545766) }
    var text3: Color { dark ? Color(hex: 0x93939c) : Color(hex: 0x686b7a) }
    /// The neutral button's fill.
    var button: Color { dark ? Color(hex: 0xffffff, alpha: 0.13) : Color(hex: 0x1b1d24, alpha: 0.08) }
    /// The creature tile's background.
    var tile: Color { dark ? Color(hex: 0x2f2741) : Color(hex: 0xece4f7) }

    /// Mute while the mic is off (the app's: `--sv-danger-soft`, `--sv-danger`).
    var mutedFill: Color { dark ? Color(hex: 0x3a1a18) : Color(hex: 0xfbebee) }
    var mutedInk: Color { dark ? Color(hex: 0xffb4ab) : Color(hex: 0xbc2d46) }
    /// The person's pill (the app's: `--sv-accent-soft`, `--sv-accent-text`).
    var pill: Color { dark ? Color(hex: 0x2b2645) : Color(hex: 0xeae7f6) }
    var pillInk: Color { dark ? Color(hex: 0xc9bcf7) : Color(hex: 0x5b3db5) }

    static let island = Palette(dark: true)
}

enum Ink {
    /// Hang up (the app's `--sv-hang-up`).
    static let hangUp = Color(hex: 0xe5475d)
    /// The mic muted (the app's `--sv-state-muted-solid`): the badge on the face.
    static let muted = Color(hex: 0xe5484d)
    /// The compact island's mic-off glyph (the app's dark `--sv-state-muted`).
    static let micOffGlyph = Color(hex: 0xef9194)
}

/// DM Sans (OFL), bundled: the variable font, at the gallery's weights (400, 550, 600, 650, 700) and its optical size.
public enum DMSans {
    static let registered: Bool = {
        guard let url = Bundle.module.url(forResource: "DMSans", withExtension: "ttf") else { return false }
        return CTFontManagerRegisterFontsForURL(url as CFURL, .process, nil)
    }()

    /// The font's PostScript name (its default instance).
    static let name = "DMSans-9ptRegular"

    /// DM Sans at `size` pt and the variable weight `weight` (100–1000). The optical size follows the size, as the gallery's
    /// browser does (`font-optical-sizing: auto`).
    static func font(_ size: CGFloat, _ weight: CGFloat) -> Font {
        Font(ctFont(size, weight))
    }

    /// The same, as CoreText's font (to break lines as SwiftUI will draw them).
    static func ctFont(_ size: CGFloat, _ weight: CGFloat) -> CTFont {
        _ = registered
        let axes: [NSNumber: NSNumber] = [
            NSNumber(value: 0x7767_6874): NSNumber(value: Double(weight)),  // 'wght'
            NSNumber(value: 0x6f70_737a): NSNumber(value: Double(min(max(size, 9), 40))),  // 'opsz'
        ]
        let attributes: [CFString: Any] = [kCTFontNameAttribute: name, kCTFontVariationAttribute: axes]
        let descriptor = CTFontDescriptorCreateWithAttributes(attributes as CFDictionary)
        return CTFontCreateWithFontDescriptor(descriptor, size, nil)
    }
}

extension View {
    /// One line of text in the gallery's line box (`size`/`lineHeight`, CSS centres the glyphs in it), ending in an ellipsis.
    func line(_ lineHeight: CGFloat) -> some View {
        lineLimit(1).truncationMode(.tail).frame(height: lineHeight)
    }
}
