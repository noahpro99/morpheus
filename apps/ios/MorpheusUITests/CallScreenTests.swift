import XCTest

/// The call screen opens from a voice channel's row. The seeded server may have no voice channel: then there is nothing to open.
final class CallScreenTests: MorpheusTestCase {
    func testVoiceChannelOpensTheCallScreenWithItsControls() throws {
        signIn()
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60))
        app.buttons["server-Test Server"].tap()
        let voice = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'room-' AND identifier CONTAINS[c] 'voice'")).firstMatch
        guard voice.waitForExistence(timeout: 15) else { throw XCTSkip("the seeded server has no voice channel") }
        settle(voice)
        voice.tap()
        XCTAssertTrue(app.buttons["call-hangup"].waitForExistence(timeout: 30), "the call screen")
        XCTAssertTrue(app.buttons["Mute"].exists)
        app.buttons["call-hangup"].tap()
        XCTAssertTrue(app.buttons["list-search"].waitForExistence(timeout: 30), "back on the lists")
    }
}
