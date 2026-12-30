import SwiftUI
import UIKit
import os

// The pieces the presentations share: the creature in its slots, the state's glyphs, your voice's bars, the stack.

/// A creature's still from the stills folder. One that has not arrived (not named, not kept, no App Group, does not decode)
/// is never an empty slot (D-LA-STILL-FALLBACK): the Sidevoice mark, white, on the slot's own ground. `overflow` lets a
/// big accessory stand out of the slot, by the still's `k`; the mark never does.
@available(iOS 16.1, *)
struct Still: View {
    /// The ground a missing still's mark sits on: the tile's own (the tile draws it, the mark is 56 % of the slot), or a
    /// `#2f2741` disc (the compact, the minimal and the stack's faces, the mark at 60 %).
    enum Ground { case tile, disc }

    var creature: CallState.Creature?
    var grey = false
    var ground = Ground.tile
    var overflow = false
    /// The slot's side, in points: the still is drawn from a copy scaled down to it (`CallStills.image(_:side:)`).
    var side: CGFloat

    @ViewBuilder var body: some View {
        if let file = creature?.file, let image = CallStills.image(file, side: side * (overflow ? creature?.k ?? 1 : 1)) {
            let still = Image(uiImage: image).resizable().interpolation(.high).scaledToFit()
            let drawn = grey
                // Offline: the gallery's `grayscale(1) brightness(.85)` at 70 %.
                ? AnyView(still.grayscale(1).colorMultiply(Color(white: 0.85)).opacity(0.7))
                : AnyView(still)
            if overflow {
                drawn.scaleEffect(creature?.k ?? 1, anchor: UnitPoint(x: 0.5, y: 0.96))
            } else {
                drawn
            }
        } else {
            let _ = CallStills.missing(creature)
            GeometryReader { box in
                ZStack {
                    if ground == .disc {
                        Circle().fill(Color(hex: 0x2f2741))
                    }
                    SidevoiceMark()
                        .frame(width: box.size.width * (ground == .disc ? 0.6 : 0.56))
                        .opacity(grey ? 0.7 : 1)
                }
                .frame(width: box.size.width, height: box.size.height)
            }
        }
    }
}

/// The Sidevoice mark (assets/brand/sidevoice-mark-white.svg): five rounded bars on a 24 grid, white, the fourth at 45 %.
struct SidevoiceMark: View {
    private static let bars: [(x: CGFloat, y: CGFloat, height: CGFloat, opacity: Double)] = [
        (1.5, 9, 6, 1), (6, 6, 12, 1), (10.5, 1.5, 21, 1), (15, 6, 12, 0.45), (19.5, 9, 6, 1),
    ]

    var body: some View {
        GeometryReader { box in
            let unit = box.size.width / 24
            ZStack(alignment: .topLeading) {
                ForEach(0..<Self.bars.count, id: \.self) { index in
                    let bar = Self.bars[index]
                    Capsule()
                        .fill(Color.white.opacity(bar.opacity))
                        .frame(width: 3 * unit, height: bar.height * unit)
                        .offset(x: bar.x * unit, y: bar.y * unit)
                }
            }
        }
        .aspectRatio(1, contentMode: .fit)
    }
}

/// The creature's tile (Lock Screen 64, expanded 56 / 44): radius 30 %, a radial gradient from the tone into the tile's
/// background, and the still inset by 7 %, enlarged by `k` from near its bottom so a big accessory stands out (D-LA-FIT,
/// overflow; the presentation clips it). The red mic badge, bottom right, while the mic is off.
@available(iOS 16.1, *)
struct CreatureTile: View {
    var state: CallState
    var size: CGFloat
    var palette: Palette
    @Environment(\.isLuminanceReduced) private var reduced

