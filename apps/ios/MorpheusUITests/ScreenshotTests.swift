import XCTest

/// One screenshot of each main screen, attached to the result bundle (the workflow exports them as an artifact, #955).
final class ScreenshotTests: MorpheusTestCase {
    private func keep(_ name: String) {
        Thread.sleep(forTimeInterval: 0.8)
        keepShot(app, name, on: self)
    }

    func testMainScreens() throws {
        signIn()
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60))
        app.buttons["server-Test Server"].tap()
        XCTAssertTrue(app.buttons["room-general"].waitForExistence(timeout: 20))
        keep("servers")
        app.buttons["list-search"].tap()
        XCTAssertTrue(app.textFields["switcher-input"].waitForExistence(timeout: 20))
        keep("palette")
        goBack()
        // The palette is away (a swipe started while it slides off is taken by it).
        let away = XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: app.textFields["switcher-input"])
        XCTAssertEqual(XCTWaiter().wait(for: [away], timeout: 20), .completed, "the palette closed")
        XCTAssertTrue(app.buttons["room-general"].waitForExistence(timeout: 20))
        settle(app.buttons["list-search"])
        // On CI the first sideways gesture after the palette's back swipe does not move the lists (run 52116917765: swipeRight did nothing, the hold-and-drag after it did),
        // so the DMs are asked for with up to four gestures, each logged; the test is about the screens it keeps, not that gesture (#1051).
        let drag = { (y: CGFloat) in self.app.coordinate(withNormalizedOffset: CGVector(dx: 0.1, dy: y)).press(forDuration: 0.05, thenDragTo: self.app.coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: y))) }
        let attempts: [() -> Void] = [{ self.app.swipeRight() }, { drag(0.4) }, { drag(0.25) }, { self.app.swipeRight() }]
        var shown = false
        for (i, attempt) in attempts.enumerated() where !shown {
            attempt()
            shown = app.buttons["room-bob"].waitForExistence(timeout: i == 0 ? 10 : 5)
            print("TREE swipe attempt \(i): \(shown ? "the DMs came" : "no change")")
        }
        XCTAssertTrue(shown, "the direct messages after the swipe")
        keep("dms")
        app.buttons["room-bob"].tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        settle(app.textFields["composer"])
        keep("chat-dm")
        app.buttons["room-info-button"].tap()
        XCTAssertTrue(app.buttons["leave-room"].waitForExistence(timeout: 20))
        keep("room-info")
        goBack()
        goBack()
        XCTAssertTrue(app.buttons["me-button"].waitForExistence(timeout: 20))
        app.buttons["me-button"].tap()
        XCTAssertTrue(app.buttons["settings-group-appearance"].waitForExistence(timeout: 20))
        keep("you")
        app.buttons["settings-group-appearance"].tap()
        XCTAssertTrue(app.staticTexts["Theme"].waitForExistence(timeout: 20))
        keep("settings-appearance")
    }
}
