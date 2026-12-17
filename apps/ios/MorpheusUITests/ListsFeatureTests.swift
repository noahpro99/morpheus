import XCTest

/// The lists' own features: the plus menu, the quick switcher, the server menu.
final class ListsFeatureTests: MorpheusTestCase {
    func testPlusMenuOpensNewMessageAndNewRoom() throws {
        signIn()
        for (item, sheet) in [("New message", "new-dm"), ("New room", "new-room"), ("Join a room", "new-join")] {
            app.buttons["new-menu"].tap()
            let entry = app.buttons[item]
            XCTAssertTrue(entry.waitForExistence(timeout: 10), item)
            settle(entry)
            entry.tap()
            XCTAssertTrue(app.otherElements[sheet].waitForExistence(timeout: 20), sheet)
            app.swipeDown()
            XCTAssertTrue(app.buttons["new-menu"].waitForExistence(timeout: 10))
        }
    }

    func testSearchFindsARoomAcrossServers() throws {
        signIn()
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60))
        app.textFields["search"].focusAndType("gen")
        XCTAssertTrue(app.buttons["hit-general"].waitForExistence(timeout: 20), "the switcher lists the channel")
        app.buttons["hit-general"].tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30), "the room opened")
    }

    func testLongPressingAServerOpensItsMenu() throws {
        signIn()
        let server = app.buttons["server-Test Server"]
        XCTAssertTrue(server.waitForExistence(timeout: 60))
        settle(server)
        server.press(forDuration: 1.0)
        XCTAssertTrue(app.otherElements["menu-sheet"].waitForExistence(timeout: 20), "the server's menu")
    }
}
