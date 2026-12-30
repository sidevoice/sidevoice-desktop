import SwiftUI
import XCTest

@testable import CallActivity

/// Every state of the Live Activity drawn to PNG at 3×, as the gallery draws it (research/live-activity-design-2026-11-02,
/// its png/ and spec/GEOMETRY.md): the Lock Screen card in light and dark, and the island's expanded, compact and minimal
/// views, each in the frame the system gives it on an iPhone 17 Pro (374 pt; the island always black). One sheet per
/// state puts them side by side, as the gallery's `pieces-<state>.png`; the mic off, Always-On, a stale activity, the
/// captions half heard and a 17 Pro Max are drawn too. The PNGs go to `$CALL_ACTIVITY_RENDERS` (`cargo xtask mobile renders
/// ios` sets it), or the temporary directory.
@available(iOS 17.0, *)
@MainActor
final class RenderTests: XCTestCase {
    static let out: URL = {
        let path = ProcessInfo.processInfo.environment["CALL_ACTIVITY_RENDERS"] ?? NSTemporaryDirectory() + "call-activity"
        let url = URL(fileURLWithPath: path, isDirectory: true)
        try? FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }()

    /// The gallery's call: "Globo del escenario", two other conversations wearing big accessories, AirPods connected.
    static func sample(_ phase: CallState.Phase, micOff: Bool = false) -> CallState {
        CallStills.directory = Bundle.module.url(forResource: "Fixtures", withExtension: nil)
        var state = CallState()
        state.phase = phase
        state.title = "Globo del escenario"
        state.model = "Opus 5.5"
        state.machine = "mac-studio"
        state.micOff = micOff
        state.canSkip = phase == .speaking
        state.canCancelSend = phase == .listening || phase == .transcribing
        state.workingSince = phase == .working ? Date().addingTimeInterval(-102) : nil
        state.creature = .init(file: "straw-hat.png", k: 1.3)
        state.others = [.init(file: "bunny-headphones.png", k: 1.35), .init(file: "wizard-hat.png", k: 1.4)]
        state.conversationCount = 3
        state.language = "es"
        state.route = .headphones
        state.routeName = "AirPods Pro"
        switch phase {
        case .speaking:
            // The first chunk of the reply (three measured lines at most), as the chunker cuts it.
            state.text = Self.reply[0]
        case .said:
            // Your words, whole (five lines at most).
            state.text = Self.saidText
        default:
            break
        }
        var words = CallState.Words()
        words.state = [
            // Your words just sent: the page has no word for them.
            .idle: "En reposo", .listening: "Escuchándote", .transcribing: "Transcribiendo…", .said: "",
            .working: "Trabajando", .speaking: "Hablando", .holding: "No puede recibir", .offline: "Desconectada",
        ][phase]!
        words.offline = "Desconectada"
        words.mute = "Silenciar"
        words.unmute = "Activar micrófono"
        words.skip = "Saltar"
        words.skipName = "Saltar lo que está sonando"
        words.cancelSend = "Cancelar envío"
        words.hangUp = "Colgar"
        words.route = "Salida de audio: {route}"
        words.speaker = "Altavoz"
        words.conversations = "Conversaciones (3)"
        state.words = words
        return state
    }

    static let replyText = "He movido el globo encima del bicho: ya no le tapa la cara. También he ajustado la cola para que "
        + "apunte a quien habla, y en el móvil el globo baja un poco para no pisar la cabecera. He revisado el iPad "
        + "en horizontal y ahí también encaja. ¿Lo subo a TestFlight y lo pruebas en el iPhone, o prefieres que antes "
        + "repase el modo oscuro?"
    static let saidText = "Sí, súbelo a TestFlight, y de paso mira si el globo sigue tapando la cabecera en el iPad en "
        + "horizontal, que ayer me pareció que se montaba un poco encima."
    /// The chunks the app would send for them, measured with DM Sans as on the device.
    static let reply = TextChunker.dmSans().chunks(replyText).map(\.text)

    static let phases: [CallState.Phase] = [.idle, .listening, .transcribing, .said, .working, .speaking, .holding, .offline]

    func testEveryState() throws {
        for phase in Self.phases {
            try sheet(Self.sample(phase), name: phase.rawValue)
        }
    }

