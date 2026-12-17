import XCTest

/// The screens in light, dark and the largest Dynamic Type sizes (#521): each is audited by Apple's accessibility audit
/// and kept as a screenshot in the result bundle (no reference images: Linux cannot record them; the audit fails on
/// clipped text and low contrast).
final class AppearanceTests: XCTestCase {
    private let configurations: [(name: String, args: [String])] = [
        ("light", ["-AppleInterfaceStyle", "Light"]),
        ("dark", ["-AppleInterfaceStyle", "Dark"]),
        ("accessibility-xxxl", ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXXL"]),
    ]

    // One test per appearance: each signs in twice and audits two screens, which is more than a minute on the runner, and all three in one
    // test went past the 4 minute allowance of a test.
    func testSignInAndListsInLight() throws { try check(configurations[0]) }
    func testSignInAndListsInDark() throws { try check(configurations[1]) }
    func testSignInAndListsInTheLargestTextSize() throws { try check(configurations[2]) }

    /// When a test fails, the app's marks say whether its main thread was blocked (the UI query timeouts on the runner).
    override func tearDown() {
        if (testRun?.failureCount ?? 0) > 0 {
            print("APPEARANCE marks:\n\((try? String(contentsOfFile: MorpheusTestCase.marksFile, encoding: .utf8)) ?? "no marks file")")
        }
        super.tearDown()
    }

    private func check(_ configuration: (name: String, args: [String])) throws {
        continueAfterFailure = false
        do {
            let app = XCUIApplication()
            app.launchArguments += ["-reset"] + configuration.args
            app.launchEnvironment["MORPHEUS_HOMESERVER"] = "http://localhost:8008"
            app.launchEnvironment["MORPHEUS_FILE_SESSION_STORE"] = "1"
            app.launchEnvironment["MORPHEUS_SKIP_ONBOARDING"] = "1"
            app.launchEnvironment["MORPHEUS_TIMING_MARKS"] = MorpheusTestCase.marksFile
            try? FileManager.default.removeItem(atPath: MorpheusTestCase.marksFile)
            app.launch()
            let user = app.textFields["sign-in-username"]
            XCTAssertTrue(user.waitForExistence(timeout: 20), configuration.name)
            keep(app, "sign-in-\(configuration.name)")
            try app.auditing()

            let ready = XCTNSPredicateExpectation(predicate: NSPredicate(format: "isHittable == true"), object: user)
            _ = XCTWaiter().wait(for: [ready], timeout: 20)
            user.focusAndType("alice")
            app.secureTextFields["sign-in-password"].focusAndType("alice-pass-1")
            app.buttons["sign-in-submit"].tap()
            XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60), configuration.name)
            keep(app, "lists-\(configuration.name)")
            try app.auditing()
            app.terminate()
        }
    }

    private func keep(_ app: XCUIApplication, _ name: String) {
        let attachment = XCTAttachment(screenshot: app.screenshot())
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
    }
}
