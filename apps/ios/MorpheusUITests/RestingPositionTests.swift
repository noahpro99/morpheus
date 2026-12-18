import XCTest

/// Bottom-first pages open at rest, with their first item near the thumb, and nothing scrolls by itself: not in the first second, and not while the
/// page is being dragged away (#962).
final class RestingPositionTests: MorpheusTestCase {
    private func assertAtRestAndStill(_ element: XCUIElement, _ what: String, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertTrue(element.waitForExistence(timeout: 30), what, file: file, line: line)
        let screen = app.windows.firstMatch.frame
        let first = element.frame
        XCTAssertGreaterThan(first.midY, screen.height / 2, "\(what) rests in the lower half of the screen", file: file, line: line)
        Thread.sleep(forTimeInterval: 1.0)
        XCTAssertEqual(element.frame.minY, first.minY, accuracy: 0.5, "\(what) did not move after opening", file: file, line: line)
    }

    func testSettingsOpensAtRestAndStaysPutWhileDraggedAway() throws {
        signIn()
        showDirectMessages()
        app.buttons["account-menu"].tap()
        let first = app.buttons["settings-profile"]
        assertAtRestAndStill(first, "the first Settings row")
        let y = first.frame.minY
        // A slow drag to the right, held with the finger down: the page follows, its content stays where it was.
        let from = app.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.45))
        from.press(forDuration: 0.1, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.55, dy: 0.45)), withVelocity: .slow, thenHoldForDuration: 1.5)
        XCTAssertEqual(first.frame.minY, y, accuracy: 0.5, "the page's content did not scroll while it was dragged")
    }

    func testListsOpenAtRestAndInfoStaysPut() throws {
        signIn()
        let channel = app.buttons["room-general"]
        assertAtRestAndStill(channel, "the first channel")
        app.buttons["server-Test Server"].tap()
        channel.tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        settle(app.textFields["composer"])
        app.buttons["room-info-button"].tap()
        let leave = app.buttons["leave-room"]
        XCTAssertTrue(leave.waitForExistence(timeout: 20), "Info")
        let y = leave.frame.minY
        Thread.sleep(forTimeInterval: 1.0)
        XCTAssertEqual(leave.frame.minY, y, accuracy: 0.5, "Info did not move after opening")
    }
}
