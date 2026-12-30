import XCTest

/// The Live Activity's buttons tapped where the person taps them, on the Lock Screen card and in the expanded island, the
/// real way: the system runs the button's intent in the harness app, whose call's stand-in (App/CallStandIn.swift) is the
/// class the intent hands the action to, and answers as the app's call would. Each test asserts that the stand-in was asked
/// for the action (`harness.actions`, read from the app afterwards) and that the activity shows the answer: the new mic
/// state within 10 s of the tap (the face is the activity's: the system draws the app's update 1.5 to over 8 s after the tap on the Simulator) and still 3 s
/// after it, the old one gone; the card gone within 10 s (the system draws its end as late as a mute's face); the next state
/// after a skip or a cancel within 5 s (a button's intent takes about a second to run, and its tap closes the island). Mute's rule (desktop#430): a tap does
/// what the card showed, so Silenciar mutes and Activar micrófono unmutes. Light appearance only.
///
/// Not tapped: the audio switch, which the activity draws only while headphones are connected, and the Simulator has none.
final class LiveActivityButtons: XCTestCase {
    let es = Texts.of(.es)
    /// Whether the first Lock Screen after boot has been seen (it shows no card, and asks to allow Live Activities).
    static var warm = false

    enum Place: String {
        case lock, island
    }

    override func setUpWithError() throws {
        continueAfterFailure = true
        let appearance = ProcessInfo.processInfo.environment["LA_APPEARANCE"] ?? "light"
        try XCTSkipIf(appearance != "light", "the buttons are tapped in light appearance only")
        if !Self.warm {
            Self.warm = true
            XCTContext.runActivity(named: "warm-up") { _ in
                guard call(Fixture.details("idle")) != nil else { return }
                showLockScreen()
                XCUIDevice.shared.press(.home)
                settle(1)
            }
        }
    }

    // MARK: the Lock Screen card

    func testLockScreenMute() {
        guard let app = call(Fixture.details("listening")) else { return }
        showLockScreen()
        tap(es.mute, in: .lock, sees: control(es.unmute), mic: true)
        tap(es.unmute, in: .lock, sees: control(es.mute), mic: true)
        XCUIDevice.shared.press(.home)
        settle(1)
        assertMutes(heard(app), [true, false])
    }

    func testLockScreenHangUp() {
        guard let app = call(Fixture.details("working")) else { return }
        showLockScreen()
        tap(es.hangUp, in: .lock, gone: true)
        XCUIDevice.shared.press(.home)
        settle(1)
        XCTAssertEqual(heard(app), ["hang-up"])
    }

    /// The pill's ×: what it answers to is as large as a finger needs, larger than the pill (44, but for the frame's rounding).
    func testLockScreenCancelSend() {
        guard let app = call(Fixture.details("transcribing"), answers: ["cancel-send": Fixture.details("idle")]) else { return }
        showLockScreen()
        let cancel = control(es.cancelSend)
        XCTAssertGreaterThanOrEqual(cancel.frame.height, 43.5, "\(cancel.frame)")
        XCTAssertGreaterThanOrEqual(cancel.frame.width, 43.5, "\(cancel.frame)")
        tap(es.cancelSend, in: .lock, sees: state(es.states["idle"]!), retry: true)
        XCUIDevice.shared.press(.home)
        settle(1)
        XCTAssertEqual(heard(app), ["cancel-send"])
    }

    func testLockScreenSkip() {
        guard let app = call(Fixture.details("speaking"), answers: ["skip": Fixture.details("listening")]) else { return }
        showLockScreen()
        tap(es.skipName, in: .lock, sees: state(es.states["listening"]!))
        XCUIDevice.shared.press(.home)
        settle(1)
        XCTAssertEqual(heard(app), ["skip"])
    }

    // MARK: the expanded island (mute and hang up while closed, skip while speaking, × while listening)

    func testIslandMute() {
        guard let app = call(Fixture.details("working")) else { return }
        openIsland()
        tap(es.mute, in: .island, sees: control(es.unmute), mic: true)
        tap(es.unmute, in: .island, sees: control(es.mute), mic: true)
        assertMutes(heard(app), [true, false])
    }

    func testIslandHangUp() {
        guard let app = call(Fixture.details("working")) else { return }
        openIsland()
        tap(es.hangUp, in: .island, gone: true)
        XCTAssertEqual(heard(app), ["hang-up"])
    }

    func testIslandSkip() {
        guard let app = call(Fixture.details("speaking"), answers: ["skip": Fixture.details("listening")]) else { return }
        openIsland()
        tap(es.skipName, in: .island, sees: control(es.cancelSend))
        XCTAssertEqual(heard(app), ["skip"])
    }

    func testIslandCancelSend() {
        guard let app = call(Fixture.details("listening"), answers: ["cancel-send": Fixture.details("idle")]) else {
            return
        }
        openIsland()
        tap(es.cancelSend, in: .island, sees: control(es.mute), retry: true)
        XCTAssertEqual(heard(app), ["cancel-send"])
    }

    // MARK: helpers

    /// The harness app started on `details`, its stand-in answering `answers` (details by action); nil, failed, if the
    /// activity did not start.
    func call(_ details: [String: Any], answers: [String: [String: Any]] = [:]) -> XCUIApplication? {
        let app = XCUIApplication()
        app.launchEnvironment["LA_FIXTURE"] = Self.json(details)
        app.launchEnvironment["LA_ANSWERS"] = Self.json(answers)
        let said = start(app)
        guard said == "started" else {
            XCTFail("the activity did not start (\(said))")
            return nil
        }
        return app
    }

