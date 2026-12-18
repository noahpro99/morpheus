import XCTest

/// The lists' own features: the command palette, the server menu, the inbox.
final class ListsFeatureTests: MorpheusTestCase {
    func testSearchBarOpensTheCommandPaletteAndFindsARoomAcrossServers() throws {
        signIn()
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60))
        app.buttons["search"].tap()
        XCTAssertTrue(app.textFields["switcher-input"].waitForExistence(timeout: 20), "the palette, not a filter")
        app.textFields["switcher-input"].typeText("gen")
        XCTAssertTrue(app.buttons["hit-general"].waitForExistence(timeout: 20), "the palette lists the channel")
        app.buttons["hit-general"].tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30), "the room opened")
    }

    func testBarHasTheBellAndTheServerButtonOnServers() throws {
        signIn()
        XCTAssertTrue(app.buttons["bell"].waitForExistence(timeout: 30), "the inbox button")
        XCTAssertTrue(app.buttons["server-menu"].exists, "the server's button on Servers")
        app.buttons["bell"].tap()
        XCTAssertTrue(app.otherElements["inbox"].waitForExistence(timeout: 20), "the inbox page")
        goBack()
        XCTAssertTrue(app.buttons["search"].waitForExistence(timeout: 20))
    }

    func testSwipingLeftOnTheChannelListReopensTheLastChat() throws {
        signIn()
        let general = app.buttons["room-general"].firstMatch
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60))
        app.buttons["server-Test Server"].tap()
        XCTAssertTrue(general.waitForExistence(timeout: 20))
        settle(general)
        general.tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        settle(app.textFields["composer"])
        goBack()
        XCTAssertTrue(general.waitForExistence(timeout: 20))
        settle(general)
        app.swipeLeft()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30), "the last chat came back")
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