    var body: some View {
        let tone = Tone.of(state.phase, dark: palette.dark)
        let inner = size * 0.86
        ZStack {
            if !reduced {
                RoundedRectangle(cornerRadius: size * 0.3, style: .continuous)
                    .fill(
                        RadialGradient(
                            stops: [
                                .init(color: tone.light.opacity(0.34), location: 0),
                                .init(color: palette.tile, location: 0.72),
                            ],
                            center: UnitPoint(x: 0.5, y: 0.7),
                            startRadius: 0,
                            // CSS `circle` to the farthest corner from (50 %, 70 %).
                            endRadius: size * 0.8602))
            }
            Still(creature: state.creature, grey: state.phase == .offline, overflow: true, side: inner)
                .frame(width: inner, height: inner)
        }
        .frame(width: size, height: size)
        // The badge's 2-pt ring is a gap cut out of the tile, so whatever is behind the card shows through it (the Lock
        // Screen's material, the island's black), as the gallery's ring in the panel's colour reads.
        .mask {
            // The tile's box, and far around it for an accessory that stands out of it, less the badge's ring.
            ZStack(alignment: .bottomTrailing) {
                Rectangle().padding(-size)
                if state.mutedBadge {
                    Circle().frame(width: 26, height: 26).offset(x: 6, y: 6).blendMode(.destinationOut)
                }
            }
            .compositingGroup()
        }
        .overlay(alignment: .bottomTrailing) {
            if state.mutedBadge {
                MicBadge(size: 22, glyph: 12).offset(x: 4, y: 4)
            }
        }
    }
}

/// The red mic-off badge.
@available(iOS 16.1, *)
struct MicBadge: View {
    var size: CGFloat
    var glyph: CGFloat
    /// Around the badge, where nothing cuts a gap for it (the minimal island: its black).
    var ring: Color = .clear
    var ringWidth: CGFloat = 0

    var body: some View {
        Circle().fill(Ink.muted)
            .overlay(AppIcon.micOff.image(glyph).foregroundStyle(.white))
            .frame(width: size, height: size)
            .background(Circle().fill(ring).padding(-ringWidth))
    }
}

/// A round face: the whole still, shrunk to fit its circle (the island; D-LA-FIT, whole).
@available(iOS 16.1, *)
struct RoundFace: View {
    var state: CallState
    var size: CGFloat

    var body: some View {
        Still(creature: state.creature, grey: state.phase == .offline, ground: .disc, side: size)
            .frame(width: size, height: size)
            .clipShape(Circle())
    }
}

/// The other conversations: up to three faces of 26 overlapping by 8, each ringed apart from the next, enlarged by their
/// `k` (overflow), then the count of conversations (the call's own included, as the list it opens shows them);
/// nothing at all when the call has no other conversation.
/// One link to the app's conversation list (D-LA-SIMPLE).
@available(iOS 16.1, *)
struct OthersStack: View {
    var state: CallState
    var palette: Palette

    var body: some View {
        if !state.others.isEmpty {
            stack
        }
    }