    /// The app in the background, the island expanded.
    func openIsland() {
        XCUIDevice.shared.press(.home)
        settle(1.5)
        expandIsland()
    }

    /// A button of the activity, by its accessibility label.
    func control(_ label: String) -> XCUIElement {
        springboard.buttons.matching(NSPredicate(format: "label == %@", label)).firstMatch
    }

    /// The activity's state, by its accessible name, which starts with `prefix` (a state's name, before its timer): its word, or
    /// the person's pill, which is named by it.
    func state(_ prefix: String) -> XCUIElement {
        springboard.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH %@", prefix)).firstMatch
    }

    /// Taps the control labelled `label` in `place`, then asserts what the activity shows:
    /// - `mic`: `sees` within 10 s (the button has no face of its own: the app's update, as the system draws it), and still 3 s after it is shown, with no control labelled `label` left (the face holds);
    /// - otherwise `sees` within 5 s (a button's intent takes about a second to run), in the island opened again: a
    ///   button's tap closes it;
    /// - `gone`: no card within 10 s, drawn as late as a mute's face (the island closed and opened again first).
    ///
    /// `retry`: when `sees` is not shown, tapped once more before failing, and the retry logged (the island's ×: now and
    /// then its intent never arrives on the Simulator).
    func tap(
        _ label: String, in place: Place, sees: XCUIElement? = nil, mic: Bool = false, gone: Bool = false,
        retry: Bool = false
    ) {
        let step = "\(name) \(place.rawValue) \(label)"
        var button = control(label)
        if !button.exists, place == .island {
            // The island may have closed after an earlier tap.
            expandIsland()
            button = control(label)
        }
        guard button.exists else {
            fail(step, "no control labelled \(label)")
            return
        }
        button.tap()
        if gone {
            if place == .island {
                // An expanded island goes on drawing an activity ended under it: closed, then opened again.
                settle(2)
                XCUIDevice.shared.press(.home)
                settle(1)
                expandIsland()
            }
            if !disappears(control(es.hangUp), within: 10) { fail(step, "the card is still there 10 s after") }
            return
        }
        guard let sees else { return }
        if mic {
            guard let after = appears(sees, within: 10) else {
                fail(step, "not shown within 10 s")
                return
            }
            XCTContext.runActivity(named: "\(step): shown \(String(format: "%.2f", after)) s after the tap") { _ in }
            settle(3)
            if !sees.exists || control(label).exists {
                fail(step, "shown, then gone 3 s later: the face went back")
            }
            return
        }
        if place == .island {
            settle(2)
            expandIsland()
        }
        guard let after = appears(sees, within: 5) else {
            if retry {
                let why = "\(step): not shown within 5 s, tapped once more (the intent may not have arrived)"
                NSLog("LA buttons: retry: %@", why)
                XCTContext.runActivity(named: "retry: \(why)") { _ in }
                tap(label, in: place, sees: sees)
            } else {
                fail(step, "not shown within 5 s")
            }
            return
        }
        XCTContext.runActivity(named: "\(step): shown \(String(format: "%.2f", after)) s after looking") { _ in }
    }

    /// The seconds after which `element` was found, by a query begun within `limit` s; nil if none found it.
    func appears(_ element: XCUIElement, within limit: TimeInterval) -> TimeInterval? {
        let tapped = Date()
        while Date().timeIntervalSince(tapped) <= limit {
            if element.exists { return Date().timeIntervalSince(tapped) }
            settle(0.1)
        }
        return nil
    }

    /// Whether `element` was gone by a query begun within `limit` s.
    func disappears(_ element: XCUIElement, within limit: TimeInterval) -> Bool {
        let tapped = Date()
        while Date().timeIntervalSince(tapped) <= limit {
            if !element.exists { return true }
            settle(0.2)
        }
        return false
    }

    /// Fails `step`, with a shot of the screen and SpringBoard's tree beside the PNGs.
    func fail(_ step: String, _ why: String, file: StaticString = #filePath, line: UInt = #line) {
        let base = "buttons-failed-" + step.filter { $0.isLetter || $0.isNumber || $0 == " " }
            .replacingOccurrences(of: " ", with: "-")
        save(base)
        try? springboard.debugDescription.write(
            to: out.appendingPathComponent("\(base).txt"), atomically: true, encoding: .utf8)
        XCTFail("\(step): \(why)", file: file, line: line)
    }

    /// What the call's stand-in was asked, in order, as the harness app says (`harness.actions`), brought to the front.
    func heard(_ app: XCUIApplication) -> [String] {
        app.activate()
        let actions = app.staticTexts["harness.actions"]
        guard actions.waitForExistence(timeout: 10) else { return ["no harness.actions"] }
        return actions.label == "none" ? [] : actions.label.components(separatedBy: ", ")
    }

    /// Each of `heard` a mute (`mute`, `unmute` or `toggle-mute`), whose outcomes are `muted`.
    func assertMutes(_ heard: [String], _ muted: [Bool], file: StaticString = #filePath, line: UInt = #line) {
        let outcomes = heard.map { $0.hasSuffix(" muted=true") ? "true" : $0.hasSuffix(" muted=false") ? "false" : $0 }
        XCTAssertEqual(outcomes, muted.map(String.init), "the stand-in heard \(heard)", file: file, line: line)
    }

    static func json(_ object: Any) -> String {
        let data = try! JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])
        return String(decoding: data, as: UTF8.self)
    }
}
