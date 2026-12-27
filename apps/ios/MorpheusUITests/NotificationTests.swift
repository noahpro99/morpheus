import XCTest

/// Message notifications on the iPhone, Phase 1 (#1033): the permission is asked in Settings, a message from a second account that arrives while the
/// app is away is a notification, and a tap on it opens that chat.
final class NotificationTests: MorpheusTestCase {
    private let springboard = XCUIApplication(bundleIdentifier: "com.apple.springboard")

    private func openNotificationSettings() {
        signIn()
        showDirectMessages()
        XCTAssertTrue(app.buttons["me-button"].waitForExistence(timeout: 20), "your picture on the DMs")
        app.buttons["me-button"].tap()
        XCTAssertTrue(app.buttons["settings-group-notifications"].waitForExistence(timeout: 20), "the Notifications row")
        app.buttons["settings-group-notifications"].tap()
    }

    /// Allow in the system's question (it is the springboard's alert).
    private func allowTheSystemQuestion() {
        let allow = springboard.alerts.buttons["Allow"]
        XCTAssertTrue(allow.waitForExistence(timeout: 20), "the system asks for the permission")
        allow.tap()
    }

    func testSettingsAsksForThePermissionAndSaysDeliveryIsLimited() throws {
        openNotificationSettings()
        XCTAssertTrue(app.buttons["notify-device"].waitForExistence(timeout: 20) || app.switches["notify-device"].exists, "the device switch")
        XCTAssertTrue(app.staticTexts["notify-limited"].exists || app.otherElements["notify-limited"].exists || app.descendants(matching: .any)["notify-limited"].exists,
                      "the honest line about background delivery")
        XCTAssertTrue(app.buttons["notify-donate"].exists, "the donate row")
        keepShot(app, "notifications-settings-before", on: self)
        // The simulator keeps the answer between tests (an earlier test may have given it): the row is there only while the system has not been asked.
        let allow = app.buttons["notify-allow"]
        if allow.waitForExistence(timeout: 10) {
            allow.tap()
            allowTheSystemQuestion()
            let gone = XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: allow)
            XCTAssertEqual(XCTWaiter().wait(for: [gone], timeout: 20), .completed, "the row goes once the question is answered")
        }
        keepShot(app, "notifications-settings-after", on: self)
    }

    func testAMessageWhileTheAppIsAwayIsANotificationAndATapOpensTheChat() throws {
        openNotificationSettings()
        let allow = app.buttons["notify-allow"]
        if allow.waitForExistence(timeout: 10) {
            allow.tap()
            allowTheSystemQuestion()
        }
        goBack()
        goBack()
        XCTAssertTrue(app.buttons["room-bob"].waitForExistence(timeout: 20), "back on the direct messages")
        Thread.sleep(forTimeInterval: 3) // the listening has begun
        XCUIDevice.shared.press(.home)
        let bob = Homeserver.login("bob")
        let alice = Homeserver.login("alice")
        let dm = Homeserver.directRoom(token: alice)
        let words = "notify me \(UUID().uuidString.prefix(6))"
        Homeserver.say(words, room: dm, token: bob)
        // The banner of the system, from the springboard: the sender's name over the words.
        // (any element of the springboard that carries the words: the banner, or the notification on the cover sheet)
        let banner = springboard.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", words)).firstMatch
        if !banner.waitForExistence(timeout: 30) {
            // The banner may be gone by now: the cover sheet keeps the notification.
            springboard.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.0)).press(forDuration: 0.1, thenDragTo: springboard.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.8)))
        }
        if !banner.waitForExistence(timeout: 20) { print("--- springboard at failure ---\n\(springboard.debugDescription)") }
        XCTAssertTrue(banner.exists, "a notification banner")
        // A banner stays for about five seconds: take what is needed from it and tap it at once, and check and keep the rest afterwards.
        let label = banner.label
        let shot = springboard.screenshot()
        banner.tap()
        XCTAssertTrue(label.contains(words), "it carries the message: \(label)")
        XCTAssertTrue(label.contains("bob"), "and who sent it: \(label)")
        try? FileManager.default.createDirectory(atPath: "/tmp/morpheus-shots", withIntermediateDirectories: true)
        try? shot.pngRepresentation.write(to: URL(fileURLWithPath: "/tmp/morpheus-shots/notification-banner.png"))
        if !app.textFields["composer"].waitForExistence(timeout: 8) {
            print("TREE after the banner tap: app state \(app.state.rawValue) (4 is running in the foreground)")
            app.printTree()
            // The banner was gone before the tap landed: the notification is on the cover sheet.
            XCUIDevice.shared.press(.home)
            springboard.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.0)).press(forDuration: 0.1, thenDragTo: springboard.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.8)))
            let cell = springboard.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", words)).firstMatch
            if cell.waitForExistence(timeout: 10) { cell.tap() }
        }
        if !app.textFields["composer"].waitForExistence(timeout: 30) {
            print("TREE after the cover sheet: app state \(app.state.rawValue)")
            app.printTree()
        }
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30), "the tap opened the chat")
        XCTAssertTrue(app.staticTexts[words].waitForExistence(timeout: 30), "with the message in it")
        keepShot(app, "notification-opened-room", on: self)
    }
}
