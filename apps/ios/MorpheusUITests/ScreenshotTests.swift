import XCTest

/// One screenshot of each main screen, attached to the result bundle (the workflow exports them as an artifact, #955).
final class ScreenshotTests: MorpheusTestCase {
    private func keep(_ name: String) {
        Thread.sleep(forTimeInterval: 0.8)
        let attachment = XCTAttachment(screenshot: app.screenshot())
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
    }

    func testMainScreens() throws {
        signIn()
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60))
        app.buttons["server-Test Server"].tap()
        XCTAssertTrue(app.buttons["room-general"].waitForExistence(timeout: 20))
        keep("servers")
        app.swipeRight()
        XCTAssertTrue(app.buttons["room-bob"].waitForExistence(timeout: 20))
        keep("dms")
        app.buttons["room-bob"].tap()
        XCTAssertTrue(app.textFields["composer"].waitForExistence(timeout: 30))
        settle(app.textFields["composer"])
        keep("chat-dm")
        app.navigationBars.buttons.firstMatch.tap()
        XCTAssertTrue(app.buttons["account-menu"].waitForExistence(timeout: 20))
        app.buttons["account-menu"].tap()
        XCTAssertTrue(app.buttons["settings-Appearance"].waitForExistence(timeout: 20))
        keep("you")
        app.buttons["settings-Appearance"].tap()
        XCTAssertTrue(app.staticTexts["Theme"].waitForExistence(timeout: 20))
        keep("settings-appearance")
    }
}
