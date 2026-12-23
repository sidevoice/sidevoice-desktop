import SwiftUI

// The states' icons, one family of thin round-capped lines, drawn once: each is a path in its own box, and Android's
// `ic_state_*.xml` (mobile/tauri/plugin/android) hold the same path data (`GlyphTests` compares them). They are still: a
// Live Activity cannot follow the voice.

/// An icon of the family: SVG path data (absolute M, L, C and Z only), stroked `stroke` wide with round caps and joins.
struct LineGlyph: Equatable {
    var box: CGSize
    var stroke: CGFloat
    var path: String

    init(_ width: CGFloat, _ height: CGFloat, stroke: CGFloat, _ path: String) {
        box = CGSize(width: width, height: height)
        self.stroke = stroke
        self.path = path
    }
}

/// How the person's turn is drawn, the same form as the app's own pill.
enum VoiceGlyphs: CaseIterable {
    /// Five bars that lie down as lines of text.
    case bars
    /// A microphone with a fine wave that gathers into words.
    case mic

    /// The form in use.
    static var current = VoiceGlyphs.bars

    var listening: LineGlyph { self == .bars ? .listeningBars : .listeningMic }
    var transcribing: LineGlyph { self == .bars ? .transcribingBars : .transcribingMic }
    /// Listening, in your pill: the microphone has room for its whole wave there.
    var pill: LineGlyph { self == .bars ? .listeningBars : .waveMic }
}

/// What says that the agent is working.
enum WorkGlyph: CaseIterable {
    case agent, hammer, terminal

    /// The one in use.
    static var current = WorkGlyph.hammer

    var glyph: LineGlyph {
        switch self {
        case .agent: return .workingAgent
        case .hammer: return .workingHammer
        case .terminal: return .workingTerminal
        }
    }
}

extension LineGlyph {
    /// The icon of `phase`; none where the state keeps its dot or has a glyph of its own (idle, your words, can't receive,
    /// offline).
    static func of(_ phase: CallState.Phase) -> LineGlyph? {
        switch phase {
        case .listening: return VoiceGlyphs.current.listening
        case .transcribing: return VoiceGlyphs.current.transcribing
        case .working: return WorkGlyph.current.glyph
        case .speaking: return .speaking
        case .idle, .said, .holding, .offline: return nil
        }
    }

