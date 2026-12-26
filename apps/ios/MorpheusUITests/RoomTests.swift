import XCTest

final class RoomTests: MorpheusTestCase {
    /// Long presses that did not open the menu and were pressed again, in this run.
    nonisolated(unsafe) static var longPressRetries = 0
    private func openGeneral() {
        signIn()
        _ = app.buttons["server-Test Server"].waitForExistence(timeout: 60)
        app.buttons["server-Test Server"].tap()
        let general = app.buttons["room-general"].firstMatch
        XCTAssertTrue(general.waitForExistence(timeout: 20), "the general channel")
        // The row must be still before it is tapped (the list slides in after the sign-in and the server switch): a tap on a moving row does nothing.
        settle(general)
        general.tap()
        if !app.textFields["composer"].waitForExistence(timeout: 20) { general.tap() }
    }

    func testRoomShowsTheNewestMessagesAndLoadsOlderHistory() throws {
        openGeneral()
        XCTAssertTrue(app.staticTexts["history 60"].waitForExistence(timeout: 30), "the newest message")
        try audit(dynamicType: false)
        loadHistoryByScrolling()
    }

    private func loadHistoryByScrolling() {
        // Pull the history down until the first message is there.
        let first = app.staticTexts["history 1"]
        // Only scrolling, no taps: the page before is loaded by itself as the top comes into view (what a user sees).
        for _ in 0..<60 where !first.exists {
            app.scrollViews["timeline"].swipeDown()
            Thread.sleep(forTimeInterval: 0.4) // a page loads while a person looks
        }
        let found = first.waitForExistence(timeout: 60)
        let labels = app.staticTexts.matching(identifier: "message").allElementsBoundByIndex.prefix(3).map(\.label)
        let historyMarks = found ? "" : ((try? String(contentsOfFile: MorpheusTestCase.marksFile, encoding: .utf8)) ?? "no marks file")
        print("HISTORY found=\(found) rows=\(app.staticTexts.matching(identifier: "message").count) first rows=\(labels) load-older exists=\(app.buttons["load-older"].exists)")
        if !found { print("HISTORY marks:\n\(historyMarks)") }
        XCTAssertTrue(found, "older history loaded")
    }

    func testSendShowsAGreyedLocalEchoAtOnce() throws {
        openGeneral()
        XCTAssertTrue(app.staticTexts["history 60"].waitForExistence(timeout: 60), "the room has loaded")
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        app.textFields["composer"].focusAndType("ping from ios")
        app.buttons["send"].tap()
        // The echo is on screen within seconds, before the server round trip (it is "sending" until then).
        let echo = app.staticTexts["ping from ios"].waitForExistence(timeout: 5)
        if !echo {
            // The core echoes in 1 ms (ffi live test), so a miss is the SwiftUI layer or a blocked main thread: the app's timing marks say which.
            let marks = (try? String(contentsOfFile: MorpheusTestCase.marksFile, encoding: .utf8)) ?? "no marks file"
            print("ECHO missing after 5 s; last messages on screen: \(app.staticTexts.matching(identifier: "message").allElementsBoundByIndex.suffix(3).map(\.label))\nECHO marks:\n\(marks)")
        }
        XCTAssertTrue(echo, "local echo within 5 s (known issue if it fails: the marks above say where the time went)")
    }