    private var stack: some View {
        Link(destination: CallLinks.conversations) {
            HStack(spacing: 0) {
                faces
                if state.conversationCount > 0 {
                    Text("\(state.conversationCount)")
                        .font(DMSans.font(13, 650))
                        .foregroundStyle(palette.text2)
                        .line(19.11)
                        .padding(.leading, 3)
                        .padding(.trailing, 2)
                }
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(state.words.conversations)
    }

    static let face: CGFloat = 26
    static let step: CGFloat = 18
    /// The gap between a face and the one over it.
    static let ring: CGFloat = 2

    /// The faces, each over the one before it, which has a ring-wide gap cut out of it around the newer face: whatever is
    /// behind the card (the Lock Screen's material, the island's black) shows through, as the mic badge's ring does, in
    /// light and dark alike. The first of `others` underneath, on the left. The gap follows the newer creature's outline
    /// (`cut`), never its slot's circle: a creature is not a disc, and a circle cut a disc out of the face beneath that the
    /// newer one did not cover (on the Lock Screen's dark card, a black disc behind each face).
    private var faces: some View {
        let shown = Array(state.others.prefix(3).enumerated())
        return ZStack(alignment: .leading) {
            ForEach(shown, id: \.offset) { index, other in
                Still(creature: other, ground: .disc, overflow: true, side: Self.face)
                    .frame(width: Self.face, height: Self.face)
                    .mask {
                        ZStack {
                            Rectangle().padding(-Self.face)
                            ForEach(Array((index + 1)..<shown.count), id: \.self) { over in
                                Self.cut(shown[over].element)
                                    .offset(x: CGFloat(over - index) * Self.step)
                                    .blendMode(.destinationOut)
                            }
                        }
                        .compositingGroup()
                    }
                    .offset(x: CGFloat(index) * Self.step)
            }
        }
        .frame(width: Self.face + CGFloat(max(shown.count - 1, 0)) * Self.step, height: Self.face, alignment: .leading)
    }

    /// What a face cuts out of the one beneath it: its own outline grown by the ring, laid out as `Still` lays the face out
    /// (fitted to the slot, enlarged by its `k` from near its bottom, so the ring is `ring` wide once enlarged). A face whose
    /// still has not arrived is the placeholder's disc, so it cuts the disc grown by the ring.
    @ViewBuilder static func cut(_ creature: CallState.Creature?) -> some View {
        let k = creature?.k ?? 1
        if let file = creature?.file, let outline = CallStills.outline(file, slot: face, k: k, grow: ring / k) {
            Image(uiImage: outline.image).resizable().interpolation(.high)
                .frame(width: outline.size.width, height: outline.size.height)
                .scaleEffect(k, anchor: outline.anchor)
                .frame(width: face, height: face)
        } else {
            Circle().frame(width: face + 2 * ring, height: face + 2 * ring)
        }
    }
}

enum CallLinks {
    static let call = URL(string: "sidevoice://call")!
    static let conversations = URL(string: "sidevoice://conversations")!
}

extension CallState.Phase {
    /// How the card and the expanded island say the state (D-LA-STATE-ICONS): its icon and its word, or, in the person's turn and
    /// while their words are sent, the app's pill with the icon alone, whose name is the word.
    var named: Bool {
        switch self {
        case .idle, .working, .speaking, .holding, .offline: true
        case .listening, .transcribing, .said: false
        }
    }
}

/// The state's icon and its word, in the text's ink; while working, then a system timer since the working phase began (no other
/// state shows a time). Where the word does not fit whole, the icon alone, named by it.
@available(iOS 16.1, *)
struct StateLine: View {
    var state: CallState
    var palette: Palette
    var size: CGFloat
    var lineHeight: CGFloat

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 6) {
                icon.accessibilityHidden(true)
                HStack(spacing: 0) {
                    Text(state.words.state)
                        .font(DMSans.font(size, 650))
                        .foregroundStyle(palette.text)
                        .line(lineHeight)
                    if since != nil {
                        // The gallery's 6-pt gap: an en space (7.5 pt at 15, 7 at 14), the closest a run of text has.
                        Text("\u{2002}· ")
                            .font(DMSans.font(size, 600))
                            .foregroundStyle(palette.text2)
                            .line(lineHeight)
                            .accessibilityHidden(true)
                    }
                    time
                }
                .accessibilityElement(children: .combine)
            }
            HStack(spacing: 6) {
                icon.accessibilityElement(children: .ignore).accessibilityLabel(state.words.state)
                time
            }
        }
    }

    private var icon: some View { StateGlyph(phase: state.phase, dark: palette.dark, size: lineHeight) }

    private var since: Date? { state.phase == .working ? state.workingSince : nil }

    /// The timer, in the room of its widest: in a Live Activity a timer asks for all the width there is, and the word would never
    /// fit beside it. Tabular digits, so "0:42" keeps its width as it counts.
    @ViewBuilder private var time: some View {
        if let since {
            Text("0:00:00").monospacedDigit().line(lineHeight).hidden()
                .overlay(alignment: .leading) { Text(since, style: .timer).monospacedDigit().line(lineHeight) }
                .font(DMSans.font(size, 600))
                .foregroundStyle(palette.text2)
        }
    }
}

