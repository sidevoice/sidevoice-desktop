import SwiftUI
import XCTest

@testable import CallActivity

/// The states' icons (`LineGlyph`): the same path data on both platforms, inside their boxes, and every form of them drawn
/// in the real views.
@available(iOS 17.0, *)
@MainActor
final class GlyphTests: XCTestCase {
    /// Android's drawable of each icon it draws.
    static let drawables: [String: LineGlyph] = [
        "listening_bars": .listeningBars, "listening_mic": .listeningMic,
        "transcribing_bars": .transcribingBars, "transcribing_mic": .transcribingMic,
        "speaking": .speaking,
        "working_agent": .workingAgent, "working_hammer": .workingHammer, "working_terminal": .workingTerminal,
    ]

    override func tearDown() {
        VoiceGlyphs.current = .bars
        WorkGlyph.current = .hammer
    }

    func testAndroidDrawsTheSamePaths() throws {
        // mobile/tauri/apple/CallActivity/Tests/CallActivityTests/GlyphTests.swift → mobile/tauri
        var tauri = URL(fileURLWithPath: #filePath).resolvingSymlinksInPath()
        for _ in 0..<5 { tauri.deleteLastPathComponent() }
        let folder = tauri.appendingPathComponent("plugin/android/src/main/res/drawable")
        for (name, glyph) in Self.drawables {
            let xml = try String(contentsOf: folder.appendingPathComponent("ic_state_\(name).xml"), encoding: .utf8)
            XCTAssertTrue(xml.contains("android:pathData=\"\(glyph.path)\""), "\(name): the path differs")
            XCTAssertTrue(xml.contains("android:strokeWidth=\"\(glyph.stroke)\""), "\(name): the stroke differs")
            XCTAssertTrue(xml.contains("android:viewportWidth=\"\(Int(glyph.box.width))\""), "\(name): the box differs")
        }
    }

    func testEveryIconIsWholeAndCentredInItsBox() {
        for (name, glyph) in Self.drawables.merging(["wave_mic": .waveMic], uniquingKeysWith: { a, _ in a }) {
            let box = CGRect(origin: .zero, size: glyph.box)
            let drawn = LineShape(glyph: glyph).path(in: box)
                .strokedPath(StrokeStyle(lineWidth: glyph.stroke, lineCap: .round, lineJoin: .round)).boundingRect
            XCTAssertTrue(box.insetBy(dx: -0.05, dy: -0.05).contains(drawn), "\(name) leaves its box: \(drawn)")
            XCTAssertEqual(drawn.midX, box.midX, accuracy: 1, "\(name) is off-centre")
            XCTAssertEqual(drawn.midY, box.midY, accuracy: 1, "\(name) is off-centre")
        }
    }

    /// Both forms of the person's turn, and the three of working, in every presentation.
    func testEveryForm() throws {
        let renders = RenderTests()
        for form in VoiceGlyphs.allCases {
            VoiceGlyphs.current = form
            for phase in [CallState.Phase.listening, .transcribing] {
                for micOff in [false, true] {
                    let name = "\(phase.rawValue)\(micOff ? "-mic-off" : "")-form-\(form)"
                    try renders.sheet(RenderTests.sample(phase, micOff: micOff), name: name)
                }
            }
        }
        for form in WorkGlyph.allCases {
            WorkGlyph.current = form
            try renders.sheet(RenderTests.sample(.working), name: "working-form-\(form)")
        }
        let icons = HStack(spacing: 24) {
            ForEach(Self.drawables.sorted { $0.key < $1.key }, id: \.key) { _, glyph in
                VStack(spacing: 16) {
                    LineIcon(glyph: glyph, height: 20)
                    LineIcon(glyph: glyph, height: 72)
                }
            }
        }
        try renders.save(icons.foregroundStyle(.white).padding(24).background(Color.black), "icons")
    }
}
