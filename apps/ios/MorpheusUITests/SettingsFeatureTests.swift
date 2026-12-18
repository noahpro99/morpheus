import XCTest

/// Settings is a full page (not a sheet): your picture on the DMs opens it, a swipe from the middle takes it away.
final class SettingsFeatureTests: MorpheusTestCase {
    private func openYou() {
        signIn()
        showDirectMessages()
        XCTAssertTrue(app.buttons["account-menu"].waitForExistence(timeout: 20), "your picture on the DMs")
        app.buttons["account-menu"].tap()
        XCTAssertTrue(app.buttons["settings-profile"].waitForExistence(timeout: 20), "the Settings page")
    }

    func testSettingsIsAPageThatSwipesAway() throws {
        openYou()
        XCTAssertEqual(app.navigationBars.count, 0, "no title bar")
        goBack()
        XCTAssertTrue(app.buttons["account-menu"].waitForExistence(timeout: 20), "back on the DMs")
    }

    func testProfileCanBeEdited() throws {
        openYou()
        app.buttons["settings-profile"].tap()
        XCTAssertTrue(app.textFields["profile-name"].waitForExistence(timeout: 20), "the profile editor")
        XCTAssertTrue(app.textFields["profile-status"].exists)
        XCTAssertTrue(app.buttons["profile-save"].exists)
    }

    func testAppearanceHasThemeTilesAndTheCustomSheet() throws {
        openYou()
        app.buttons["settings-Appearance"].tap()
        XCTAssertTrue(app.buttons["theme-custom"].waitForExistence(timeout: 20), "the Custom tile")
        app.buttons["theme-custom"].tap()
        XCTAssertTrue(app.otherElements["colour-wheel"].waitForExistence(timeout: 20), "the colour wheel in the Custom sheet")
        XCTAssertTrue(app.buttons["colour-apply"].exists, "Apply at the sheet's foot")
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
        goBack()
        app.buttons["settings-Help"].tap()
        XCTAssertTrue(app.staticTexts["Version"].waitForExistence(timeout: 20), "the help page")
    }
}
