import XCTest

/// Settings is a full page (not a sheet): your picture on the DMs opens it, a swipe from the middle takes it away.
final class SettingsFeatureTests: MorpheusTestCase {
    private func openYou() {
        signIn()
        showDirectMessages()
        XCTAssertTrue(app.buttons["account-menu"].waitForExistence(timeout: 20), "your picture on the DMs")
        app.buttons["account-menu"].tap()
        XCTAssertTrue(app.buttons["profile-row"].waitForExistence(timeout: 20), "the Settings page")
    }

    func testSettingsIsAPageThatSwipesAway() throws {
        openYou()
        XCTAssertEqual(app.navigationBars.count, 0, "no title bar")
        goBack()
        XCTAssertTrue(app.buttons["account-menu"].waitForExistence(timeout: 20), "back on the DMs")
    }

    func testProfileCanBeEdited() throws {
        openYou()
        app.buttons["profile-row"].tap()
        // The core's profile rows (#963, #997): a picture, the display name and the status, the last two asking in an alert.
        XCTAssertTrue(app.buttons["own-name-row"].waitForExistence(timeout: 20), "the profile rows")
        XCTAssertTrue(app.buttons["own-status-row"].exists)
        XCTAssertTrue(app.buttons["own-picture"].exists || app.otherElements["own-picture"].exists)
        app.buttons["own-name-row"].tap()
        XCTAssertTrue(app.textFields["own-name"].waitForExistence(timeout: 20), "the name asked for")
        XCTAssertTrue(app.buttons["own-name-save"].exists)
    }

    func testDraggingTheMicrophoneSliderMovesItAndDoesNotCloseThePage() throws {
        openYou()
        app.buttons["settings-group-voicevideo"].tap()
        let slider = app.sliders["Microphone"]
        XCTAssertTrue(slider.waitForExistence(timeout: 20), "the microphone slider")
        let before = slider.normalizedSliderPosition
        slider.adjust(toNormalizedSliderPosition: 0.9)
        // A real drag along it, from its middle to its far end.
        let from = slider.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.5))
        from.press(forDuration: 0.05, thenDragTo: slider.coordinate(withNormalizedOffset: CGVector(dx: 1.0, dy: 0.5)))
        XCTAssertNotEqual(slider.normalizedSliderPosition, before, "the slider moved")
        XCTAssertTrue(app.sliders["Microphone"].exists, "the page stayed open")
    }

    func testAppearanceHasThemeTilesAndTheCustomSheet() throws {
        openYou()
        app.buttons["settings-group-appearance"].tap()
        XCTAssertTrue(app.buttons["theme-custom"].waitForExistence(timeout: 20), "the Custom tile")
        app.buttons["theme-custom"].tap()
        XCTAssertTrue(app.otherElements["colour-wheel"].waitForExistence(timeout: 20), "the colour wheel in the Custom sheet")
        XCTAssertTrue(app.buttons["colour-apply"].exists, "Apply at the sheet's foot")
    }

    func testChosenThemeSurvivesARestart() throws {
        openYou()
        app.buttons["settings-group-appearance"].tap()
        let midnight = app.buttons["theme-midnight"]
        XCTAssertTrue(midnight.waitForExistence(timeout: 20), "the Midnight tile")
        midnight.tap()
        app.terminate()
        app.launchArguments = app.launchArguments.filter { $0 != "-reset" }
        app.launch()
        XCTAssertTrue(app.buttons["search"].waitForExistence(timeout: 60), "signed in again")
        showDirectMessages()
        app.buttons["account-menu"].tap()
        app.buttons["settings-group-appearance"].tap()
        XCTAssertTrue(app.buttons["theme-midnight"].waitForExistence(timeout: 20))
        XCTAssertTrue(app.buttons["theme-midnight"].isSelected, "Midnight is still the look after a restart")
    }

    func testSecurityPageShowsTheDeviceStatus() throws {
        openYou()
        app.buttons["settings-group-security"].tap()
        XCTAssertTrue(app.staticTexts["This device"].waitForExistence(timeout: 30), "the device status")
    }

    func testVoiceAndHelpPagesOpen() throws {
        openYou()
        app.buttons["settings-group-voicevideo"].tap()
        XCTAssertTrue(app.staticTexts["Microphone"].waitForExistence(timeout: 20), "the volume rows")
        goBack()
        app.buttons["settings-group-help"].tap()
        XCTAssertTrue(app.staticTexts["Version"].waitForExistence(timeout: 20), "the help page")
    }
}