/// The person's turn as the app draws it (sidevoice-web, TurnMark): five lines standing while they speak, lying as text while it
/// is transcribed, and two of them the sent tick once it is sent. The same five strokes in the three, so a Live Activity's update
/// turns one drawing into the next; a drawing without motion under Reduce Motion and on Always-On.
@available(iOS 16.1, *)
struct TurnLines: View {
    var phase: CallState.Phase
    var size: CGFloat
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.isLuminanceReduced) private var reduced

    /// In the app's units: a 27 × 21 box.
    static let box = CGSize(width: 27, height: 21)
    private var unit: CGFloat { size / 25 }

    /// A stroke: its middle, its length between its round ends, its angle, its thickness.
    struct Stroke {
        var x: CGFloat
        var y: CGFloat
        var length: CGFloat
        var degrees: Double
        var thickness: CGFloat = 3
        var shown = true
    }

    static func stroke(_ index: Int, _ phase: CallState.Phase) -> Stroke {
        let lying: [CGFloat] = [24, 18, 24, 21, 13]
        let text = Stroke(x: 1.5 + lying[index] / 2, y: 1.5 + 4.5 * CGFloat(index), length: lying[index], degrees: 0)
        switch phase {
        case .listening:
            // Turned back a quarter, so the five lie down as one block, the first on top; the other way they would cross.
            return Stroke(x: 1.5 + 6 * CGFloat(index), y: 10.5, length: [11.1, 12.7, 13.5, 12.3, 10.6][index], degrees: -90)
        case .said:
            // The tick (Tabler's check, 24 a side): its long stroke and its short one.
            switch index {
            case 1: return Stroke(x: 16.625, y: 10.5, length: 14.73, degrees: -45, thickness: 2.08)
            case 3: return Stroke(x: 8.81, y: 13.1, length: 7.37, degrees: 45, thickness: 2.08)
            default: return Stroke(x: 13.5, y: 10.5, length: 0, degrees: 0, shown: false)
            }
        default:
            return text
        }
    }

    var body: some View {
        ZStack {
            ForEach(0..<5, id: \.self) { index in
                let stroke = Self.stroke(index, phase)
                Capsule()
                    .frame(width: (stroke.length + stroke.thickness) * unit, height: stroke.thickness * unit)
                    .rotationEffect(.degrees(stroke.degrees))
                    .offset(x: (stroke.x - Self.box.width / 2) * unit, y: (stroke.y - Self.box.height / 2) * unit)
                    .opacity(stroke.shown ? 1 : 0)
            }
        }
        .frame(width: Self.box.width * unit, height: Self.box.height * unit)
        .animation(reduceMotion || reduced ? nil : Self.turning, value: phase)
    }

    /// Within the 2 s a Live Activity's animation may last, and short enough for a turn that is taken up again at once.
    static let turning = Animation.spring(response: 0.45, dampingFraction: 0.85)
}

/// The app's own icons (sidevoice-web, ui/icons: Tabler's drawings, MIT), copied into Icons.xcassets; the person's
/// turn is `TurnLines`. No SF Symbol is any of them: SF's are filled, and there is none for a struck tray or a
/// handset that ends a call.
enum AppIcon: String {
    case mic, micOff = "mic-off", hangUp = "hang-up", skip, cancel
    case working = "state-working", speaking = "state-speaking", holding = "state-holding", offline = "state-offline"

    /// The icon in a `size` box, in the foreground's colour.
    func image(_ size: CGFloat) -> some View {
        Image(rawValue, bundle: .module)
            .renderingMode(.template)
            .resizable()
            .frame(width: size, height: size)
    }
}

/// The state's icon, the app's, in the state's colour, on every presentation. Working and transcribing blink as they come in,
/// as the app's do; a Live Activity's animations end within about 2 s, then it is still. Never on Always-On.
@available(iOS 16.1, *)
struct StateGlyph: View {
    var phase: CallState.Phase
    var dark = true
    var size: CGFloat = 20

    var body: some View {
        Group {
            switch phase {
            // The app's plain dot: resting has no icon there.
            case .idle: Circle().frame(width: size * 0.5, height: size * 0.5).frame(height: size)
            case .listening, .said: TurnLines(phase: phase, size: size)
            case .transcribing: TurnLines(phase: phase, size: size).modifier(Blink())
            case .working: AppIcon.working.image(size).modifier(Blink())
            case .speaking: AppIcon.speaking.image(size)
            case .holding: AppIcon.holding.image(size)
            case .offline: AppIcon.offline.image(size)
            }
        }
        .foregroundStyle(Tone.of(phase, dark: dark).icon)
    }
}

/// Fades to 35 % and back, twice, as it appears.
@available(iOS 16.1, *)
struct Blink: ViewModifier {
    @State private var appeared = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.isLuminanceReduced) private var reduced

    @ViewBuilder func body(content: Content) -> some View {
        if #available(iOS 17.0, *), !reduceMotion, !reduced {
            content
                .keyframeAnimator(initialValue: 1.0, trigger: appeared) { content, opacity in
                    content.opacity(opacity)
                } keyframes: { _ in
                    CubicKeyframe(0.35, duration: 0.5)
                    CubicKeyframe(1, duration: 0.5)
                    CubicKeyframe(0.35, duration: 0.5)
                    CubicKeyframe(1, duration: 0.5)
                }
                .onAppear { appeared = true }
        } else {
            content
        }
    }
}

