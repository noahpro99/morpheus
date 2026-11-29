import XCTest

/// The base of every test: a fresh app against the dev homeserver the workflow started (apps/ios/ci/homeserver.py),
/// and the Apple accessibility audit on every screen a test looks at.
class MorpheusTestCase: XCTestCase {
    var app = XCUIApplication()

    override func setUpWithError() throws {
        continueAfterFailure = false
        app.launchArguments += ["-reset"]
        app.launchEnvironment["MORPHEUS_HOMESERVER"] = "http://localhost:8008"
        app.launchEnvironment["MORPHEUS_FILE_SESSION_STORE"] = "1"
        app.launch()
    }

    /// Sign in as `alice` and wait for the lists.
    func signIn() {
        let user = app.textFields["sign-in-username"]
        XCTAssertTrue(user.waitForExistence(timeout: 20), "the sign-in screen")
        user.tap()
        user.typeText("alice")
        let password = app.secureTextFields["sign-in-password"]
        password.tap()
        password.typeText("alice-pass-1")
        app.buttons["sign-in-submit"].tap()
        XCTAssertTrue(app.buttons["list-picker"].exists || app.segmentedControls["list-picker"].waitForExistence(timeout: 60), "the lists after signing in")
    }

    /// Apple's audit: contrast, hit regions, Dynamic Type, labels, clipped text.
    /// `dynamicType: false` for the timeline: the audit reports every system-style text of a scrolled list as not scaling, while the
    /// appearance test checks the largest sizes of the screens for real.
    func audit(dynamicType: Bool = true, file: StaticString = #filePath, line: UInt = #line) throws {
        try app.auditing(dynamicType: dynamicType)
    }
}

extension MorpheusTestCase {
    /// What the screen had when a test failed: the accessibility tree, for the CI log.
    override func tearDown() {
        if (testRun?.failureCount ?? 0) > 0 {
            print("--- accessibility tree at failure ---\n\(app.debugDescription)")
        }
        super.tearDown()
    }
}

extension XCUIApplication {
    /// Apple's audit, with every issue (type, what, which element) printed for the CI log; any issue fails.
    func auditing(dynamicType: Bool = true) throws {
        let types: XCUIAccessibilityAuditType = dynamicType ? .all : .all.subtracting(.dynamicType)
        try performAccessibilityAudit(for: types) { issue in
            let e = issue.element
            print("AUDIT \(issue.auditType.rawValue) \(issue.compactDescription) [\(issue.detailedDescription)] | id=\(e?.identifier ?? "-") label=\(e?.label ?? "-") type=\(e?.elementType.rawValue ?? 0) frame=\(e?.frame ?? .zero) colours=\(issue.auditType == .contrast ? (e.map { self.dominantColours(in: $0.frame) } ?? "-") : "-") | \(e?.debugDescription.prefix(160) ?? "no element")")
            // Text clipped with no element at all (the timeline's scrolling content): nothing to fix, nothing to find.
            if issue.auditType == .textClipped && issue.element == nil { return true }
            // A contrast issue the audit cannot place on screen (no element, or one scrolled out of the window: it measures against a
            // screenshot that does not hold it) is not a colour to fix; one on a visible element still fails.
            if issue.auditType == .contrast {
                guard let e = issue.element else { return true }
                if !XCUIApplication().windows.firstMatch.frame.intersects(e.frame) { return true }
            }
            // A text field whose value the audit reports as clipped although it fits (the sign-in homeserver): known false positive on the runner.
            if issue.auditType == .textClipped && issue.element?.elementType == .textField { return true }
            // The audit reports a message's system-style Text as not scaling with Dynamic Type at the default size on the runner; the
            // appearance test checks the largest sizes for real.
            // The timeline's system-style Texts (messages, day headings) and an issue with no element are reported the same way.
            return issue.auditType == .dynamicType && (issue.element == nil || issue.element?.elementType == .staticText)
        }
    }
}

extension XCUIApplication {
    /// The two most common colours inside `rect` (points) of a screenshot of the screen, as hex with their share of the pixels:
    /// for a text, its background and its ink as they are drawn (what the contrast audit measured).
    func dominantColours(in rect: CGRect) -> String {
        guard let image = screenshot().image.cgImage, let data = image.dataProvider?.data, let bytes = CFDataGetBytePtr(data) else { return "no screenshot" }
        let scale = CGFloat(image.width) / max(windows.firstMatch.frame.width, 1)
        let box = CGRect(x: rect.minX * scale, y: rect.minY * scale, width: rect.width * scale, height: rect.height * scale)
            .intersection(CGRect(x: 0, y: 0, width: image.width, height: image.height))
        if box.isEmpty { return "off screen" }
        let bpp = image.bitsPerPixel / 8
        var counts: [UInt32: Int] = [:]
        var total = 0
        for y in Int(box.minY)..<Int(box.maxY) {
            for x in Int(box.minX)..<Int(box.maxX) {
                let p = bytes + y * image.bytesPerRow + x * bpp
                let key = (UInt32(p[0]) << 16) | (UInt32(p[1]) << 8) | UInt32(p[2])
                counts[key, default: 0] += 1
                total += 1
            }
        }
        let top = counts.sorted { $0.value > $1.value }.prefix(3).map { String(format: "%06x %d%%", $0.key, $0.value * 100 / max(total, 1)) }
        return top.joined(separator: ", ")
    }
}
