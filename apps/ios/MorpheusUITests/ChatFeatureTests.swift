import XCTest

/// The chat's own features: drafts, the chips under the composer and the pages they open.
final class ChatFeatureTests: MorpheusTestCase {
    private func openGeneral() {
        signIn()
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60))
        app.buttons["server-Test Server"].tap()
        let general = app.buttons["room-general"].firstMatch
        XCTAssertTrue(general.waitForExistence(timeout: 20), "the general channel")
        settle(general)
        general.tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        settle(app.textFields["composer"])
    }

    func testChatHasNoTopBarAndSwipesBackFromTheMiddle() throws {
        openGeneral()
        XCTAssertEqual(app.navigationBars.count, 0, "no title bar in the chat")
        goBack()
        XCTAssertTrue(app.buttons["room-general"].waitForExistence(timeout: 20), "back on the channels")
    }

    func testDraftIsKeptWhenTheRoomIsLeft() throws {
        openGeneral()
        app.textFields["composer"].focusAndType("half a thought")
        goBack()
        let general = app.buttons["room-general"].firstMatch
        XCTAssertTrue(general.waitForExistence(timeout: 20))
        settle(general)
        general.tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        XCTAssertEqual(app.textFields["composer"].value as? String, "half a thought", "the draft came back")
    }

    func testChipsUnderTheComposerOpenPagesThatSwipeAway() throws {
        openGeneral()
        for (chip, page) in [("room-info-button", "sheet-info"), ("search-button", "sheet-search"), ("pinned-button", "sheet-pins")] {
            XCTAssertTrue(app.buttons[chip].waitForExistence(timeout: 10), chip)
            settle(app.buttons[chip])
            app.buttons[chip].tap()
            XCTAssertTrue(app.otherElements[page].waitForExistence(timeout: 20), page)
            goBack()
            XCTAssertTrue(app.buttons[chip].waitForExistence(timeout: 10), "back on the chat")
        }
    }

    func testRoomInfoOffersInviteAndShare() throws {
        openGeneral()
        app.buttons["room-info-button"].tap()
        XCTAssertTrue(app.buttons["invite-people"].waitForExistence(timeout: 20), "invite people in Info")
        app.buttons["invite-people"].tap()
        XCTAssertTrue(app.textFields["invite-field"].waitForExistence(timeout: 20), "the invite page")
    }

    func testAttachMenuAndEmojiPanel() throws {
        openGeneral()
        XCTAssertTrue(app.buttons["attach"].exists)
        app.buttons["emoji"].tap()
        XCTAssertTrue(app.otherElements["emoji-sheet"].waitForExistence(timeout: 20), "the panel under the composer")
    }
}
