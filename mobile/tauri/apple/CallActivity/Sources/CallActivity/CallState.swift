import Foundation
#if canImport(ActivityKit)
import ActivityKit
#endif

/// The call's Live Activity: no static data (a conversation switch changes everything), only its state.
@available(iOS 16.1, *)
public struct CallActivityAttributes: ActivityAttributes {
    public typealias ContentState = CallState
    public init() {}
}

/// What the activity draws, as the app last told it (HANDOVER §6). Built by the app from the call's surface
/// (`CallActivityApp`); every word in it is the page's, in its language.
public struct CallState: Codable, Hashable {
    /// The app's own states (HANDOVER §0), plus "said", the few seconds after the person's turn is sent: their words, and
    /// nothing of the state under them (D-LA-SAID-PRECEDENCE), in the person's lila.
    public enum Phase: String, Codable, Hashable {
        case idle, listening, transcribing, said, working, speaking, holding, offline
    }

    /// Where the call's audio goes while headphones are connected (D-LA-ROUTE): none without headphones.
    public enum Route: String, Codable, Hashable {
        case headphones, speaker
    }

    /// A creature's still, by its file name in the App Group's stills folder, and `k`, how much of it the body takes.
    public struct Creature: Codable, Hashable {
        public var file: String
        public var k: Double
        public init(file: String, k: Double = 1) {
            self.file = file
            self.k = k
        }
    }

    /// The words the activity draws, resolved by the page in its language.
    public struct Words: Codable, Hashable {
        public var state = ""
        /// Always there: a stale activity draws the offline state with it (D-LA-OFFLINE).
        public var offline = ""
        public var mute = ""
        public var unmute = ""
        /// Skip's short label, and its accessible name.
        public var skip = ""
        public var skipName = ""
        public var cancelSend = ""
        public var hangUp = ""
        /// The audio switch's accessible name, `{route}` in it.
        public var route = ""
        public var speaker = ""
        /// The stack's accessible name, its count in it.
        public var conversations = ""
        public init() {}
    }

    public var phase: Phase = .idle
    public var title = ""
    /// "Opus 5.5", the page's wording of the model.
    public var model = ""
    public var machine = ""
    public var micOff = false
    public var canSkip = false
    public var canCancelSend = false
    /// When the working phase began, for a system timer; none when the page does not know it (never a made-up time).
    public var workingSince: Date?
    public var creature: Creature?
    /// Up to three other conversations, for the stack (a nil still draws an empty face).
    public var others: [Creature?] = []
    public var conversationCount = 0
    public var route: Route?
    /// The connected headphones' name, as the system gives it ("AirPods Pro").
    public var routeName = ""
    /// Speaking: the chunk of the reply the voice is in; said, and after it until they end (`expanded`): a chunk of the
    /// person's words (`TextChunker`: built to fit,
    /// one update per chunk). No karaoke: all of it is drawn at full strength.
    public var text: String?
    public var words = Words()
    /// The page's language (BCP 47), for what the system writes itself on the activity (the working timer);
    /// empty: the device's.
    public var language = ""

    public init() {}

    /// Whether the expanded island draws the speaking layout: the creature and the state's glyph beside the camera, and
    /// below only what the moment has (your pill, your words, the reply). The voice states: listening, transcribing, your
    /// words, speaking.
    public var voiceLayout: Bool {
        [.listening, .transcribing, .said, .speaking].contains(phase)
    }

    /// The person's open turn, which the app shows as their pill.
    public var personsTurn: Bool {
        phase == .listening || phase == .transcribing
    }

    /// The state's accessible name: its word. None once your words are sent: the page has no word for the tick, and another state's
    /// would be wrong.
    public var name: String {
        phase == .said ? "" : words.state
    }

    /// The compact and the minimal island's accessible name: the state's, and that the mic is off while its glyph says so. The
    /// other presentations have the mute button, whose name says it.
    public var islandName: String {
        [name, mutedBadge ? MutedWord.of(language) : ""].filter { !$0.isEmpty }.joined(separator: ", ")
    }

    /// What the expanded island draws, the only place your words show: they go on there until their last chunk has had its time
    /// (D-LA-SAID-PRECEDENCE; `TextPager.Page.held`), while everything else, once the page's 3 s of the tick are over, already
    /// says what the call is doing.
    public var expanded: CallState {
        guard text != nil, TextPager.holds(phase) else { return self }
        var state = self
        state.phase = .said
        return state
    }

    /// Whether the faces wear the mic-off badge (and the compact its glyph): the mic off, but never while offline.
    public var mutedBadge: Bool {
        micOff && phase != .offline
    }

    /// The locale the system's own words on the activity follow: the page's language, else the device's.
    public var locale: Locale {
        language.isEmpty ? .current : Locale(identifier: language)
    }

    /// The state a stale activity draws (`context.isStale`: the app has stopped updating it): offline, with its word
    /// (D-LA-OFFLINE). There is no stale text of its own.
    public var stale: CallState {
        var state = self
        state.phase = .offline
        state.words.state = words.offline
        state.text = nil
        state.canSkip = false
        state.canCancelSend = false
        state.workingSince = nil
        return state
    }

    /// The audio switch's accessible name: the page's words with the output's name in them.
    public var routeLabel: String {
        let name = route == .speaker ? words.speaker : routeName
        return words.route.replacingOccurrences(of: "{route}", with: name)
    }
}

/// "You are muted", for the mic-off glyph where no button says it. The page does not send it with its words, so it is copied from
/// its catalogue (sidevoice-web v0.41.1, `card.youAreMuted`).
enum MutedWord {
    static let words = [
        "de": "Du bist stummgeschaltet", "en": "You are muted", "es": "Estás silenciado", "fr": "Votre micro est coupé",
        "hi": "आप म्यूट हैं", "it": "Microfono silenziato", "ja": "ミュート中です", "ko": "음소거 중이에요",
        "pl": "Mikrofon wyciszony", "pt-BR": "Seu microfone está silenciado", "zh-Hans": "你已静音",
    ]

    /// In `language` (BCP 47; empty: the device's), whatever its region; English for one the app does not speak.
    static func of(_ language: String) -> String {
        let tag = language.isEmpty ? Locale.preferredLanguages.first ?? "en" : language
        let base = { (tag: String) in tag.split(separator: "-").first.map { $0.lowercased() } }
        return words[tag] ?? words.first { base($0.key) == base(tag) }?.value ?? words["en"]!
    }
}

/// Where the app keeps the creatures' stills for the activity: the App Group's container, `call-stills/`
/// (mobile/tauri/plugin/src/call_surface.rs, `stills_dir`), shared with the widget extension.
public enum CallStills {
    public static let appGroup = "group.ai.sidevoice.mobile"
    static let folder = "call-stills"

    /// Overrides the folder (the render tests' fixtures).
    public static var directory: URL? = FileManager.default
        .containerURL(forSecurityApplicationGroupIdentifier: appGroup)?
        .appendingPathComponent(folder, isDirectory: true)

    static func url(_ file: String) -> URL? {
        guard !file.isEmpty, !file.contains("/") else { return nil }
        return directory?.appendingPathComponent(file)
    }
}
