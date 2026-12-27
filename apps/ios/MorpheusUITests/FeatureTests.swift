import XCTest

/// The room list's unread count, formatted messages and end-to-end encryption (#520).
final class UnreadTests: MorpheusTestCase {
    func testUnreadCountOnTheDirectMessageClearsWhenItIsOpened() throws {
        let bob = Homeserver.login("bob")
        let alice = Homeserver.login("alice")
        let dm = Homeserver.directRoom(token: alice)
        XCTAssertFalse(dm.isEmpty, "the seeded direct chat")
        Homeserver.say("unread ping \(UUID().uuidString.prefix(6))", room: dm, token: bob)
        signIn()
        showDirectMessages()
        let badge = app.staticTexts.matching(NSPredicate(format: "label ENDSWITH 'unread'")).firstMatch
        XCTAssertTrue(badge.waitForExistence(timeout: 60), "the direct chat shows how many messages are unread")
        app.buttons["room-bob"].tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        goBack()
        XCTAssertTrue(app.buttons["room-bob"].waitForExistence(timeout: 20))
        let gone = XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: badge)
        XCTAssertEqual(XCTWaiter().wait(for: [gone], timeout: 30), .completed, "opening the chat read it: no count")
    }
}

final class RichTextTests: MorpheusTestCase {
    private func openDirect() {
        signIn()
        showDirectMessages()
        let row = app.buttons["room-bob"]
        XCTAssertTrue(row.waitForExistence(timeout: 60))
        row.tap()
    }

    func testFormattedMessageShowsItsStylesNotItsMarkup() throws {
        let bob = Homeserver.login("bob")
        let dm = Homeserver.directRoom(token: Homeserver.login("alice"))
        Homeserver.say("**bold** and *italic* and `code`", html: "<strong>bold</strong> and <em>italic</em> and <code>code</code>", room: dm, token: bob)
        Homeserver.say("> quoted line\n- one\n- two", html: "<blockquote>quoted line</blockquote><ul><li>one</li><li>two</li></ul>", room: dm, token: bob)
        openDirect()
        let styled = app.staticTexts.matching(identifier: "message").matching(NSPredicate(format: "label == 'bold and italic and code'")).firstMatch
        XCTAssertTrue(styled.waitForExistence(timeout: 60), "the text without the markdown characters")
        XCTAssertTrue(app.staticTexts["quoted line"].waitForExistence(timeout: 10), "the quote")
        // The quote's bar is decoration (hidden from accessibility: a 3 pt element failed the 44 pt hit-region audit).
        XCTAssertEqual(app.staticTexts.matching(identifier: "list-marker").count, 2, "two bullets")
        XCTAssertTrue(app.staticTexts["one"].exists && app.staticTexts["two"].exists)
        try audit(dynamicType: false)
    }
}

final class EncryptionTests: MorpheusTestCase {
    func testMessageInAnEncryptedChannelIsCipherTextOnTheServerAndTextOnTheScreen() throws {
        let alice = Homeserver.login("alice")
        let name = "vault\(UUID().uuidString.prefix(5).lowercased())"
        let room = Homeserver.encryptedChannel(named: name, token: alice)
        XCTAssertFalse(room.isEmpty)
        signIn()
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 30), "the servers list")
        app.buttons["server-Test Server"].tap()
        let channel = app.buttons["room-\(name)"].firstMatch
        XCTAssertTrue(channel.waitForExistence(timeout: 30), "the encrypted channel")
        channel.tap()
        let secret = "top secret \(UUID().uuidString.prefix(6))"
        app.textFields["composer"].tap()
        app.textFields["composer"].typeText(secret)
        app.buttons["send"].tap()
        let row = app.staticTexts.matching(identifier: "message").matching(NSPredicate(format: "label == %@", secret)).firstMatch
        let sent = NSPredicate(format: "exists == true AND value == 'sent'")
        XCTAssertEqual(XCTWaiter().wait(for: [XCTNSPredicateExpectation(predicate: sent, object: row)], timeout: 90), .completed, "sent and shown as text")

        let stored = Homeserver.events(room: room, token: alice).filter { $0["type"] as? String != "m.room.member" && $0["type"] as? String != "m.room.encryption" }
        XCTAssertTrue(stored.contains { $0["type"] as? String == "m.room.encrypted" }, "the server holds an encrypted event: \(stored.map { $0["type"] ?? "" })")
        XCTAssertFalse("\(stored)".contains(secret), "the server never sees the text")

        // A fresh start from the stored session: the history decrypts again.
        app.terminate()
        app.launchArguments = app.launchArguments.filter { $0 != "-reset" }
        app.launch()
        XCTAssertTrue(app.buttons["list-search"].waitForExistence(timeout: 60), "signed in again")
        // The app reopens the chat it ended in (#1010), once the lists are known: it is already open (and covers the list) or the person opens it.
        if !app.textFields["composer"].waitForExistence(timeout: 20) {
            XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 30), "the servers list again")
            app.buttons["server-Test Server"].tap()
            let again = app.buttons["room-\(name)"].firstMatch
            XCTAssertTrue(again.waitForExistence(timeout: 30))
            settle(again)
            again.tap()
        }
        XCTAssertTrue(app.staticTexts.matching(identifier: "message").matching(NSPredicate(format: "label == %@", secret)).firstMatch.waitForExistence(timeout: 60), "the message decrypts after a restart")
    }
}
