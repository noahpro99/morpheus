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
        // The palette is away (not just on its way: a swipe started while it slides off is taken by it, and the lists never move).
        let away = XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: app.textFields["switcher-input"])
        XCTAssertEqual(XCTWaiter().wait(for: [away], timeout: 20), .completed, "the palette closed")
        XCTAssertTrue(app.buttons["room-general"].waitForExistence(timeout: 20))
        settle(app.buttons["list-search"])
        // A drag as a finger makes it, from the left of the middle to its right (the same hold-and-drag the back swipe uses).
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.1, dy: 0.4)).press(forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: 0.4)))
        XCTAssertTrue(app.buttons["room-bob"].waitForExistence(timeout: 20), "the direct messages after the swipe")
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