    /// The states said with their word, in every language of the app (the page's words: sidevoice-web, i18n/locales): never cut,
    /// beside Saltar or a long call's timer, on the narrowest iPhone's card and in the expanded island.
    func testStateWordsFitInEveryLanguage() throws {
        let palette = Palette(dark: true)
        for (language, words, skip) in Self.languages {
            for (phase, word) in zip([CallState.Phase.idle, .working, .speaking, .holding, .offline], words) {
                XCTAssertTrue(phase.named)
                var state = Self.sample(phase)
                state.language = language
                state.words.state = word
                state.words.skip = skip
                try save(lock(state, dark: true, width: 351), "lock-narrow-\(phase.rawValue)-\(language)")
                if phase == .working { state.workingSince = Date().addingTimeInterval(-4000) }
                let line = try width(StateLine(state: state, palette: palette, size: 15, lineHeight: 22.05))
                let skipping = try width(SkipPill(state: state, fill: .black, ink: .white))
                // The card's paddings (14 a side), the tile (64) and its gap (12), the state's gap to Saltar (8).
                XCTAssertLessThanOrEqual(line + skipping, 351 - 28 - 64 - 12 - 8, "\(language) \(phase.rawValue): cut on the card")
                if phase == .working {
                    // Always-On writes the time out in words ("1 minuto"), which would be cut: no time there, the word whole.
                    let reduced = lock(state, dark: true, width: 351).environment(\.isLuminanceReduced, true)
                    try save(reduced, "always-on-lock-narrow-working-\(language)")
                    var timeless = state
                    timeless.workingSince = nil
                    let always = try width(
                        StateLine(state: state, palette: palette, size: 15, lineHeight: 22.05).environment(\.isLuminanceReduced, true))
                    let bare = try width(StateLine(state: timeless, palette: palette, size: 15, lineHeight: 22.05))
                    XCTAssertEqual(always, bare, accuracy: 0.5, "\(language): a time on Always-On")
                    XCTAssertGreaterThan(line, bare + 20, "\(language): no time while the screen is on")
                }
                if phase == .speaking {
                    // Beside the camera: the word whole, or the icon alone where it does not fit (Italian).
                    let trailing = ExpandedTrailing(state: state)
                    let text = try width(Text(word).font(DMSans.font(13, 650)))
                    let fits = text + 5 + 22 <= ExpandedTrailing.room
                    XCTAssertEqual(fits, language != "it", "\(language): \(text) pt")
                    let left = try Self.ink(trailing) / 3
                    let expected = ExpandedTrailing.room - 22 - (fits ? 5 + text : 0)
                    XCTAssertEqual(left, expected, accuracy: 3, "\(language): the word is not drawn as it should")
                    try save(expanded(state, width: 371), "expanded-narrow-speaking-\(language)")
                }
                guard !state.voiceLayout else { continue }
                // The island (371 at its narrowest): its sides, the tile (48), the others, and their gaps.
                let header = try width(StateLine(state: state, palette: palette, size: 14, lineHeight: 20.58))
                let others = try width(OthersStack(state: state, palette: palette))
                XCTAssertLessThanOrEqual(
                    header, 371 - 2 * ExpandedBody.side - 48 - 24 - others, "\(language) \(phase.rawValue): cut in the island")
            }
        }
    }

    /// Each language's words for resting, working, speaking, can't receive and offline; then skip.
    static let languages = [
        ("es", ["En reposo", "Trabajando", "Hablando", "No puede recibir", "Desconectada"], "Saltar"),
        ("en", ["Resting", "Working", "Speaking", "Can't receive", "Offline"], "Skip"),
        ("de", ["Ruht", "Arbeitet", "Spricht", "Kein Empfang", "Offline"], "Überspringen"),
        ("fr", ["Au repos", "Au travail", "Parle", "Ne peut pas recevoir", "Hors ligne"], "Passer"),
        ("hi", ["आराम कर रहा है", "काम कर रहा है", "बोल रहा है", "संदेश नहीं ले सकता", "ऑफ़लाइन"], "छोड़ें"),
        ("it", ["A riposo", "Al lavoro", "Sta parlando", "Non può ricevere", "Offline"], "Salta"),
        ("ja", ["休止中", "作業中", "発話中", "受信できません", "オフライン"], "スキップ"),
        ("ko", ["쉬는 중", "작업 중", "말하는 중", "받을 수 없음", "오프라인"], "건너뛰기"),
        ("pl", ["W spoczynku", "Pracuje", "Mówi", "Nie może odbierać", "Rozłączona"], "Pomiń"),
        ("pt-BR", ["Descansando", "Trabalhando", "Falando", "Não pode receber", "Offline"], "Pular"),
        ("zh-Hans", ["空闲", "工作中", "正在说话", "无法接收", "离线"], "跳过"),
    ]

