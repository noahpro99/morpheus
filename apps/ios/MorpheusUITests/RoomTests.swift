import XCTest

final class RoomTests: MorpheusTestCase {
    private func openGeneral() {
        signIn()
        _ = app.buttons["room-bob"].waitForExistence(timeout: 60)
        app.swipeLeft()
        app.buttons["server-Test Server"].tap()
        let general = app.buttons["room-general"].firstMatch
        XCTAssertTrue(general.waitForExistence(timeout: 20), "the general channel")
        general.tap()
    }

    func testRoomShowsTheNewestMessagesAndLoadsOlderHistory() throws {
        openGeneral()
        XCTAssertTrue(app.staticTexts["history 60"].waitForExistence(timeout: 30), "the newest message")
        try audit(dynamicType: false)
        // Pull the history down until the first message is there.
        let first = app.staticTexts["history 1"]
        // Only scrolling, no taps: the page before is loaded by itself as the top comes into view (what a user sees).
        for _ in 0..<60 where !first.exists {
            app.scrollViews["timeline"].swipeDown()
        }
        let found = first.waitForExistence(timeout: 60)
        let labels = app.staticTexts.matching(identifier: "message").allElementsBoundByIndex.prefix(3).map(\.label)
        print("HISTORY found=\(found) rows=\(app.staticTexts.matching(identifier: "message").count) first rows=\(labels) load-older exists=\(app.buttons["load-older"].exists)")
        XCTAssertTrue(found, "older history loaded")
    }

    func testSendShowsAGreyedLocalEchoAtOnce() throws {
        openGeneral()
        XCTAssertTrue(app.staticTexts["history 60"].waitForExistence(timeout: 60), "the room has loaded")
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        app.textFields["composer"].tap()
        app.textFields["composer"].typeText("ping from ios")
        app.buttons["send"].tap()
        // The echo is on screen within seconds, before the server round trip (it is "sending" until then).
        XCTAssertTrue(app.staticTexts["ping from ios"].waitForExistence(timeout: 5), "local echo")
    }

    func testEdgeSwipeLeavesTheRoom() throws {
        openGeneral()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        let start = app.coordinate(withNormalizedOffset: CGVector(dx: 0.0, dy: 0.5))
        start.press(forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.5)), withVelocity: .fast, thenHoldForDuration: 0)
        let composer = app.textFields["composer"]
        let back = XCTNSPredicateExpectation(predicate: NSPredicate(format: "isHittable == true"), object: app.buttons["room-general"].firstMatch)
        let left = XCTWaiter().wait(for: [back], timeout: 10) == .completed
        // What the screen shows after the swipe, for the log: the room is gone when the channels are tappable and the composer is not.
        print("EDGESWIPE channels tappable=\(left) composer exists=\(composer.exists) hittable=\(composer.exists ? composer.isHittable : false) frame=\(composer.exists ? composer.frame : .zero) screen=\(app.windows.firstMatch.frame)")
        XCTAssertTrue(left, "the room is left: the channels are tappable again")
        // A stale element may stay in the tree during the pop; it must not be on screen or tappable.
        XCTAssertFalse(composer.exists && composer.isHittable, "the composer is not tappable after leaving the room")
    }

    /// Send `text` and wait until the server has it (the row is no longer "sending").
    private func sendAndSettle(_ text: String) {
        app.textFields["composer"].tap()
        app.textFields["composer"].typeText(text)
        app.buttons["send"].tap()
        let sent = NSPredicate(format: "exists == true AND value == 'sent'")
        let row = app.staticTexts.matching(identifier: "message").matching(NSPredicate(format: "label CONTAINS %@", text)).firstMatch
        XCTAssertEqual(XCTWaiter().wait(for: [XCTNSPredicateExpectation(predicate: sent, object: row)], timeout: 60), .completed, "\(text) reached the server")
    }

    private func longPressMessage(containing text: String) {
        let row = app.staticTexts.matching(identifier: "message").matching(NSPredicate(format: "label CONTAINS %@", text)).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 30), text)
        row.press(forDuration: 1.0)
    }

    func testReplyShowsTheQuoteAndReactionAppearsAsAChip() throws {
        openGeneral()
        XCTAssertTrue(app.staticTexts["history 60"].waitForExistence(timeout: 60))
        longPressMessage(containing: "history 60")
        app.buttons["Reply"].tap()
        XCTAssertTrue(app.staticTexts["composer-mode"].waitForExistence(timeout: 5), "the composer says it is a reply")
        app.textFields["composer"].typeText("answering")
        app.buttons["send"].tap()
        XCTAssertTrue(app.descendants(matching: .any).matching(identifier: "reply-quote").firstMatch.waitForExistence(timeout: 30), "the reply quotes its message")

        longPressMessage(containing: "history 59")
        app.buttons["\u{1F44D}"].tap()
        XCTAssertTrue(app.buttons["reaction"].firstMatch.waitForExistence(timeout: 30), "the reaction is a chip under the message")
        try audit(dynamicType: false)
    }

    /// The reaction chip at the largest Dynamic Type size, checked for real (the audit reports it as clipped at every size, so that issue
    /// is passed in `auditing`): it is at least 44 pt tall, and its text lies inside it, none cut off.
    func testReactionChipGrowsWithTheLargestTextSize() throws {
        app.terminate()
        app.launchArguments += ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXXL"]
        app.launch()
        openGeneral()
        XCTAssertTrue(app.staticTexts["history 60"].waitForExistence(timeout: 60))
        longPressMessage(containing: "history 60")
        app.buttons["\u{1F44D}"].tap()
        let chip = app.buttons["reaction"].firstMatch
        XCTAssertTrue(chip.waitForExistence(timeout: 30), "the reaction is a chip")
        let text = chip.staticTexts.firstMatch
        print("CHIP xxxl chip=\(chip.frame) text=\(text.exists ? text.frame : .zero)")
        XCTAssertGreaterThanOrEqual(chip.frame.height, 44, "a touch target")
        if text.exists {
            XCTAssertTrue(chip.frame.insetBy(dx: -1, dy: -1).contains(text.frame), "the text is inside the chip, not cut off")
            XCTAssertGreaterThan(text.frame.height, 30, "the text is large (the largest size)")
        }
    }

    func testEditingAndDeletingOwnMessage() throws {
        openGeneral()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        sendAndSettle("first draft")
        longPressMessage(containing: "first draft")
        app.buttons["Edit"].tap()
        let composer = app.textFields["composer"]
        XCTAssertTrue(composer.waitForExistence(timeout: 5))
        composer.tap()
        composer.typeText(" edited")
        app.buttons["send"].tap()
        XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'edited)'")).firstMatch.waitForExistence(timeout: 30), "marked as edited")

        longPressMessage(containing: "first draft")
        app.buttons["Delete"].tap()
        let row = app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", "first draft")).firstMatch
        let gone = XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: row)
        XCTAssertEqual(XCTWaiter().wait(for: [gone], timeout: 30), .completed, "deleted")
    }
}
