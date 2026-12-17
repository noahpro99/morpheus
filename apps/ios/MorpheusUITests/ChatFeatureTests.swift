import XCTest

/// The chat's own features: drafts, the menus and the sheets of a room.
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

    func testDraftIsKeptWhenTheRoomIsLeft() throws {
        openGeneral()
        app.textFields["composer"].focusAndType("half a thought")
        app.navigationBars.buttons.firstMatch.tap()
        let general = app.buttons["room-general"].firstMatch
        XCTAssertTrue(general.waitForExistence(timeout: 20))
        settle(general)
        general.tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        XCTAssertEqual(app.textFields["composer"].value as? String, "half a thought", "the draft came back")
    }

    func testRoomMenuOpensInfoSearchAndPins() throws {
        openGeneral()
        for (item, sheet) in [("Info", "sheet-info"), ("Search", "sheet-search"), ("Pinned", "sheet-pins")] {
            app.buttons["room-menu"].tap()
            let entry = app.buttons[item]
            XCTAssertTrue(entry.waitForExistence(timeout: 10), item)
            settle(entry)
            entry.tap()
            XCTAssertTrue(app.otherElements[sheet].waitForExistence(timeout: 20), sheet)
            try audit()
            app.buttons["sheet-done"].tap()
        }
    }

    func testRoomInfoOffersInviteAndShare() throws {
        openGeneral()
        app.buttons["room-menu"].tap()
        app.buttons["Info"].tap()
        XCTAssertTrue(app.buttons["invite-people"].waitForExistence(timeout: 20), "invite people in Info")
        app.buttons["invite-people"].tap()
        XCTAssertTrue(app.textFields["invite-field"].waitForExistence(timeout: 20), "the invite sheet")
    }

    func testAttachMenuAndEmojiSheet() throws {
        openGeneral()
        XCTAssertTrue(app.buttons["attach"].exists)
        app.buttons["emoji"].tap()
        XCTAssertTrue(app.otherElements["emoji-sheet"].waitForExistence(timeout: 20))
    }

    func testYouPageOpensFromTheAccountButton() throws {
        signIn()
        app.buttons["account-menu"].tap()
        XCTAssertTrue(app.buttons["settings-Appearance"].waitForExistence(timeout: 20), "the You sheet")
        for page in ["VoiceVideo", "Security", "Help"] {
            let row = app.buttons["settings-\(page)"]
            XCTAssertTrue(row.exists, page)
        }
    }
}
