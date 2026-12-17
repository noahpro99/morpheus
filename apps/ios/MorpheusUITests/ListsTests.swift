import XCTest

final class ListsTests: MorpheusTestCase {
    func testSwipingMovesBetweenServersAndDirectMessages() throws {
        signIn()
        // Servers first, no bottom tab bar.
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60), "the servers list")
        XCTAssertEqual(app.tabBars.count, 0)
        try audit()
        app.swipeRight()
        XCTAssertTrue(app.buttons["room-bob"].waitForExistence(timeout: 10), "the direct messages")
        app.swipeLeft()
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 10))
    }

    func testListRowsRestAtTheBottom() throws {
        signIn()
        showDirectMessages()
        let row = app.buttons["room-bob"]
        XCTAssertTrue(row.waitForExistence(timeout: 60))
        // The only row sits in the lower half of the screen, not at the top.
        XCTAssertGreaterThan(row.frame.midY, app.windows.firstMatch.frame.height / 2)
    }

    func testServerShowsItsChannelsBesideTheRailAndEdgeSwipeLeavesARoom() throws {
        signIn()
        _ = app.buttons["server-Test Server"].waitForExistence(timeout: 60)
        // The rail is on the servers page (no title bar, no tab bar): a server's channels are beside it, no page is pushed.
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 10), "the rail")
        XCTAssertEqual(app.tabBars.count, 0)
        XCTAssertEqual(app.navigationBars.count, 0, "no title bar on the lists")
        app.buttons["server-Test Server"].tap()
        XCTAssertTrue(app.buttons["room-general"].waitForExistence(timeout: 10), "the channels")
        settle(app.buttons["room-general"])
        app.buttons["room-general"].tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        settle(app.textFields["composer"])
        // The system's edge swipe.
        let start = app.coordinate(withNormalizedOffset: CGVector(dx: 0.0, dy: 0.5))
        start.press(forDuration: 0.1, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.5)))
        XCTAssertTrue(app.buttons["room-general"].waitForExistence(timeout: 10), "back on the channels")
    }
}

extension ListsTests {
    func testSignOutReturnsToSignIn() throws {
        signIn()
        app.buttons["account-menu"].tap()
        // The menu animates open: wait for the item before tapping (a tap before it is there is lost).
        let signOut = app.buttons["Sign out"]
        XCTAssertTrue(signOut.waitForExistence(timeout: 10), "the Sign out item in the account menu")
        settle(signOut)
        signOut.tap()
        XCTAssertTrue(app.textFields["sign-in-username"].waitForExistence(timeout: 30), "back at sign-in")
    }
}