    /// You are being heard, five bars: the tallest in the middle, the same on both sides.
    static let listeningBars = LineGlyph(
        24, 24, stroke: 2.4,
        "M2.4,9.2L2.4,14.8M7.2,6.2L7.2,17.8M12,3.2L12,20.8M16.8,6.2L16.8,17.8M21.6,9.2L21.6,14.8")
    /// The same five bars, turned a quarter and left-aligned: lines of text.
    static let transcribingBars = LineGlyph(
        24, 24, stroke: 2.4,
        "M2.4,3.6L21.6,3.6M2.4,7.8L16.8,7.8M2.4,12L21.6,12M2.4,16.2L19.2,16.2M2.4,20.4L12.8,20.4")
    /// You are being heard, a microphone and a fine wave.
    static let listeningMic = LineGlyph(
        30, 24, stroke: 1.7,
        "M7.12,3.83C5.7,3.83 4.54,4.99 4.54,6.41L4.54,11.57C4.54,12.99 5.7,14.15 7.12,14.15"
            + "C8.54,14.15 9.7,12.99 9.7,11.57L9.7,6.41C9.7,4.99 8.54,3.83 7.12,3.83ZM1.1,10.71L1.1,11.57"
            + "C1.1,14.89 3.8,17.59 7.12,17.59C10.44,17.59 13.14,14.89 13.14,11.57L13.14,10.71M7.12,17.59"
            + "L7.12,20.17M17,10L17,14M20,7L20,17M23,4L23,20M26,7.5L26,16.5M29,10L29,14")
    /// The fine lines gathered into rows of words.
    static let transcribingMic = LineGlyph(
        30, 24, stroke: 1.7,
        "M1,5.5L9.5,5.5M12.6,5.5L17.9,5.5M21,5.5L29,5.5M1,12L6.3,12M9.4,12L20.4,12M23.5,12L29,12M1,18.5"
            + "L10,18.5M13.1,18.5L19.6,18.5")
    /// `listeningMic` at the pill's own length: the microphone and its sixteen lines.
    static let waveMic = LineGlyph(
        78, 26, stroke: 1.8,
        "M6.5,5.4C5.17,5.4 4.1,6.47 4.1,7.8L4.1,12.6C4.1,13.93 5.17,15 6.5,15C7.83,15 8.9,13.93 8.9,12.6"
            + "L8.9,7.8C8.9,6.47 7.83,5.4 6.5,5.4ZM0.9,11.8L0.9,12.6C0.9,15.69 3.41,18.2 6.5,18.2"
            + "C9.59,18.2 12.1,15.69 12.1,12.6L12.1,11.8M6.5,18.2L6.5,20.6M20.5,11.5L20.5,14.5M24.25,10"
            + "L24.25,16M28,8L28,18M31.75,5.5L31.75,20.5M35.5,7.5L35.5,18.5M39.25,10L39.25,16M43,8.5L43,17.5"
            + "M46.75,5L46.75,21M50.5,3L50.5,23M54.25,6L54.25,20M58,9L58,17M61.75,7L61.75,19M65.5,4.5L65.5,21.5"
            + "M69.25,7.5L69.25,18.5M73,10L73,16M76.75,11.5L76.75,14.5")
    /// The agent speaks: a loudspeaker.
    static let speaking = LineGlyph(
        24, 24, stroke: 1.8,
        "M11.3,5L6.3,9L2.3,9L2.3,15L6.3,15L11.3,19ZM15.84,8.46C17.79,10.41 17.79,13.58 15.84,15.53"
            + "M19.37,4.93C23.27,8.83 23.27,15.17 19.37,19.07")
    /// The agent at work: a laptop with its two eyes on the screen.
    static let workingAgent = LineGlyph(
        24, 24, stroke: 1.8,
        "M3.2,15.6L3.2,6.8C3.2,5.7 4.1,4.8 5.2,4.8L18.8,4.8C19.9,4.8 20.8,5.7 20.8,6.8L20.8,15.6M1.4,19.2"
            + "L22.6,19.2M9,9.2L9,11.4M15,9.2L15,11.4")
    /// A hammer.
    static let workingHammer = LineGlyph(
        24, 24, stroke: 1.8,
        "M15,12L6.63,20.37C5.8,21.2 4.46,21.2 3.63,20.37C2.8,19.54 2.8,18.2 3.63,17.37L12,9M18,15L22,11"
            + "M21.5,11.5L19.59,9.59C19.21,9.21 19,8.7 19,8.17L19,7L16.74,4.74C15.62,3.63 14.12,2.99 12.54,2.98"
            + "L9,2.96L9.92,3.78C11.24,4.95 12,6.63 12,8.4L12,10L14,12L15.17,12C15.7,12 16.21,12.21 16.59,12.59"
            + "L18.5,14.5")
    /// A terminal with its prompt.
    static let workingTerminal = LineGlyph(
        24, 24, stroke: 1.8,
        "M5,4L19,4C20.38,4 21.5,5.12 21.5,6.5L21.5,17.5C21.5,18.88 20.38,20 19,20L5,20"
            + "C3.62,20 2.5,18.88 2.5,17.5L2.5,6.5C2.5,5.12 3.62,4 5,4ZM7,9L10,12L7,15M13,15L17,15")
}

/// A `LineGlyph`'s path, scaled to fill the frame.
struct LineShape: Shape {
    var glyph: LineGlyph

    func path(in rect: CGRect) -> Path {
        var path = Path()
        let scan = Scanner(string: glyph.path)
        scan.charactersToBeSkipped = CharacterSet(charactersIn: ", ")
        func point() -> CGPoint {
            let x = scan.scanDouble() ?? 0, y = scan.scanDouble() ?? 0
            return CGPoint(
                x: rect.minX + CGFloat(x) * rect.width / glyph.box.width,
                y: rect.minY + CGFloat(y) * rect.height / glyph.box.height)
        }
        while let command = scan.scanCharacter() {
            switch command {
            case "M": path.move(to: point())
            case "L": path.addLine(to: point())
            case "C":
                let one = point(), two = point()
                path.addCurve(to: point(), control1: one, control2: two)
            case "Z": path.closeSubpath()
            default: assertionFailure("LineGlyph: \(command) is not M, L, C or Z")
            }
        }
        return path
    }
}

/// A `LineGlyph` drawn `height` tall, as wide as its box asks, in the foreground style.
struct LineIcon: View {
    var glyph: LineGlyph
    var height: CGFloat

    var body: some View {
        let unit = height / glyph.box.height
        LineShape(glyph: glyph)
            .stroke(style: StrokeStyle(lineWidth: glyph.stroke * unit, lineCap: .round, lineJoin: .round))
            .frame(width: glyph.box.width * unit, height: height)
    }
}

extension View {
    /// An icon that stands without its word: `name` is what VoiceOver says for it.
    func named(_ name: String) -> some View {
        accessibilityElement(children: .ignore).accessibilityLabel(name)
    }
}
