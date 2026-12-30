import SwiftUI

// The presentations (HANDOVER §4–§5, sizes and offsets from spec/GEOMETRY.md): the Lock Screen card and the Dynamic
// Island's expanded (variant B: everything below the camera), compact and minimal views. Never text or transcripts on the
// Lock Screen (D-LA-NO-TEXT-LOCKED); texts end in an ellipsis everywhere.

/// The Lock Screen card: the tile, the conversation, its model and machine, the state with the action it offers (skip while
/// the agent speaks, cancel send during the person's turn: the operator's option B); the audio switch while headphones are
/// connected; mute, the other conversations and hang up, the same row in every state. 14 pt in from the card's edge.
@available(iOS 16.1, *)
public struct LockCard: View {
    public var state: CallState
    @Environment(\.colorScheme) private var scheme
    @Environment(\.isLuminanceReduced) private var reduced

    public init(state: CallState) {
        self.state = state
    }

    public var body: some View {
        let palette = Palette(dark: scheme == .dark)
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top, spacing: 12) {
                CreatureTile(state: state, size: 64, palette: palette)
                VStack(alignment: .leading, spacing: 0) {
                    HStack(alignment: .top, spacing: 12) {
                        VStack(alignment: .leading, spacing: 0) {
                            Text(state.title)
                                .font(DMSans.font(17, 700)).tracking(-0.17)
                                .foregroundStyle(palette.text)
                                .line(24.98)
                                .padding(.top, 1)
                            Text(subtitle)
                                .font(DMSans.font(13, 400))
                                .foregroundStyle(palette.text2)
                                .line(19.11)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        if state.route != nil {
                            ActionButton(action: .route) {
                                RoundButtonFace(size: 30, fill: palette.button, ink: palette.text2) {
                                    RouteIcon(route: state.route, size: 16)
                                }
                            }
                            .accessibilityLabel(state.routeLabel)
                            .padding(.top, -2)
                        }
                    }
                    // The state, and at its end the action it offers; 28 pt in every state, so the card keeps its height.
                    // In the person's turn and while their words are sent, nothing here: the pill, over the row below.
                    HStack(spacing: 8) {
                        if state.phase.named {
                            StateLine(state: state, palette: palette, size: 15, lineHeight: 22.05)
                            Spacer(minLength: 0)
                            SkipPill(state: state, fill: palette.button, ink: palette.text, reduced: reduced)
                        }
                    }
                    .frame(height: 28)
                }
            }
            .frame(height: 73.09, alignment: .top)
            // The pill, in the middle of the card, over the state's row, 4 pt above the buttons. One view in its three states
            // (they speak, it is transcribed, it is sent), so each turns into the next. Your words themselves are never on the
            // Lock Screen (D-LA-NO-TEXT-LOCKED), nor what the call does under them (D-LA-SAID-PRECEDENCE).
            .overlay(alignment: .bottom) {
                if !state.phase.named {
                    VoicePill(state: state, palette: palette).offset(y: 8)
                }
            }
            HStack(spacing: 8) {
                // A button never ends in an ellipsis: its label whole, or its glyph alone (same colours, same name).
                ViewThatFits(in: .horizontal) {
                    ActionButton(action: .mute) {
                        MutePill(state: state, micOff: state.micOff, palette: palette, reduced: reduced)
                    }
                    .accessibilityLabel(state.micOff ? state.words.unmute : state.words.mute)
                    ActionButton(action: .mute) {
                        RoundButtonFace(
                            size: 40, fill: state.micOff ? palette.mutedFill : palette.button,
                            ink: state.micOff ? palette.mutedInk : palette.text
                        ) { (state.micOff ? AppIcon.micOff : .mic).image(19) }
                    }
                    .accessibilityLabel(state.micOff ? state.words.unmute : state.words.mute)
                }
                Spacer(minLength: 0)
                OthersStack(state: state, palette: palette)
                // Hang up never gives way.
                ActionButton(action: .hangUp) {
                    RoundButtonFace(size: 40, fill: Ink.hangUp, ink: .white) { AppIcon.hangUp.image(20) }
                }
                .accessibilityLabel(state.words.hangUp)
                .fixedSize()
                .layoutPriority(1)
            }
            .frame(height: 40)
        }
        .padding(14)
        .environment(\.locale, state.locale)
    }

    private var subtitle: String {
        [state.model, state.machine].filter { !$0.isEmpty }.joined(separator: " · ")
    }
}

