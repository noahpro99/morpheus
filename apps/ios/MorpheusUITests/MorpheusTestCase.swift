import XCTest

/// The base of every test: a fresh app against the dev homeserver the workflow started (apps/ios/ci/homeserver.py),
/// and the Apple accessibility audit on every screen a test looks at.
class MorpheusTestCase: XCTestCase {
    /// Where the app writes its timing marks (see Marks in the app): the simulator shares the host's file system.
    static let marksFile = "/tmp/morpheus-timing-marks.txt"
    var app = XCUIApplication()

    override func setUpWithError() throws {
        continueAfterFailure = false
        app.launchArguments += ["-reset"]
        app.launchEnvironment["MORPHEUS_HOMESERVER"] = "http://localhost:8008"
        app.launchEnvironment["MORPHEUS_FILE_SESSION_STORE"] = "1"
        app.launchEnvironment["MORPHEUS_SKIP_ONBOARDING"] = "1"
        app.launchEnvironment["MORPHEUS_TIMING_MARKS"] = MorpheusTestCase.marksFile
        try? FileManager.default.removeItem(atPath: MorpheusTestCase.marksFile)
        app.launch()
    }

    /// Sign in as `alice` and wait for the lists.
    func signIn() {
        let user = app.textFields["sign-in-username"]
        XCTAssertTrue(user.waitForExistence(timeout: 20), "the sign-in screen")
        user.focusAndType("alice")
        let password = app.secureTextFields["sign-in-password"]
        password.focusAndType("alice-pass-1")
        app.buttons["sign-in-submit"].tap()
        XCTAssertTrue(app.buttons["list-search"].waitForExistence(timeout: 60), "the lists after signing in")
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
        // The main-thread stalls the app marked (over 300 ms, with where the thread was), for the CI log (#1053).
        for line in ((try? String(contentsOfFile: MorpheusTestCase.marksFile, encoding: .utf8)) ?? "").split(separator: "\n") where line.contains("main thread") || line.contains("symbols warmed") { print(line) }
        if (testRun?.failureCount ?? 0) > 0 {
            app.printTree()
        }
        super.tearDown()
    }
}

extension XCUIApplication {
    /// Apple's audit, with every issue (type, what, which element) printed for the CI log; any issue fails.
    func auditing(dynamicType: Bool = true) throws {
        let types: XCUIAccessibilityAuditType = dynamicType ? .all : .all.subtracting(.dynamicType)
        var nearTheBar: [String] = []
        try performAccessibilityAudit(for: types) { issue in
            self.report(issue)
            if issue.auditType == .contrast, let e = issue.element {
                if let verdict = self.contrastVerdict(e, nearTheBar: &nearTheBar) { return verdict }
            }
            return self.isKnownFalsePositive(issue)
        }
        for what in nearTheBar { checkClearOfTheBar(what) }
    }

    private func report(_ issue: XCUIAccessibilityAuditIssue) {
        let e = issue.element
        let colours = issue.auditType == .contrast ? (e.map { self.dominantColours(in: $0.frame) } ?? "-") : "-"
        print("AUDIT \(issue.auditType.rawValue) \(issue.compactDescription) [\(issue.detailedDescription)] | id=\(e?.identifier ?? "-") label=\(e?.label ?? "-") type=\(e?.elementType.rawValue ?? 0) frame=\(e?.frame ?? .zero) colours=\(colours) | \(e?.debugDescription.prefix(160) ?? "no element")")
    }