/// A round button's face: `icon` on a circle of `size`.
@available(iOS 16.1, *)
struct RoundButtonFace<Icon: View>: View {
    var size: CGFloat
    var fill: Color
    var ink: Color
    @ViewBuilder var icon: () -> Icon
    @Environment(\.isLuminanceReduced) private var reduced

    var body: some View {
        icon()
            .foregroundStyle(reduced && fill == Ink.hangUp ? Ink.hangUp : ink)
            .frame(width: size, height: size)
            .background(Circle().fill(reduced ? Color.clear : fill))
    }
}

/// Where the audio goes: the app's speaker, or the headphones, which the app has no icon for (SF's).
@available(iOS 16.1, *)
struct RouteIcon: View {
    var route: CallState.Route?
    var size: CGFloat

    var body: some View {
        if route == .speaker {
            AppIcon.speaking.image(size)
        } else {
            Image(systemName: "airpods").font(.system(size: size * 0.85, weight: .semibold))
        }
    }
}

// MARK: - Reading a still

@available(iOS 16.1, *)
extension CallStills {
    private final class Once: @unchecked Sendable {
        private let lock = NSLock()
        private var seen = Set<String>()
        func first(_ key: String) -> Bool {
            lock.lock()
            defer { lock.unlock() }
            return seen.insert(key).inserted
        }
    }

    private static let once = Once()

    /// Why a still cannot be drawn. Each cause is a case and says itself in the log as a fixed sentence: the file's name is the
    /// page's, and stays out of the log.
    enum Problem: String {
        case noContainer, notAFileName, noFile, notDecodable

        func report() {
            switch self {
            case .noContainer: CallLog.error("the extension has no App Group container; the placeholder is drawn")
            case .notAFileName: CallLog.error("a still is named by something that is not a file name; the placeholder is drawn")
            case .noFile: CallLog.error("a named still is not in the App Group container; the placeholder is drawn")
            case .notDecodable: CallLog.error("a named still does not decode as an image; the placeholder is drawn")
            }
        }
    }

    /// Why the still `file` cannot be drawn, or nil when it can: no App Group container (the widget extension is signed
    /// without the group), no such file (the app wrote it elsewhere, or not at all), or a file that does not decode.
    static func problem(_ file: String) -> Problem? {
        guard directory != nil else { return .noContainer }
        guard let url = url(file) else { return .notAFileName }
        guard FileManager.default.fileExists(atPath: url.path) else { return .noFile }
        return UIImage(contentsOfFile: url.path) == nil ? .notDecodable : nil
    }

    /// A slot that has no still to draw (the placeholder is drawn instead): said once, by cause, in the unified log, so that a
    /// call whose creature never shows says whether the app named none (nothing kept, nothing in the report) or could not read
    /// the one it named (`image` says why).
    static func missing(_ creature: CallState.Creature?) {
        guard creature?.file.isEmpty != false else { return }
        if once.first("not named") { CallLog.error("no still is named in the call's state; the placeholder is drawn") }
    }

    private static let scaled = NSCache<NSString, UIImage>()

    /// `image` redrawn at `pixels` (1x scale), alpha kept. `UIImage.preparingThumbnail(of:)` returned an opaque bitmap for a
    /// PNG with transparency (the corners came out black: in the stack each face covered the next), so the copy is drawn
    /// into a renderer whose format is explicitly not opaque.
    static func scaledKeepingAlpha(_ image: UIImage, to pixels: CGSize) -> UIImage {
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = false
        return UIGraphicsImageRenderer(size: pixels, format: format).image { _ in
            image.draw(in: CGRect(origin: .zero, size: pixels))
        }
    }

    private static let outlines = NSCache<NSString, UIImage>()

