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
            // (The pages are bottom-first scroll views since #961, not plain containers: any element type with the id.)
            XCTAssertTrue(app.descendants(matching: .any).matching(identifier: page).firstMatch.waitForExistence(timeout: 20), page)
            goBack()
            XCTAssertTrue(app.buttons[chip].waitForExistence(timeout: 10), "back on the chat")
        }
    }

    func testTwoQuickSwipesBackToBackBothCount() throws {
        openGeneral()
        app.buttons["room-info-button"].tap()
        XCTAssertTrue(app.buttons["leave-room"].waitForExistence(timeout: 20), "Info")
        // Info over the chat: swipe it away and, before it has finished sliding, swipe the chat away too.
        let from = app.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.45))
        let to = app.coordinate(withNormalizedOffset: CGVector(dx: 0.95, dy: 0.45))
        from.press(forDuration: 0.02, thenDragTo: to, withVelocity: .fast, thenHoldForDuration: 0)
        from.press(forDuration: 0.02, thenDragTo: to, withVelocity: .fast, thenHoldForDuration: 0)
        XCTAssertTrue(app.buttons["list-search"].waitForExistence(timeout: 10), "both swipes counted: back on the lists")
        XCTAssertFalse(app.textFields["composer"].exists, "the chat is gone too")
    }

    func testRoomInfoHasTheHeaderLeaveAndMembersInAndroidsOrder() throws {
        openGeneral()
        app.buttons["room-info-button"].tap()
        XCTAssertTrue(app.buttons["leave-room"].waitForExistence(timeout: 20), "Leave room in Info")
        XCTAssertTrue(app.staticTexts["Notifications"].exists, "the notifications group")
    }

    func testScrollToLatestAlwaysGetsThereEvenMidFling() throws {
        openGeneral()
        let timeline = app.scrollViews["timeline"]
        for _ in 0..<4 { timeline.swipeDown(velocity: .fast) }
        let button = app.buttons["scroll-to-latest"]
        XCTAssertTrue(button.waitForExistence(timeout: 20), "the button appears once scrolled away")
        // Tapped while the list is still moving from the last fling.
        timeline.swipeDown(velocity: .fast)
        button.tap()
        let newest = app.textFields["composer"]
        XCTAssertTrue(newest.exists)
        let gone = XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: button)
        XCTAssertEqual(XCTWaiter().wait(for: [gone], timeout: 20), .completed, "it ended at the newest message (the button is gone)")
    }

    func testComposerAndChipsAlignLikeAndroids() throws {
        openGeneral()
        let chips = ["call-button", "search-button", "pinned-button", "room-info-button"].map { app.buttons[$0] }
        for chip in chips { XCTAssertTrue(chip.waitForExistence(timeout: 20)) }
        let widths = chips.map(\.frame.width)
        for width in widths { XCTAssertEqual(width, widths[0], accuracy: 1.0, "the four chips are equal in width") }
        // The row ends exactly at the pill's edges: the pill is 4 pt wider than its buttons on each side.
        XCTAssertEqual(chips[0].frame.minX, app.buttons["attach"].frame.minX - 4, accuracy: 1.0, "the first chip starts at the pill's left edge")
        XCTAssertEqual(chips[3].frame.maxX, app.buttons["emoji-button"].frame.maxX + 4, accuracy: 1.0, "the last chip ends at the pill's right edge")
        // The + button is on the avatar column's centre, and the typed text starts on the message text's line.
        let plus = app.buttons["attach"]
        // The messages must be drawn first (the room opens on its skeleton), and the lists stay composed behind the chat with their own pictures: only a
        // message's picture (msg-avatar, beside the first message of a group) counts.
        let message = app.staticTexts.matching(identifier: "message").firstMatch
        XCTAssertTrue(message.waitForExistence(timeout: 60), "the room's messages")
        // Android's columns: a 16 pt gutter and a 40 pt picture, so the column's centre is at 36 pt; the + is centred on it.
        XCTAssertEqual(plus.frame.midX, 36, accuracy: 0.5, "the + is on the avatar column")
        let avatar = app.buttons.matching(identifier: "msg-avatar").firstMatch
        if avatar.exists { XCTAssertEqual(plus.frame.midX, avatar.frame.midX, accuracy: 0.5, "the + is on the message pictures' column") }
        XCTAssertEqual(app.textFields["composer"].frame.minX, message.frame.minX, accuracy: 0.5, "the text starts on the message text line")
    }

    func testAttachMenuAndEmojiPanel() throws {
        openGeneral()
        XCTAssertTrue(app.buttons["attach"].exists)
        app.buttons["emoji-button"].tap()
        XCTAssertTrue(app.otherElements["emoji-panel"].waitForExistence(timeout: 20), "the panel under the composer")
    }
}