    /// The pill in the middle of the card, measured in the drawing: the same edges while they speak, while it is transcribed (with
    /// its × and without) and once it is sent, on the narrowest card, the 17 Pro's and the Pro Max's.
    func testThePillIsInTheMiddleOfTheCard() throws {
        for width in [CGFloat(351), 374, 418] {
            for (phase, cancel) in [(CallState.Phase.listening, true), (.transcribing, true), (.transcribing, false), (.said, false)] {
                var state = Self.sample(phase)
                state.canCancelSend = cancel
                let renderer = ImageRenderer(content: lock(state, dark: false, width: width))
                renderer.scale = 3
                let image = try XCTUnwrap(renderer.cgImage)
                // The pill's middle row: the card's padding, the state's row, half the pill. Light, #eae7f6.
                let row = Int((14 + 45.09 + VoicePill.height / 2) * 3)
                let pill = try Self.columns(of: image, row: row, from: 90 * 3) { r, g, b in
                    abs(r - 0xea) <= 2 && abs(g - 0xe7) <= 2 && abs(b - 0xf6) <= 2
                }
                let edges = (CGFloat(try XCTUnwrap(pill.first)) / 3, CGFloat(try XCTUnwrap(pill.last) + 1) / 3)
                print("pill \(phase.rawValue) cancel=\(cancel) on \(width): \(edges.0)–\(edges.1), middle \((edges.0 + edges.1) / 2)")
                XCTAssertEqual((edges.0 + edges.1) / 2, width / 2, accuracy: 0.5, "\(phase.rawValue) on \(width)")
                XCTAssertGreaterThan(edges.1 - edges.0, VoicePill.width - 1, "\(phase.rawValue) on \(width): not the pill")
            }
        }
    }

