import XCTest

/// The You sheet's pages.
final class SettingsFeatureTests: MorpheusTestCase {
    private func openYou() {
        signIn()
        app.buttons["account-menu"].tap()
        XCTAssertTrue(app.buttons["settings-profile"].waitForExistence(timeout: 20), "the You sheet")
    }

    func testProfileCanBeEdited() throws {
        openYou()
        app.buttons["settings-profile"].tap()
        XCTAssertTrue(app.textFields["profile-name"].waitForExistence(timeout: 20), "the profile editor")
        XCTAssertTrue(app.textFields["profile-status"].exists)
        XCTAssertTrue(app.buttons["profile-save"].exists)
    }

    func testSecurityPageShowsTheDeviceStatus() throws {
        openYou()
        app.buttons["settings-Security"].tap()
        XCTAssertTrue(app.staticTexts["This device"].waitForExistence(timeout: 30), "the device status")
    }

    func testVoiceAndHelpPagesOpen() throws {
        openYou()
        app.buttons["settings-VoiceVideo"].tap()
        XCTAssertTrue(app.staticTexts["Microphone"].waitForExistence(timeout: 20), "the volume rows")
        app.navigationBars.buttons.firstMatch.tap()
        app.buttons["settings-Help"].tap()
        XCTAssertTrue(app.staticTexts["Version"].waitForExistence(timeout: 20), "the help page")
    }
}