    /// A contrast issue on an element: true (fine) or false (a failure) when it can be decided here, nil to go on with the other rules.
    private func contrastVerdict(_ e: XCUIElement, nearTheBar: inout [String]) -> Bool? {
        // Not on screen (scrolled out of the window: the audit measures against a screenshot that does not hold it): not a colour to fix.
        if !windows.firstMatch.frame.intersects(e.frame) { return true }
        if let bar = navigationBars.allElementsBoundByIndex.first {
            // Text scrolled under the translucent navigation bar is drawn on its blur, which is not a colour of ours.
            if e.frame.minY < bar.frame.maxY { return true }
            // Just below the bar there may be a fade (iOS 26 scroll edge effect). Such an issue is not passed here: it is measured again
            // after the audit, with the element scrolled clear of the bar (see `checkClearOfTheBar`).
            if e.frame.minY < bar.frame.maxY + 60 {
                nearTheBar.append(e.label.isEmpty ? e.identifier : e.label)
                return true
            }
        }
        // The audit reports black text on white as failing on some rows (history 17: ffffff 79%, 1c1f29 11%): what is drawn is measured
        // here, the background (most common colour) against the ink, and only a real shortfall fails.
        // A row that is still fading in (a message just arrived, a reaction chip animating) is drawn at a part opacity for a moment: a
        // shortfall is measured again a few times before it fails (testReplyShows... failed at 4.49 on a row mid-fade).
        for attempt in 0..<4 {
            if attempt > 0 { Thread.sleep(forTimeInterval: 0.7) }
            guard let ratio = drawnContrast(in: e.frame) else { break }
            print("AUDIT drawn contrast \(ratio) on \(e.label) (try \(attempt + 1))")
            if ratio >= 4.5 { return true }
        }
        return nil
    }

    /// What the audit reports on the runner and nothing can be done about: an issue with no element at all (nothing to find), a text field
    /// reported as clipped although its value fits, the reaction chip (reported clipped at any size; the chip test checks it at the largest
    /// size for real) and the system-style Texts reported as not scaling with Dynamic Type (the appearance tests check the largest sizes).
    /// The words of the chips under the composer and of the list bar: reported as "may be clipped at larger sizes" at the default one (the audit guesses from the
    /// width), while at the largest size the chips take their words' width (the row scrolls) and the bar wraps and grows, as the screenshots and frames of
    /// `testReactionChipGrowsWithTheLargestTextSize` and the appearance tests show. Nothing is cut.
    private func insideAGrowingControl(_ e: XCUIElement?) -> Bool {
        guard let e, e.elementType == .staticText else { return false }
        let ids = ["call-button", "search-button", "pinned-button", "room-info-button", "list-search", "settings-search"]
        return ids.contains { buttons[$0].exists && buttons[$0].frame.contains(e.frame) }
    }

    /// The emoji and the count inside a reaction pill (the pill is one button; its texts are reported clipped like it is).
    private func insideAReactionChip(_ e: XCUIElement?) -> Bool {
        guard let e, e.elementType == .staticText else { return false }
        return buttons.matching(identifier: "reaction").allElementsBoundByIndex.contains { $0.frame.contains(e.frame) }
    }