    /// The columns of `row`, from `from` on, whose colour `matches` (sRGB, 0–255).
    static func columns(of image: CGImage, row: Int, from: Int, matches: (Int, Int, Int) -> Bool) throws -> [Int] {
        var pixels = [UInt8](repeating: 0, count: image.width * image.height * 4)
        let context = try XCTUnwrap(
            CGContext(
                data: &pixels, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: image.width * 4,
                space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        return (from..<image.width).filter { x in
            let at = (row * image.width + x) * 4
            return matches(Int(pixels[at]), Int(pixels[at + 1]), Int(pixels[at + 2]))
        }
    }

    /// The first column of `view` with anything drawn in it, at 3×.
    static func ink(_ view: some View) throws -> CGFloat {
        let renderer = ImageRenderer(content: view)
        renderer.scale = 3
        let image = try XCTUnwrap(renderer.cgImage)
        var pixels = [UInt8](repeating: 0, count: image.width * image.height * 4)
        let context = try XCTUnwrap(
            CGContext(
                data: &pixels, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: image.width * 4,
                space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        let column = (0..<image.width).first { x in (0..<image.height).contains { y in pixels[(y * image.width + x) * 4 + 3] > 40 } }
        return CGFloat(try XCTUnwrap(column))
    }

    func width(_ view: some View) throws -> CGFloat {
        try ImageRenderer(content: view.fixedSize()).uiImage?.size.width ?? 0
    }

    func testMicOff() throws {
        for phase in Self.phases {
            try sheet(Self.sample(phase, micOff: true), name: "\(phase.rawValue)-mic-off")
        }
    }

    func testAlwaysOnStaleCaptionsAndProMax() throws {
        for phase in [CallState.Phase.working, .speaking, .listening] {
            try save(
                lock(Self.sample(phase), dark: true).environment(\.isLuminanceReduced, true),
                "always-on-lock-dark-\(phase.rawValue)")
        }
        try sheet(Self.sample(.working).stale, name: "stale")
        // The reply's other chunks (D-LA-CHUNKS): every one but the last fills its three lines.
        for (index, chunk) in Self.reply.enumerated().dropFirst() {
            var next = Self.sample(.speaking)
            next.text = chunk
            try save(expanded(next), "expanded-speaking-chunk-\(index + 1)")
        }
        // A still that has not arrived draws the Sidevoice mark, never an empty slot (D-LA-STILL-FALLBACK).
        for phase in [CallState.Phase.working, .listening] {
            var missing = Self.sample(phase)
            missing.creature = nil
            missing.others = [nil, nil]
            try sheet(missing, name: "\(phase.rawValue)-no-still")
        }
        var speaker = Self.sample(.idle)
        speaker.route = .speaker
        try sheet(speaker, name: "idle-on-speaker")
        var noHeadphones = Self.sample(.idle)
        noHeadphones.route = nil
        try sheet(noHeadphones, name: "idle-no-headphones")
        // No other conversation: no stack at all.
        var alone = Self.sample(.working)
        alone.others = []
        alone.conversationCount = 1
        try sheet(alone, name: "working-no-others")
        // Offline with the mic off: the face struck through, never the mic-off badge.
        try sheet(Self.sample(.offline, micOff: true), name: "offline-mic-off-struck")
        var long = Self.sample(.working)
        long.title = "Refactorizar las notificaciones del escritorio y del móvil"
        long.model = "claude-opus-5-5 · xhigh"
        long.machine = "MacBook-Pro-de-Ruben.local"
        try sheet(long, name: "working-long-texts")
        // A label that does not fit whole leaves its button as the glyph alone, never an ellipsis (German).
        var german = Self.sample(.working, micOff: true)
        german.words.state = "Arbeitet"
        german.words.mute = "Stummschalten"
        german.words.unmute = "Stummschaltung aufheben"
        try sheet(german, name: "working-mic-off-de")
        var germanIdle = Self.sample(.idle)
        germanIdle.words.state = "Bereit"
        germanIdle.words.mute = "Stummschalten"
        try sheet(germanIdle, name: "idle-de")
        try save(lock(Self.sample(.working), dark: false, width: 418), "promax-lock-light-working")
        try save(expanded(Self.sample(.speaking), width: 418), "promax-expanded-speaking")
    }

    /// The Lock Screen card and the expanded island on the 17 Pro (374) and the Pro Max (418), in Spanish and English: the
    /// state line's action (skip, cancel send) whole beside the state, the card one height in every state, the island
    /// within its budget.
    func testBothPhonesInBothLanguages() throws {
        for (phone, width) in [("17pro", CGFloat(374)), ("promax", CGFloat(418))] {
            for english in [false, true] {
                let language = english ? "en" : "es"
                var heights: Set<CGFloat> = []
                for phase in Self.phases {
                    var state = Self.sample(phase)
                    if english { state = Self.english(state) }
                    heights.insert(try save(lock(state, dark: true, width: width), "lock-\(phone)-\(language)-\(phase.rawValue)"))
                    try save(expanded(state, width: width), "expanded-\(phone)-\(language)-\(phase.rawValue)")
                }
                XCTAssertEqual(heights.count, 1, "\(phone) \(language): the card changes height between states: \(heights)")
            }
        }
    }

    /// `state` in the page's English words.
    static func english(_ state: CallState) -> CallState {
        var state = state
        state.title = "Stage balloon"
        state.language = "en"
        state.words.state = [
            .idle: "Resting", .listening: "Listening to you", .transcribing: "Transcribing…", .said: "", .working: "Working",
            .speaking: "Speaking", .holding: "Can't receive", .offline: "Offline",
        ][state.phase]!
        state.words.offline = "Offline"
        state.words.mute = "Mute"
        state.words.unmute = "Unmute"
        state.words.skip = "Skip"
        state.words.skipName = "Skip what is playing"
        state.words.cancelSend = "Cancel sending"
        state.words.hangUp = "Hang up"
        state.words.conversations = "Conversations (3)"
        if state.phase == .speaking {
            state.text = TextChunker.dmSans().chunks(
                "I moved the balloon above the creature, so it no longer covers its face. I also turned its tail toward "
                    + "whoever is speaking, and on the phone the balloon sits a little lower so it clears the header.")[0].text
        }
        if state.phase == .said {
            state.text = "Yes, push it to TestFlight, and while you are at it check whether the balloon still covers the "
                + "header on the iPad in landscape, it looked a bit off yesterday."
        }
        return state
    }

    // MARK: The presentations, in the frames the system gives them

    func lock(_ state: CallState, dark: Bool, width: CGFloat = 374) -> some View {
        LockCard(state: state)
            .frame(width: width)
            // The gallery's panel (the system's material on a device).
            .background(dark ? Color(hex: 0x1c1c20, alpha: 0.7) : Color(hex: 0xfaf9fc, alpha: 0.78))
            .background(dark ? Color(hex: 0x14121a) : Color(hex: 0xe9e2f4))
            .clipShape(RoundedRectangle(cornerRadius: 24, style: .continuous))
            .environment(\.colorScheme, dark ? .dark : .light)
    }

    /// The expanded island: black, radius 44, the camera at the top; B's content is `ExpandedBody`, which carries its own
    /// paddings (18 at the sides, 26 for the bottom band (Saltar 30), 14 below, 4 below the camera's row: D-LA-CORNERS), as on
    /// the device; speaking's creature is `ExpandedLeading`, beside the camera.
    func expanded(_ state: CallState, width: CGFloat = 374) -> some View {
        ZStack(alignment: .topLeading) {
            camera(x: (width - 125) / 2)
            // The `.leading` region, beside the camera: its content centred on the camera's row.
            ExpandedLeading(state: state).frame(height: ExpandedBody.cameraRow)
            // The `.trailing` region, the other side of the camera: the voice states' glyph, at the island's end.
            ExpandedTrailing(state: state).frame(width: width, height: ExpandedBody.cameraRow, alignment: .trailing)
            // The system's `.bottom` region starts below the camera's row and clips its content at its bounds, as the
            // device does; its side and bottom margins are zeroed.
            ExpandedBody(state: state).clipped().padding(.top, ExpandedBody.cameraRow)
        }
        .frame(width: width, alignment: .topLeading)
        .background(Color.black)
        .clipShape(RoundedRectangle(cornerRadius: 44, style: .continuous))
        .environment(\.colorScheme, .dark)
    }

    /// The compact island: the face 6 pt from the pill's edge, the camera (125 pt), the trailing glyph 4 pt after it.
    func compact(_ state: CallState) -> some View {
        HStack(spacing: 0) {
            CompactLeading(state: state).padding(.leading, 6).frame(width: 36, alignment: .leading)
            Color.clear.frame(width: 125)
            CompactTrailing(state: state).padding(.leading, 4).padding(.trailing, 9)
        }
        .frame(height: 36.66)
        .overlay(alignment: .leading) { lens.offset(x: 137) }
        .background(Capsule().fill(Color.black))
        .environment(\.colorScheme, .dark)
    }

    func minimal(_ state: CallState) -> some View {
        MinimalFace(state: state)
            .frame(width: 36.66, height: 36.66)
            .background(Color.black)
            // The island's own shape: anything outside the circle is cut, as on the device.
            .clipShape(Circle())
            .environment(\.colorScheme, .dark)
    }

    func camera(x: CGFloat) -> some View {
        lens.offset(x: x + 101, y: 12.83)
    }

    var lens: some View {
        Circle().fill(Color(hex: 0x0e1016)).frame(width: 11, height: 11)
    }

    // MARK: Output

    /// One state's sheet, as the gallery's pieces: Lock Screen light and dark, expanded, compact, minimal. Each piece is saved
    /// on its own too.
    func sheet(_ state: CallState, name: String) throws {
        try save(lock(state, dark: false), "lock-light-\(name)")
        try save(lock(state, dark: true), "lock-dark-\(name)")
        try save(expanded(state), "expanded-\(name)")
        try save(compact(state), "compact-\(name)")
        try save(minimal(state), "minimal-\(name)")
        let sheet = HStack(alignment: .top, spacing: 24) {
            labelled("LOCK SCREEN · LIGHT", lock(state, dark: false))
            labelled("LOCK SCREEN · DARK", lock(state, dark: true))
            labelled("EXPANDED", expanded(state))
            VStack(alignment: .leading, spacing: 16) {
                labelled("COMPACT", compact(state))
                labelled("MINIMAL", minimal(state))
            }
        }
        .padding(20)
        .background(Color(hex: 0xf4f1f8))
        try save(sheet, "pieces-\(name)")
    }

    func labelled(_ label: String, _ view: some View) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(label).font(.system(size: 11, weight: .semibold)).foregroundStyle(Color(hex: 0x686b7a))
            view
        }
    }

    @discardableResult
    func save(_ view: some View, _ name: String) throws -> CGFloat {
        let renderer = ImageRenderer(content: view.fixedSize())
        renderer.scale = 3
        let image = try XCTUnwrap(renderer.uiImage, name)
        let png = try XCTUnwrap(image.pngData(), name)
        try png.write(to: Self.out.appendingPathComponent("\(name).png"))
        // The height the HIG allows: every card ≤ 160 pt (HANDOVER §0).
        if name.hasPrefix("lock-") || name.hasPrefix("promax-lock-") {
            XCTAssertLessThanOrEqual(image.size.height, 160, "\(name): \(image.size.height) pt tall")
        }
        // The expanded island's budget is 144 pt (R2-8, D-LA-144): everything of every state fits, nothing clipped.
        if name.hasPrefix("expanded-") || name.hasPrefix("promax-expanded-") {
            XCTAssertLessThanOrEqual(image.size.height, 144.5, "\(name): \(image.size.height) pt tall")
        }
        // The closed states fill it: 40 to the tile row, 48, 6, the 36 controls, 14 below (D-LA-CORNERS).
        if ["idle", "working", "holding", "offline"].contains(where: { name == "expanded-\($0)" }) {
            XCTAssertEqual(image.size.height, 144, accuracy: 0.5, "\(name): \(image.size.height) pt tall")
        }
        print("render \(name): \(image.size.width) × \(image.size.height) pt")
        return image.size.height
    }
}

/// The captions' lines: broken as CoreText breaks them, at most `lines`, and a cut page ends in "…" after a whole word.
@available(iOS 17.0, *)
@MainActor
final class LinesTests: XCTestCase {
    func testALongPageEndsAfterAWholeWord() throws {
        // The whole reply, not a chunk: longer than four lines whatever the chunks' size.
        let text = RenderTests.replyText + " Y luego seguimos con el modo oscuro, que también tiene lo suyo."
        let lines = Lines.lines(text, width: 344, font: DMSans.ctFont(15, 550), tracking: -0.075, max: 4)
        XCTAssertEqual(lines.count, 4)
        XCTAssertEqual(lines.filter(\.ellipsis).count, 1)
        let last = try XCTUnwrap(lines.last)
        XCTAssertTrue(last.ellipsis)
        let whole = text as NSString
        // The character after the cut is not a letter of the same word.
        let next = whole.substring(with: NSRange(location: last.range.upperBound, length: 1))
        XCTAssertTrue(next.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || ",.;:".contains(next), "cut before \(next)")
        for (a, b) in zip(lines, lines.dropFirst()) {
            XCTAssertEqual(a.range.upperBound, b.range.location, "the lines follow each other")
        }
    }

    func testABlankLineBeforeMoreTextNeverBreaksTheCut() {
        let text = "Primera línea.\n\n\n\n\nY después, mucho más texto que ya no cabe en la página."
        let lines = Lines.lines(text, width: 344, font: DMSans.ctFont(15, 550), tracking: -0.075, max: 4)
        XCTAssertLessThanOrEqual(lines.count, 4)
        for line in lines {
            XCTAssertGreaterThanOrEqual(line.range.length, 0)
            XCTAssertLessThanOrEqual(line.range.upperBound, (text as NSString).length)
        }
        XCTAssertTrue(lines.last?.ellipsis ?? false)
    }

    func testTextWithoutSpacesIsCutBetweenCharacters() {
        let text = String(repeating: "会話の続きをここに表示します", count: 12)
        let lines = Lines.lines(text, width: 344, font: DMSans.ctFont(15, 550), tracking: 0, max: 4)
        XCTAssertEqual(lines.count, 4)
        let last = lines[3]
        XCTAssertTrue(last.ellipsis)
        XCTAssertGreaterThan(last.range.length, 0, "not collapsed to the ellipsis alone")
    }

    func testAShortPageIsWhole() {
        let lines = Lines.lines("Hecho.", width: 344, font: DMSans.ctFont(15, 550), tracking: 0, max: 4)
        XCTAssertEqual(lines.count, 1)
        XCTAssertFalse(lines[0].ellipsis)
        XCTAssertEqual(lines[0].range.length, 6)
    }
}
