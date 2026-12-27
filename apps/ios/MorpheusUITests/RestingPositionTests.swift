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
        app.buttons["me-button"].tap()
        let first = app.buttons["profile-row"]
        assertAtRestAndStill(first, "the first Settings row")
        let y = first.frame.minY
        // A slow drag to the right, held with the finger down: the page follows, its content stays where it was. The drag is short of what the core
        // takes for a swipe away (a tenth of the width, 40 pt, or a quick flick) so that on release the page springs back: a longer drag went on
        // and left the screen, and whether its row was still there to be read when the gesture returned was a race (this test was flaky).
        let from = app.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.45))
        from.press(forDuration: 0.1, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.27, dy: 0.45)), withVelocity: .slow, thenHoldForDuration: 1.5)
        settle(first)
        XCTAssertEqual(first.frame.minY, y, accuracy: 0.5, "the page's content did not scroll while it was dragged")
    }

    func testListsOpenAtRestAndInfoStaysPut() throws {
        signIn()
        // The lists open on the server the person was last in or the first one: the channels are the Test Server's, beside its rail button.
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60), "the servers page")
        app.buttons["server-Test Server"].tap()
        let channel = app.buttons["room-general"].firstMatch
        assertAtRestAndStill(channel, "the first channel")
        settle(channel)
        channel.tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        settle(app.textFields["composer"])
        app.buttons["room-info-button"].tap()
        let leave = app.buttons["leave-room"]
        XCTAssertTrue(leave.waitForExistence(timeout: 20), "Info")
        XCTAssertGreaterThan(leave.frame.midY, app.windows.firstMatch.frame.height / 2, "Info rests in the lower half, its room header at the bottom")
        let y = leave.frame.minY
        Thread.sleep(forTimeInterval: 1.0)
        XCTAssertEqual(leave.frame.minY, y, accuracy: 0.5, "Info did not move after opening")
    }
}

extension RestingPositionTests {
    /// Short Settings sits against the bottom (its last row ends just above the search bar), and pulling down brings the first row toward the middle
    /// of the screen, where it stays on release (real room above the content, like Android's).
    func testSettingsSitsAgainstTheBottomAndPullsDownToTheMiddle() throws {
        signIn()
        showDirectMessages()
        app.buttons["me-button"].tap()
        let last = app.buttons["account-switch"]
        let bar = app.buttons["settings-search"]
        XCTAssertTrue(last.waitForExistence(timeout: 30), "the last row")
        XCTAssertTrue(bar.exists, "the settings search bar")
        // (the bar's element includes its 8 pt of padding above the pill, so about 50 to the pill, as the pill is measured with 8 pt above it and 2 more of the row's own)
        XCTAssertLessThanOrEqual(bar.frame.minY - last.frame.maxY, 60, "the last row rests against the bar at the bottom")
        let first = app.buttons["sign-out"]
        let rest = first.frame.minY
        let screen = app.windows.firstMatch.frame
        // Pull down with the finger held: the first row comes down.
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.3))
            .press(forDuration: 0.1, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.8)), withVelocity: .slow, thenHoldForDuration: 1.0)
        // Released: the room above is real scroll room, so the page stays where it was pulled (the first row near the middle, in thumb reach).
        Thread.sleep(forTimeInterval: 1.0)
        XCTAssertGreaterThan(first.frame.minY, rest + 40, "the first row came down and stayed")
        XCTAssertLessThan(first.frame.minY, screen.height * 0.75, "but not off the bottom")
    }
}