/// "Saltar", while the agent speaks, as a 28-pt pill (the Lock Screen's state line; under the island's reply). Its label is the
/// page's, whole.
@available(iOS 16.1, *)
struct SkipPill: View {
    var state: CallState
    var fill: Color
    var ink: Color
    var reduced = false

    var body: some View {
        if state.phase == .speaking, state.canSkip {
            ActionPill(action: .skip, label: state.words.skip, fill: fill, ink: ink, reduced: reduced) { AppIcon.skip.image(14) }
                .accessibilityLabel(state.words.skipName)
        }
    }
}

/// A 28-pt pill: a 13-pt glyph and its label (13 pt, 650), 9 and 11 in from its ends, never squeezed.
@available(iOS 16.1, *)
struct ActionPill<Glyph: View>: View {
    var action: CallControl
    var label: String
    var fill: Color
    var ink: Color
    var reduced = false
    @ViewBuilder var glyph: () -> Glyph

    var body: some View {
        ActionButton(action: action) {
            HStack(spacing: 5) {
                glyph().frame(width: 13, height: 13)
                Text(label)
                    .font(DMSans.font(13, 650))
                    .lineLimit(1)
                    .fixedSize()
            }
            .foregroundStyle(ink)
            .padding(.leading, 9)
            .padding(.trailing, 11)
            .frame(height: 28)
            .background(Capsule().fill(reduced ? Color.clear : fill))
        }
        .fixedSize()
        .layoutPriority(1)
    }
}

/// Mute's pill: "Silenciar" on the neutral fill, or "Activar micrófono" in the app's red while the mic is off.
@available(iOS 16.1, *)
struct MutePill: View {
    var state: CallState
    var micOff: Bool
    var palette: Palette
    var reduced: Bool

    var body: some View {
        let ink = micOff ? palette.mutedInk : palette.text
        let fill = micOff ? palette.mutedFill : palette.button
        HStack(spacing: 6) {
            (micOff ? AppIcon.micOff : .mic).image(17)
            Text(micOff ? state.words.unmute : state.words.mute)
                .font(DMSans.font(14, 650))
                .lineLimit(1)
                .fixedSize()
                .frame(height: 20.58)
        }
        .foregroundStyle(ink)
        .padding(.leading, 12)
        .padding(.trailing, 15)
        .frame(height: 40)
        .background(Capsule().fill(reduced ? Color.clear : fill))
    }
}

/// The expanded island's content below the camera (variant B, D-LA-EXPANDED-B): the header and the controls; in the voice
/// states (the speaking layout: `ExpandedLeading`, `ExpandedTrailing`) your pill, your words or the reply alone. The island
/// adds its edges.
@available(iOS 16.1, *)
public struct ExpandedBody: View {
    public var state: CallState

    public init(state: CallState) {
        self.state = state
    }

    /// The island's geometry (R2-7, R2-8), made deterministic: the widget zeroes the system's margins at the sides and the
    /// bottom (`contentMargins`, iOS 17), so these paddings are all there is there: 18 at the sides, 14 below. The device
    /// clips the content about 13.3 pt above the island's bottom edge, so nothing ends lower than 14. The bottom band
    /// (anything whose bottom lies within 36 pt of the island's bottom: the controls, the pill, Saltar, and the text lines
    /// there) keeps 26 from the sides, Saltar 30, clear of the device's rounder corners (D-LA-CORNERS). The top is the
    /// system's: its `.bottom` region starts below the camera row (36.7 pt measured on a 17 Pro Max; `cameraRow` is the
    /// gallery's 36), and `top` takes it to 40 from the island's edge. The budget is 144 pt (D-LA-144), so each state's
    /// content fits in the 90 under that (`room`): the reply is three lines, your words five, and the gaps are what gives
    /// first, never a line of text or a button.
    public var body: some View {
        Group { content }
            .environment(\.locale, state.locale)
            .padding(.horizontal, Self.side)
            .padding(.top, Self.top)
            .padding(.bottom, Self.bottom)
    }

