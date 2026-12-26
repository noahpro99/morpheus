import XCTest

/// The lists' own features: the command palette, the server menu, the inbox.
final class ListsFeatureTests: MorpheusTestCase {
    func testSearchBarOpensTheCommandPaletteAndFindsARoomAcrossServers() throws {
        signIn()
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60))
        app.buttons["list-search"].tap()
        XCTAssertTrue(app.textFields["switcher-input"].waitForExistence(timeout: 20), "the palette, not a filter")
        app.textFields["switcher-input"].typeText("gen")
        XCTAssertTrue(app.buttons["hit-general"].waitForExistence(timeout: 20), "the palette lists the channel")
        app.buttons["hit-general"].tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30), "the room opened")
    }

    func testBarHasTheBellAndTheServerButtonOnServers() throws {
        signIn()
        XCTAssertTrue(app.buttons["bell"].waitForExistence(timeout: 30), "the inbox button")
        XCTAssertTrue(app.buttons["server-button"].waitForExistence(timeout: 20), "the server's button on Servers")
        app.buttons["bell"].tap()
        XCTAssertTrue(app.otherElements["inbox"].waitForExistence(timeout: 20), "the inbox page")
        goBack()
        XCTAssertTrue(app.buttons["list-search"].waitForExistence(timeout: 20))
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

    func testSwipeThatStartsOnARowDoesNotOpenIt() throws {
        signIn()
        let general = app.buttons["room-general"].firstMatch
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60))
        app.buttons["server-Test Server"].tap()
        XCTAssertTrue(general.waitForExistence(timeout: 20))
        settle(general)
        general.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.5))
            .press(forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.95, dy: 0.5)))
        XCTAssertTrue(app.buttons["room-bob"].waitForExistence(timeout: 20), "the swipe moved to the DMs")
        XCTAssertFalse(app.textFields["composer"].exists, "the row under the finger was not opened")
    }

    func testEachListMarksItsOwnLastChat() throws {
        signIn()
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60))
        app.buttons["server-Test Server"].tap()
        let general = app.buttons["room-general"].firstMatch
        XCTAssertTrue(general.waitForExistence(timeout: 20))
        settle(general)
        general.tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        settle(app.textFields["composer"])
        goBack()
        showDirectMessages()
        let bob = app.buttons["room-bob"]
        settle(bob)
        bob.tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        settle(app.textFields["composer"])
        goBack()
        XCTAssertTrue(bob.waitForExistence(timeout: 20))
        XCTAssertTrue(bob.isSelected, "the DM stays marked on the DMs")
        app.swipeLeft()
        XCTAssertTrue(general.waitForExistence(timeout: 20))
        XCTAssertTrue(general.isSelected, "the channel stays marked on Servers, independently")
    }

    func testTheRoomYouAreInIsHighlightedOnTheList() throws {
        signIn()
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60))
        app.buttons["server-Test Server"].tap()
        let general = app.buttons["room-general"].firstMatch
        XCTAssertTrue(general.waitForExistence(timeout: 20))
        XCTAssertFalse(general.isSelected)
        settle(general)
        general.tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        settle(app.textFields["composer"])
        goBack()
        XCTAssertTrue(general.waitForExistence(timeout: 20))
        XCTAssertTrue(general.isSelected, "the last opened room is drawn selected")
    }

    func testAChatThatComesBackIsTheSameChatWhereItRested() throws {
        signIn()
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60))
        app.buttons["server-Test Server"].tap()
        let general = app.buttons["room-general"].firstMatch
        XCTAssertTrue(general.waitForExistence(timeout: 20))
        settle(general)
        general.tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        settle(app.textFields["composer"])
        let timeline = app.scrollViews["timeline"]
        // Scrolled well away from the newest end (a room within about 200 pt of it is "at the newest end" and comes back there).
        for _ in 0..<3 { timeline.swipeDown() }
        Thread.sleep(forTimeInterval: 1.5)
        let window = app.windows.firstMatch.frame
        let shown = app.staticTexts.matching(identifier: "message").allElementsBoundByIndex.filter { $0.frame.minY > window.height * 0.25 && $0.frame.maxY < window.height * 0.6 }
        guard let message = shown.first else { return XCTFail("a message in the middle of the screen after scrolling away") }
        let label = message.label
        let y = message.frame.minY
        goBack()
        XCTAssertTrue(general.waitForExistence(timeout: 20))
        settle(general)
        general.tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        let again = app.staticTexts.matching(identifier: "message").matching(NSPredicate(format: "label == %@", label)).firstMatch
        XCTAssertTrue(again.waitForExistence(timeout: 10), "the same message is there at once")
        XCTAssertEqual(again.frame.minY, y, accuracy: 24, "at the place it rested")
        XCTAssertFalse(app.buttons["load-older"].exists && !app.activityIndicators.allElementsBoundByIndex.isEmpty, "no loading row")
    }

    func testPeekingIntoTheLastDMCompletesAndTheChatIsInteractive() throws {
        signIn()
        showDirectMessages()
        let bob = app.buttons["room-bob"]
        settle(bob)
        bob.tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        settle(app.textFields["composer"])
        goBack()
        XCTAssertTrue(bob.waitForExistence(timeout: 20))
        settle(bob)
        let started = Date()
        // The DM chat comes in from the left: a swipe right on the DMs list.
        app.swipeRight()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 10), "the chat came in")
        XCTAssertLessThan(Date().timeIntervalSince(started), 6, "the swipe did not stall")
        app.textFields["composer"].tap()
        app.textFields["composer"].typeText("still responding")
        // The keystrokes reach the field a moment after typeText returns on a busy runner (it once read "still respond"): wait for the whole text.
        let typed = XCTNSPredicateExpectation(predicate: NSPredicate(format: "value == %@", "still responding"), object: app.textFields["composer"])
        XCTAssertEqual(XCTWaiter().wait(for: [typed], timeout: 15), .completed, "the chat is interactive after the swipe")
    }

    func testLongPressingAServerOpensItsMenu() throws {
        signIn()
        let server = app.buttons["server-Test Server"]
        XCTAssertTrue(server.waitForExistence(timeout: 60))
        settle(server)
        server.press(forDuration: 1.0)
        XCTAssertTrue(app.descendants(matching: .any).matching(identifier: "menu-sheet").firstMatch.waitForExistence(timeout: 20), "the server's menu")
    }
}