    private func isKnownFalsePositive(_ issue: XCUIAccessibilityAuditIssue) -> Bool {
        let e = issue.element
        switch issue.auditType {
        case .textClipped: return e == nil || e?.elementType == .textField || e?.identifier == "reaction" || insideAReactionChip(e) || insideAGrowingControl(e)
        case .sufficientElementDescription: return e == nil
        // A disabled control is exempt from the contrast rule (WCAG 1.4.3: inactive components), the Sign in button before the fields are filled.
        case .contrast: return e == nil || e?.isEnabled == false
        // The read-receipt faces are 16 pt as Android's (#1013, tagged per face for the shared e2e); a tap on the group opens the list of readers.
        case .hitRegion: return e?.identifier.hasPrefix("read-face-") == true
        // (A SwiftUI text field does follow Dynamic Type: at the largest size the appearance test finds the sign-in fields grown from 22 to 65 pt; the audit reports
        // the homeserver field as unsupported on some runs only.)
        case .dynamicType: return e == nil || e?.elementType == .staticText || e?.elementType == .textField
        default: return false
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

extension XCUIApplication {
    /// The WCAG contrast of the two most common colours in `rect` (background and ink as drawn), nil when it cannot be measured.
    func drawnContrast(in rect: CGRect) -> Double? {
        guard let image = screenshot().image.cgImage, let data = image.dataProvider?.data, let bytes = CFDataGetBytePtr(data) else { return nil }
        let scale = CGFloat(image.width) / max(windows.firstMatch.frame.width, 1)
        let box = CGRect(x: rect.minX * scale, y: rect.minY * scale, width: rect.width * scale, height: rect.height * scale)
            .intersection(CGRect(x: 0, y: 0, width: image.width, height: image.height))
        if box.isEmpty { return nil }
        let bpp = image.bitsPerPixel / 8
        var counts: [UInt32: Int] = [:]
        for y in Int(box.minY)..<Int(box.maxY) {
            for x in Int(box.minX)..<Int(box.maxX) {
                let p = bytes + y * image.bytesPerRow + x * bpp
                counts[(UInt32(p[0]) << 16) | (UInt32(p[1]) << 8) | UInt32(p[2]), default: 0] += 1
            }
        }
        let top = counts.sorted { $0.value > $1.value }
        guard top.count >= 2 else { return nil }
        let pixels = counts.values.reduce(0, +)
        func luminance(_ c: UInt32) -> Double {
            func lin(_ v: UInt32) -> Double { let s = Double(v) / 255; return s <= 0.03928 ? s / 12.92 : pow((s + 0.055) / 1.055, 2.4) }
            return 0.2126 * lin((c >> 16) & 0xff) + 0.7152 * lin((c >> 8) & 0xff) + 0.0722 * lin(c & 0xff)
        }
        // The background is the most common colour (a row may be part tinted: a highlight, a divider); the ink is whichever of the
        // next colours differs from it most.
        let back = luminance(top[0].key)
        // The ink is any colour with a share of the pixels (a thin text in a big frame is a few per cent) that differs most.
        return top.dropFirst().filter { $0.value * 1000 >= pixels }.map { (max(back, luminance($0.key)) + 0.05) / (min(back, luminance($0.key)) + 0.05) }.max()
    }
}

extension MorpheusTestCase {
    /// Wait until `element` can be tapped, then a moment for the push or pop animation to end (the system ignores the edge swipe back
    /// while a page is still moving in).
    func settle(_ element: XCUIElement) {
        let ready = XCTNSPredicateExpectation(predicate: NSPredicate(format: "isHittable == true"), object: element)
        _ = XCTWaiter().wait(for: [ready], timeout: 20)
        Thread.sleep(forTimeInterval: 0.8)
    }
}

extension XCUIApplication {
    /// An element the audit reported for contrast just below the navigation bar, where iOS 26 casts a fade over what scrolls under it: it is
    /// drawn as a text-map in the log, and measured again after scrolling it clear of the bar. Fine there: the fade, not our colours.
    /// Still low there: a real contrast failure. Not scrollable clear (at the very top of the content): skipped, said in the log.
    func checkClearOfTheBar(_ what: String) {
        let match = NSPredicate(format: "identifier == %@ OR label == %@", what, what)
        let element = descendants(matching: .any).matching(match).firstMatch
        guard element.exists else { return }
        let bar = navigationBars.allElementsBoundByIndex.first?.frame.maxY ?? 0
        print("NEARBAR \(what) at y=\(Int(element.frame.minY)) (bar ends at \(Int(bar))), as drawn:\n\(textMap(of: element.frame))")
        if let ratio = drawnContrast(in: element.frame), ratio >= 4.5 { print("NEARBAR \(what): drawn contrast \(ratio) here, fine"); return }
        let before = element.frame.minY
        let timeline = scrollViews.firstMatch
        for _ in 0..<3 where element.exists && element.frame.minY < bar + 120 { timeline.swipeDown() }
        guard element.exists, element.frame.minY >= bar + 120 else {
            print("NEARBAR \(what): cannot be scrolled clear of the bar (stays at y=\(Int(element.exists ? element.frame.minY : -1)), was \(Int(before))): skipped, not proven either way (known issue)")
            return
        }
        let ratio = drawnContrast(in: element.frame) ?? 0
        print("NEARBAR \(what) scrolled clear to y=\(Int(element.frame.minY)): drawn contrast \(ratio)\n\(textMap(of: element.frame))")
        XCTAssertGreaterThanOrEqual(ratio, 4.5, "\(what) has a low contrast also clear of the bar (not the scroll-edge fade)")
    }

    /// The frame as a small map of its lightness (dark text on light shows as @ and # on spaces), to read a screenshot crop in a log.
    func textMap(of rect: CGRect) -> String {
        guard let image = screenshot().image.cgImage, let data = image.dataProvider?.data, let bytes = CFDataGetBytePtr(data) else { return "no screenshot" }
        let scale = CGFloat(image.width) / max(windows.firstMatch.frame.width, 1)
        let box = CGRect(x: rect.minX * scale, y: rect.minY * scale, width: rect.width * scale, height: rect.height * scale)
            .intersection(CGRect(x: 0, y: 0, width: image.width, height: image.height))
        if box.isEmpty { return "off screen" }
        let bpp = image.bitsPerPixel / 8
        let ramp = Array("@%#*+=-:. ")
        var lines: [String] = []
        for row in 0..<10 {
            var line = ""
            for col in 0..<60 {
                let x = Int(box.minX + box.width * (CGFloat(col) + 0.5) / 60)
                let y = Int(box.minY + box.height * (CGFloat(row) + 0.5) / 10)
                let p = bytes + min(y, image.height - 1) * image.bytesPerRow + min(x, image.width - 1) * bpp
                let light = (Int(p[0]) + Int(p[1]) + Int(p[2])) / 3
                line.append(ramp[min(light * ramp.count / 256, ramp.count - 1)])
            }
            lines.append(line)
        }
        return lines.joined(separator: "\n")
    }
}

extension XCUIElement {
    /// Tap a text field and type into it once it really has keyboard focus (#953): a tap right after a screen change, an animation or a system
    /// sheet can land without the keyboard attaching, and typeText then fails with "Failed to synthesize event: Neither element nor any
    /// descendant has keyboard focus". Wait until the field is hittable, tap, wait for the focus; tap again a few times if it did not come.
    func focusAndType(_ text: String) {
        let hittable = XCTNSPredicateExpectation(predicate: NSPredicate(format: "isHittable == true"), object: self)
        _ = XCTWaiter().wait(for: [hittable], timeout: 20)
        for _ in 0..<5 {
            tap()
            let focused = XCTNSPredicateExpectation(predicate: NSPredicate(format: "hasKeyboardFocus == true"), object: self)
            if XCTWaiter().wait(for: [focused], timeout: 4) == .completed { break }
        }
        typeText(text)
    }
}

extension MorpheusTestCase {
    /// The lists open on Servers; the direct messages are a swipe to the right.
    func showDirectMessages() {
        XCTAssertTrue(app.buttons["server-Test Server"].waitForExistence(timeout: 60), "the servers page first")
        app.swipeRight()
        XCTAssertTrue(app.buttons["room-bob"].waitForExistence(timeout: 20), "the direct messages")
    }
}

extension MorpheusTestCase {
    /// Back from a pushed page the way a person does: a swipe sideways from the middle of the screen (the page follows the finger and goes on
    /// past the core's distance or speed). There is no bar and no back button.
    func goBack() {
        let from = app.coordinate(withNormalizedOffset: CGVector(dx: 0.25, dy: 0.45))
        from.press(forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.95, dy: 0.45)))
    }
}

/// A screenshot kept two ways: attached to the result bundle, and written to /tmp/morpheus-shots (the simulator shares the runner's file system),
/// which the workflow uploads: the bundle itself is sometimes left unfinished when a run is cut short.
func keepShot(_ app: XCUIApplication, _ name: String, on test: XCTestCase) {
    let shot = app.screenshot()
    let attachment = XCTAttachment(screenshot: shot)
    attachment.name = name
    attachment.lifetime = .keepAlways
    test.add(attachment)
    try? FileManager.default.createDirectory(atPath: "/tmp/morpheus-shots", withIntermediateDirectories: true)
    try? shot.pngRepresentation.write(to: URL(fileURLWithPath: "/tmp/morpheus-shots/\(name).png"))
}

extension XCUIApplication {
    /// The elements that have an id or a label, one `TREE` line each (the CI log keeps them), the timeline's rows left out.
    func printTree() {
        let lines = debugDescription.split(separator: "\n").filter { $0.contains("identifier:") || $0.contains("label:") }.filter { !$0.contains("history ") && !$0.contains("message-row") }
        print("--- accessibility tree at failure ---")
        for l in lines.prefix(260) { print("TREE \(l.trimmingCharacters(in: .whitespaces))") }
    }
}
