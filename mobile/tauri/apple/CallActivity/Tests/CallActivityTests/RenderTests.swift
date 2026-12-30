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
            // Your words have no state line (D-LA-SAID-PRECEDENCE): the page sends none.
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

    /// The state in words and as its icon (`StateDisplay`), every state, in Spanish and English, on every presentation: what
    /// the two versions of the card are compared by. The Lock Screen's tinted look is a stand-in (one hue over a grey copy):
    /// it says whether the state still reads without its colour, not what the system draws. The card keeps one height.
    func testBothStateDisplays() throws {
        defer { StateDisplay.current = .words }
        for (version, display) in [("words", StateDisplay.words), ("icon", .icon)] {
            StateDisplay.current = display
            var heights: Set<CGFloat> = []
            for phase in Self.phases {
                for english in [false, true] {
                    var state = Self.sample(phase)
                    if english { state = Self.english(state) }
                    let name = "\(phase.rawValue)-\(english ? "en" : "es")"
                    heights.insert(try save(lock(state, dark: false), "lock-\(version)-light-\(name)"))
                    heights.insert(try save(lock(state, dark: true), "lock-\(version)-dark-\(name)"))
                    try save(expanded(state), "expanded-\(version)-\(name)")
                    guard !english else { continue }
                    try save(
                        lock(state, dark: true).grayscale(1).colorMultiply(Color(hex: 0xffc9a3)), "lock-\(version)-tinted-\(name)")
                    try save(lock(Self.sample(phase, micOff: true), dark: false), "lock-\(version)-light-mic-off-\(name)")
                    try save(
                        lock(state, dark: true).environment(\.isLuminanceReduced, true), "lock-\(version)-always-on-\(name)")
                }
            }
            // A turn that cannot be taken back: no button that does nothing, and its room kept.
            var held = Self.sample(.transcribing)
            held.canCancelSend = false
            heights.insert(try save(lock(held, dark: true), "lock-\(version)-dark-transcribing-no-cancel"))
            try save(expanded(held), "expanded-\(version)-transcribing-no-cancel")
            XCTAssertEqual(heights.count, 1, "\(version): the card changes height between states: \(heights)")
        }
    }

    /// The icon with its word (working, speaking) in every language of the app: the words the page sends (sidevoice-web,
    /// i18n/locales). Nothing is cut on the Lock Screen card, beside Saltar or a long call's timer, down to the narrowest
    /// iPhone's card.
    func testNamedIconsFitInEveryLanguage() throws {
        StateDisplay.current = .named
        defer { StateDisplay.current = .words }
        for (language, working, speaking, skip) in Self.languages {
            for phase in [CallState.Phase.working, .speaking] {
                var state = Self.sample(phase)
                state.language = language
                state.words.state = phase == .working ? working : speaking
                state.words.skip = skip
                try save(lock(state, dark: true), "lock-named-dark-\(phase.rawValue)-\(language)")
                try save(lock(state, dark: false), "lock-named-light-\(phase.rawValue)-\(language)")
                try save(lock(state, dark: true, width: 351), "lock-named-narrow-\(phase.rawValue)-\(language)")
                try save(expanded(state), "expanded-named-\(phase.rawValue)-\(language)")
                if phase == .working { state.workingSince = Date().addingTimeInterval(-4000) }
                let line = try width(StateLine(state: state, palette: Palette(dark: true), size: 15, lineHeight: 22.05))
                let action = try width(StateAction(state: state, fill: .black, ink: .white))
                // The card's paddings (14 a side), the tile (64) and its gap (12), the state's gap to the action (8).
                let room: CGFloat = 351 - 28 - 64 - 12 - 8
                XCTAssertLessThanOrEqual(line + action, room, "\(language) \(phase.rawValue): cut on the narrowest card")
            }
        }
        for phase in [CallState.Phase.working, .speaking] {
            let state = Self.sample(phase)
            try save(
                lock(state, dark: true).grayscale(1).colorMultiply(Color(hex: 0xffc9a3)), "lock-named-tinted-\(phase.rawValue)-es")
            try save(lock(Self.sample(phase, micOff: true), dark: false), "lock-named-light-mic-off-\(phase.rawValue)-es")
            try save(
                lock(state, dark: true).environment(\.isLuminanceReduced, true), "lock-named-always-on-\(phase.rawValue)-es")
        }
    }

    /// Working, speaking and skip.
    static let languages = [
        ("es", "Trabajando", "Hablando", "Saltar"), ("en", "Working", "Speaking", "Skip"),
        ("de", "Arbeitet", "Spricht", "Überspringen"), ("fr", "Au travail", "Parle", "Passer"),
        ("hi", "काम कर रहा है", "बोल रहा है", "छोड़ें"), ("it", "Al lavoro", "Sta parlando", "Salta"),
        ("ja", "作業中", "発話中", "スキップ"), ("ko", "작업 중", "말하는 중", "건너뛰기"),
        ("pl", "Pracuje", "Mówi", "Pomiń"), ("pt-BR", "Trabalhando", "Falando", "Pular"),
        ("zh-Hans", "工作中", "正在说话", "跳过"),
    ]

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
                for phase in [CallState.Phase.speaking, .listening, .transcribing, .working, .said, .idle] {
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