    public static let side: CGFloat = 18
    /// The bottom band's distance from the island's sides (D-LA-CORNERS): `side` and `bandInset`.
    public static let corner: CGFloat = 26
    static let bandInset: CGFloat = corner - side
    /// Saltar's: at 26 the Simulator still cut its bottom-right end (D-LA-CORNERS allows 28 or 30; 28 measured marginal).
    static let skipInset: CGFloat = 30 - side
    /// What the system leaves above the `.bottom` region (the camera's row), which the render tests reproduce.
    public static let cameraRow: CGFloat = 36
    /// The gap from the camera row to the first element: 40 pt from the island's edge in all.
    public static let top: CGFloat = 4

    /// Below every state, the closed states' row too (D-LA-CORNERS).
    public static let bottom: CGFloat = 14
    /// What is under the camera row, within the budget: 144 - 36 - 4 - 14.
    static let room: CGFloat = 90

    @ViewBuilder
    private var content: some View {
        switch state.phase {
        case .speaking:
            Reply(state: state)
        case .listening, .transcribing:
            // The speaking layout (the face and the glyph are the regions beside the camera): only your pill, in the
            // middle of what is under the camera row. No header.
            VoicePill(state: state, palette: .island)
                .frame(maxWidth: .infinity)
                .frame(height: Self.room)
        case .said:
            // Only your words, whole: five lines fill the room under the camera row, 26 from the sides (D-LA-CORNERS).
            Lines(
                text: state.text ?? "", size: 15, weight: 550, lineHeight: 18, lines: TextChunker.saidLines,
                ink: Palette.island.text)
                .padding(.horizontal, Self.bandInset)
        case .idle, .working, .holding, .offline:
            // 6 between the header and the row, so the row's 14 below still fits 144 (D-LA-CORNERS).
            VStack(spacing: 6) {
                ClosedHeader(state: state)
                HStack(spacing: 8) {
                    ActionButton(action: .mute) {
                        RoundButtonFace(
                            size: 36, fill: state.micOff ? Palette.island.mutedFill : Palette.island.button,
                            ink: state.micOff ? Palette.island.mutedInk : Palette.island.text
                        ) { (state.micOff ? AppIcon.micOff : .mic).image(19) }
                    }
                    .accessibilityLabel(state.micOff ? state.words.unmute : state.words.mute)
                    if state.route != nil {
                        ActionButton(action: .route) {
                            RoundButtonFace(size: 30, fill: Palette.island.button, ink: Palette.island.text) {
                                RouteIcon(route: state.route, size: 15)
                            }
                        }
                        .accessibilityLabel(state.routeLabel)
                    }
                    Spacer(minLength: 0)
                    ActionButton(action: .hangUp) {
                        RoundButtonFace(size: 36, fill: Ink.hangUp, ink: .white) { AppIcon.hangUp.image(20) }
                    }
                    .accessibilityLabel(state.words.hangUp)
                }
                .frame(height: 36)
                .padding(.horizontal, Self.bandInset)
            }
        }
    }
}

/// Idle, working, can't receive, offline: tile 48, the conversation and the state (the model and the machine stay on the
/// Lock Screen card: the island has no room for them), the stack.
@available(iOS 16.1, *)
struct ClosedHeader: View {
    var state: CallState

    var body: some View {
        let palette = Palette.island
        HStack(alignment: .center, spacing: 12) {
            CreatureTile(state: state, size: 48, palette: palette)
            VStack(alignment: .leading, spacing: 0) {
                Text(state.title)
                    .font(DMSans.font(16, 700)).tracking(-0.16)
                    .foregroundStyle(palette.text)
                    .line(23.52)
                StateLine(state: state, palette: palette, size: 14, lineHeight: 20.58)
                    .padding(.top, 1.99)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            OthersStack(state: state, palette: palette)
        }
        .frame(height: 48)
    }
}

/// The person's turn as the app's pill (sidevoice-web, TurnPill): its lines (`TurnLines`), and the × that takes the turn back,
/// whose room stays while it cannot be. On the Lock Screen card, in the middle, the sent tick too, in the middle of the same pill:
/// it never changes size, so nothing moves sideways as one state turns into the next. Under the camera row in the expanded island.
@available(iOS 16.1, *)
struct VoicePill: View {
    var state: CallState
    var palette: Palette
    @Environment(\.isLuminanceReduced) private var reduced
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    static let height: CGFloat = 34
    static let width: CGFloat = 79
    /// The lines' middle and the ×'s, from the pill's.
    private static let lines: CGFloat = -12.8
    private static let cancel: CGFloat = 19
    /// What the × answers to: the 44 pt a finger needs, out of the pill above, below and at its end. A point higher than the ×
    /// itself, so it ends where the card's mute begins, 4 pt under the pill.
    static let touch: CGFloat = 44