    /// The still `file` as `Still` draws it in a `slot` enlarged by `k` (`image(_:side:)` at `slot * k`), its opaque part
    /// grown by `grow` points of the slot on every side, in black: what a face cuts out of the face beneath it (`OthersStack`).
    /// `size` is the outline's size in the slot's points, centred where the fitted still is, and `anchor` the point of it that
    /// `Still` enlarges the still from (0.5, 0.96 of the fitted still); nil when the still is not there.
    /// Drawn here, in CoreGraphics, rather than by a blur or a filter the system might draw otherwise: the creature's solid
    /// part (`solid`) stamped around circles of up to `grow`. A faint shadow under a creature is not part of it, so it
    /// cuts nothing.
    static func outline(_ file: String, slot: CGFloat, k: CGFloat, grow: CGFloat) -> (image: UIImage, size: CGSize, anchor: UnitPoint)? {
        guard let still = image(file, side: slot * k), let solid = solid(still) else { return nil }
        let width = still.size.width * still.scale, height = still.size.height * still.scale
        // The slot's points per pixel of the still, as `scaledToFit` lays it out.
        let point = slot / max(width, height, 1)
        // The ring in the still's pixels, and the whole pixels the canvas grows by to hold it.
        let reach = grow / point
        let pad = reach.rounded(.up)
        let pixels = CGSize(width: width + 2 * pad, height: height + 2 * pad)
        let size = CGSize(width: pixels.width * point, height: pixels.height * point)
        let anchor = UnitPoint(x: 0.5, y: (pad + 0.96 * height) / pixels.height)
        let key = "\(directory?.path ?? "-")/\(file)@\(Int(width))x\(Int(height))+\(Int(pad))" as NSString
        if let cached = outlines.object(forKey: key) { return (cached, size, anchor) }
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = false
        let drawn = UIGraphicsImageRenderer(size: pixels, format: format).image { _ in
            let box = CGRect(x: pad, y: pad, width: width, height: height)
            solid.draw(in: box)
            // Rings at a third, two thirds and the whole of the reach, 32 stamps each: every point within `reach` of the
            // creature is covered, the edge within a fraction of a pixel of round.
            for step in 1...3 where reach > 0 {
                let radius = reach * CGFloat(step) / 3
                for index in 0..<32 {
                    let angle = CGFloat(index) / 32 * 2 * .pi
                    solid.draw(in: box.offsetBy(dx: radius * cos(angle), dy: radius * sin(angle)))
                }
            }
        }
        outlines.setObject(drawn, forKey: key)
        return (drawn, size, anchor)
    }

    /// `image`'s pixels at least half opaque, in opaque black, the rest transparent: the creature without its soft shadow and
    /// edges, at the still's own pixels.
    static func solid(_ image: UIImage) -> UIImage? {
        guard let cg = image.cgImage else { return nil }
        let width = cg.width, height = cg.height
        var bytes = [UInt8](repeating: 0, count: width * height * 4)
        let made: CGImage? = bytes.withUnsafeMutableBytes { buffer in
            guard let context = CGContext(
                data: buffer.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
            else { return nil }
            context.draw(cg, in: CGRect(x: 0, y: 0, width: width, height: height))
            for index in stride(from: 0, to: buffer.count, by: 4) {
                let solid: UInt8 = buffer[index + 3] >= 128 ? 255 : 0
                buffer[index] = 0
                buffer[index + 1] = 0
                buffer[index + 2] = 0
                buffer[index + 3] = solid
            }
            return context.makeImage()
        }
        return made.map { UIImage(cgImage: $0, scale: 1, orientation: .up) }
    }

    /// The still `file` as an image, scaled down to `side` points at the screen's 3×; nil draws the placeholder. The
    /// compact island drew no creature on the phone while the expanded island and the Lock Screen drew the same 240–480 px
    /// file: the system leaves out an image much larger than its slot there. A copy at the slot's size also keeps the
    /// extension's memory down. What stops it is logged once for each cause, so that a card with no creature says why in
    /// the device's log (the widget extension has no other voice).
    static func image(_ file: String, side: CGFloat = 64) -> UIImage? {
        let pixels = max(1, (side * 3).rounded(.up))
        let key = "\(directory?.path ?? "-")/\(file)@\(Int(pixels))" as NSString
        if let image = scaled.object(forKey: key) { return image }
        if let url = url(file), let image = UIImage(contentsOfFile: url.path) {
            let width = image.size.width * image.scale, height = image.size.height * image.scale
            let fit = min(1, pixels / max(width, height, 1))
            let small = fit < 1
                ? scaledKeepingAlpha(image, to: CGSize(width: (width * fit).rounded(), height: (height * fit).rounded()))
                : image
            scaled.setObject(small, forKey: key)
            return small
        }
        if let reason = problem(file) {
            if once.first(reason.rawValue) { reason.report() }
        }
        return nil
    }
}