    func testEdgeSwipeLeavesTheRoom() throws {
        openGeneral()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        settle(app.textFields["composer"])
        let start = app.coordinate(withNormalizedOffset: CGVector(dx: 0.0, dy: 0.5))
        start.press(forDuration: 0.1, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.5)))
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
        app.textFields["composer"].focusAndType(text)
        app.buttons["send"].tap()
        let sent = NSPredicate(format: "exists == true AND value == 'sent'")
        let row = app.staticTexts.matching(identifier: "message").matching(NSPredicate(format: "label CONTAINS %@", text)).firstMatch
        XCTAssertEqual(XCTWaiter().wait(for: [XCTNSPredicateExpectation(predicate: sent, object: row)], timeout: 60), .completed, "\(text) reached the server")
    }

    private func longPressMessage(containing text: String) {
        let row = app.staticTexts.matching(identifier: "message").matching(NSPredicate(format: "label CONTAINS %@", text)).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 30), text)
        // A timeline still settling (anchoring to the bottom as the room opens) is a candidate for the press not opening the menu.
        settle(row)
        row.press(forDuration: 1.0)
        // A long press that does not open the menu fails for a person too: it is counted, explained from the app's marks (a main thread
        // that was blocked, a timeline still moving) and the run fails if it happens more than once.
        if !app.buttons["Reply"].waitForExistence(timeout: 10) {
            RoomTests.longPressRetries += 1
            let marks = ((try? String(contentsOfFile: MorpheusTestCase.marksFile, encoding: .utf8)) ?? "no marks file").split(separator: "\n").suffix(6).joined(separator: " | ")
            print("LONGPRESS menu did not open on \(text) (retry \(RoomTests.longPressRetries)): row hittable=\(row.isHittable) frame=\(row.frame); last marks: \(marks)")
            row.press(forDuration: 1.0)
            XCTAssertLessThanOrEqual(RoomTests.longPressRetries, 1, "the long press failed to open the menu more than once in this run")
        }
    }

    func testReplyShowsTheQuoteAndReactionAppearsAsAChip() throws {
        openGeneral()
        XCTAssertTrue(app.staticTexts["history 60"].waitForExistence(timeout: 60))
        // (Not the newest, which the reaction test marks with a pill: a press next to a pill is a risk of its own.)
        longPressMessage(containing: "history 58")
        app.buttons["Reply"].tap()
        XCTAssertTrue(app.staticTexts["composer-mode"].waitForExistence(timeout: 5), "the composer says it is a reply")
        app.textFields["composer"].typeText("answering")
        app.buttons["send"].tap()
        let quoted = app.descendants(matching: .any).matching(identifier: "reply-quote").firstMatch.waitForExistence(timeout: 30)
        if !quoted { print("REPLY quote missing; marks:\n\((try? String(contentsOfFile: MorpheusTestCase.marksFile, encoding: .utf8)) ?? "no marks file")") }
        XCTAssertTrue(quoted, "the reply quotes its message")

        longPressMessage(containing: "history 57")
        let heart = app.buttons["\u{2764}\u{FE0F}"]
        print("REACT menu: heart exists=\(heart.exists) hittable=\(heart.exists ? heart.isHittable : false) frame=\(heart.frame) keyboard=\(app.keyboards.count) buttons=\(app.buttons.allElementsBoundByIndex.prefix(12).map(\.label))")
        heart.tap()
        Thread.sleep(forTimeInterval: 2)
        print("REACT after tap: menu gone=\(!app.buttons["Reply"].exists) chips=\(app.buttons.matching(identifier: "reaction").count) buttons=\(app.buttons.allElementsBoundByIndex.prefix(12).map(\.label))")
        // The context menu can leave the timeline scrolled away from the message (the row it was opened on moves): a person scrolls back
        // down to the message to see the chip, so the test does too, rather than expecting it in the first screenful.
        let chip = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "\u{2764}\u{FE0F}")).firstMatch
        for _ in 0..<12 where !chip.exists {
            app.scrollViews["timeline"].swipeUp()
        }
        let shown = chip.waitForExistence(timeout: 30)
        if !shown { print("REACT chip missing; marks:\n\((try? String(contentsOfFile: MorpheusTestCase.marksFile, encoding: .utf8)) ?? "no marks file")\nREACT messages: \(app.staticTexts.matching(identifier: "message").allElementsBoundByIndex.map { $0.label + "@" + String(describing: $0.frame.minY) })") }
        XCTAssertTrue(shown, "the reaction is a chip under the message")
        // The context menu's dimming must be gone before the audit: a row drawn under it reads 4.49 (white dimmed to e2e5ee), which is no colour of ours.
        XCTAssertTrue(app.buttons["Reply"].waitForNonExistence(timeout: 15), "the message menu is closed")
        Thread.sleep(forTimeInterval: 1.5)
        settle(app.staticTexts.matching(identifier: "message").firstMatch)
        try audit(dynamicType: false)
    }

    /// The reaction chip at the largest Dynamic Type size, checked for real (the audit reports it as clipped at every size, so that issue
    /// is passed in `auditing`): it is at least 44 pt tall, and its text lies inside it, none cut off.
    func testReactionChipGrowsWithTheLargestTextSize() throws {
        // The reaction is made at the default size (the menu is the same one a person uses), then the app comes back at the largest.
        openGeneral()
        XCTAssertTrue(app.staticTexts["history 60"].waitForExistence(timeout: 60))
        longPressMessage(containing: "history 60")
        app.buttons["\u{1F44D}"].tap()
        XCTAssertTrue(app.buttons["reaction"].firstMatch.waitForExistence(timeout: 30), "the reaction is a chip")
        app.terminate()
        app.launchArguments = app.launchArguments.filter { $0 != "-reset" } + ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXXL"]
        app.launch()
        XCTAssertTrue(app.buttons["list-search"].waitForExistence(timeout: 60), "signed in again")
        // The app reopens the chat it ended in (#1010) once the lists are known: already open, or the person opens it.
        if !app.textFields["composer"].waitForExistence(timeout: 20) {
            app.buttons["server-Test Server"].tap()
            let general = app.buttons["room-general"].firstMatch
            XCTAssertTrue(general.waitForExistence(timeout: 30))
            settle(general)
            general.tap()
        }
        let chip = app.buttons["reaction"].firstMatch
        XCTAssertTrue(chip.waitForExistence(timeout: 60), "the chip is there at the largest size")
        print("CHIP xxxl chip=\(chip.frame)")
        // At the default size the chip is 28 pt tall (#920, as Android's): at the largest text size it has grown to hold the larger text, nothing cut off.
        XCTAssertGreaterThanOrEqual(chip.frame.height, 44, "a touch target")
        XCTAssertGreaterThan(chip.frame.width, 70, "the chip grew with the text")
        XCTAssertGreaterThan(chip.frame.height, 50, "the chip grew with the text")
    }

    func testEditingAndDeletingOwnMessage() throws {
        openGeneral()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        sendAndSettle("first draft")
        longPressMessage(containing: "first draft")
        app.buttons["Edit message"].tap()
        let composer = app.textFields["composer"]
        XCTAssertTrue(composer.waitForExistence(timeout: 5))
        composer.focusAndType(" edited")
        app.buttons["send"].tap()
        XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'edited)'")).firstMatch.waitForExistence(timeout: 30), "marked as edited")

        longPressMessage(containing: "first draft")
        // The core's delete asks once: the row says "Tap again to delete".
        let delete = app.buttons["menu-Delete message"]
        delete.tap()
        XCTAssertTrue(app.buttons["Tap again to delete"].waitForExistence(timeout: 5), "the row asks before it deletes")
        delete.tap()
        let row = app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", "first draft")).firstMatch
        let gone = XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: row)
        XCTAssertEqual(XCTWaiter().wait(for: [gone], timeout: 30), .completed, "deleted")
    }
}