    var body: some View {
        ZStack {
            Capsule().fill(reduced ? Color.clear : palette.pill)
            TurnLines(phase: state.phase, size: 21)
                .offset(x: state.phase == .said ? 0 : Self.lines)
                .animation(reduceMotion || reduced ? nil : TurnLines.turning, value: state.phase)
                .modifier(Named(name: state.name))
        }
        .foregroundStyle(palette.pillInk)
        .frame(width: Self.width, height: Self.height)
        .overlay {
            if state.personsTurn, state.canCancelSend {
                ActionButton(action: .cancelSend) {
                    AppIcon.cancel.image(17)
                        .foregroundStyle(palette.pillInk)
                        .offset(y: 1)
                        .frame(width: Self.touch, height: Self.touch)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel(state.words.cancelSend)
                .fixedSize()
                .offset(x: Self.cancel, y: -1)
            }
        }
    }
}

/// Speaking: the reply's chunk, 15 on 18, three lines, all at full strength (no karaoke), 26 from the island's sides; Saltar
/// 4 pt below it, right, 30 from the island's side (D-LA-CORNERS), the Lock Screen's pill.
/// The creature beside the camera is `ExpandedLeading`'s.
@available(iOS 16.1, *)
struct Reply: View {
    var state: CallState

    var body: some View {
        VStack(alignment: .trailing, spacing: 4) {
            Lines(
                text: state.text ?? "", size: 15, weight: 550, tracking: -0.075, lineHeight: 18, lines: TextChunker.replyLines,
                ink: Palette.island.text)
                .padding(.horizontal, ExpandedBody.bandInset)
            if state.canSkip {
                SkipPill(state: state, fill: Palette.island.button, ink: Palette.island.text)
                    .padding(.trailing, ExpandedBody.skipInset)
            } else {
                Color.clear.frame(height: 28)
            }
        }
    }
}

/// Expanded, leading: the creature of the voice states (listening, transcribing, your words, speaking: they share the
/// speaking layout), a 30-pt circle beside the camera, 28 pt from the island's edge (B's 18 and 10). It has its own region
/// because the device clips `.bottom`'s content at that region's top, below the camera row; 30 pt stays within the row
/// (36.7 measured), so it never pushes `.bottom` down. Empty in every other state.
@available(iOS 16.1, *)
public struct ExpandedLeading: View {
    public var state: CallState

    public init(state: CallState) {
        self.state = state
    }

    public static let face: CGFloat = 30
    public static let inset: CGFloat = ExpandedBody.side + 10

    public var body: some View {
        if state.voiceLayout {
            RoundFace(state: state, size: Self.face)
                .padding(.leading, Self.inset)
        }
    }
}

/// Expanded, trailing: while the reply or your words fill the room below, the state's icon, 22 pt from the island's edge, centred
/// on the creature's row. Not in the person's turn: its icon is in the pill below. With its word before it when the state
/// says it (`Phase.named`) and it fits whole between the camera and the island's end.
@available(iOS 16.1, *)
public struct ExpandedTrailing: View {
    public var state: CallState

    public init(state: CallState) {
        self.state = state
    }

    public static let inset: CGFloat = 22
    /// The room from the camera (125 pt, 8 clear of it) to `inset`, on the narrowest island (371 pt).
    static let room: CGFloat = 93

    public var body: some View {
        if state.voiceLayout, !state.personsTurn {
            Group {
                if state.phase.named {
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 5) {
                            Text(state.words.state).font(DMSans.font(13, 650)).foregroundStyle(Palette.island.text)
                                .lineLimit(1).fixedSize()
                            icon.accessibilityHidden(true)
                        }
                        icon.modifier(Named(name: state.name))
                    }
                    .frame(width: Self.room, alignment: .trailing)
                } else {
                    icon.modifier(Named(name: state.name))
                }
            }
            .frame(height: ExpandedLeading.face)
            .padding(.trailing, Self.inset)
        }
    }

    private var icon: some View { StateGlyph(phase: state.phase, size: 22) }
}

/// Compact, leading: the face, a 26-pt circle with the whole creature.
@available(iOS 16.1, *)
public struct CompactLeading: View {
    public var state: CallState

    public init(state: CallState) {
        self.state = state
    }

    public var body: some View {
        RoundFace(state: state, size: 26)
    }
}

/// Compact, trailing: the state's icon, after a red mic-off glyph while the mic is off. No words: they
/// do not fit.
@available(iOS 16.1, *)
public struct CompactTrailing: View {
    public var state: CallState
    @Environment(\.isLuminanceReduced) private var reduced

    public init(state: CallState) {
        self.state = state
    }

    public var body: some View {
        HStack(spacing: 6) {
            if state.mutedBadge {
                AppIcon.micOff.image(18).foregroundStyle(Ink.micOffGlyph)
            }
            StateGlyph(phase: state.phase)
        }
        .modifier(Named(name: state.name))
        .modifier(StillOnAlwaysOn(reduced: reduced))
        .environment(\.locale, state.locale)
    }
}

/// Minimal: the face (24, whole) in a 30-pt ring of 2 pt in the state's light, and the state's icon on a badge at its foot, so
/// that the state is never the ring's colour alone (none while idle; offline strikes the face); the mic off as a badge opposite.
@available(iOS 16.1, *)
public struct MinimalFace: View {
    public var state: CallState

    public init(state: CallState) {
        self.state = state
    }

    public var body: some View {
        let tone = Tone.of(state.phase, dark: true)
        ZStack {
            Circle().strokeBorder(tone.light, lineWidth: 2).frame(width: 34, height: 34)
            RoundFace(state: state, size: 24)
        }
        .frame(width: 34, height: 34)
        .overlay {
            if state.phase == .offline {
                // Offline: the face struck through, a grey bar edged in the island's black.
                ZStack {
                    Capsule().fill(Color.black).frame(width: 5.5, height: 37)
                    Capsule().fill(Color(hex: 0xb8b8c0)).frame(width: 2.5, height: 34)
                }
                .rotationEffect(.degrees(-45))
            }
        }
        // The badges stay inside the island's circle (it clips anything outside).
        .overlay(alignment: .bottomTrailing) {
            if state.phase != .idle, state.phase != .offline {
                // The lines are wider than the other icons: smaller, they stay inside their circle.
                StateGlyph(phase: state.phase, size: state.personsTurn ? 9 : 11)
                    .frame(width: 15, height: 15)
                    .background(Circle().fill(Color.black))
                    .offset(x: -1.5, y: -1.5)
            }
        }
        .overlay(alignment: .bottomLeading) {
            if state.mutedBadge {
                MicBadge(size: 12, glyph: 8, ring: .black, ringWidth: 1.5).offset(x: 2.33, y: -2.33)
            }
        }
        .modifier(Named(name: state.name))
    }
}

/// One element for VoiceOver, named by the state's word; none while there is no word (the sent tick).
@available(iOS 16.1, *)
struct Named: ViewModifier {
    var name: String

    func body(content: Content) -> some View {
        content.accessibilityElement(children: .ignore).accessibilityLabel(name).accessibilityHidden(name.isEmpty)
    }
}

/// Nothing moves on Always-On (HANDOVER §5).
@available(iOS 16.1, *)
struct StillOnAlwaysOn: ViewModifier {
    var reduced: Bool

    func body(content: Content) -> some View {
        if #available(iOS 17.0, *) {
            content.symbolEffectsRemoved(reduced).transaction { if reduced { $0.disablesAnimations = true } }
        } else {
            content.transaction { if reduced { $0.disablesAnimations = true } }
        }
    }
}
