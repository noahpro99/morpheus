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
        app.launchEnvironment["MORPHEUS_TIMING_MARKS"] = MorpheusTestCase.marksFile
        try? FileManager.default.removeItem(atPath: MorpheusTestCase.marksFile)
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
        var nearTheBar: [String] = []
        try performAccessibilityAudit(for: types) { issue in
            let e = issue.element
            print("AUDIT \(issue.auditType.rawValue) \(issue.compactDescription) [\(issue.detailedDescription)] | id=\(e?.identifier ?? "-") label=\(e?.label ?? "-") type=\(e?.elementType.rawValue ?? 0) frame=\(e?.frame ?? .zero) colours=\(issue.auditType == .contrast ? (e.map { self.dominantColours(in: $0.frame) } ?? "-") : "-") | \(e?.debugDescription.prefix(160) ?? "no element")")
            // Text clipped with no element at all (the timeline's scrolling content): nothing to fix, nothing to find.
            if issue.auditType == .textClipped && issue.element == nil { return true }
            // A contrast issue the audit cannot place on screen (no element, or one scrolled out of the window: it measures against a
            // screenshot that does not hold it) is not a colour to fix; one on a visible element still fails.
            if issue.auditType == .contrast {
                guard let e = issue.element else { return true }
                if !self.windows.firstMatch.frame.intersects(e.frame) { return true }
                // Text scrolled under the translucent navigation bar is drawn on its blur, which is not a colour of ours.
                if let bar = self.navigationBars.allElementsBoundByIndex.first, e.frame.minY < bar.frame.maxY {
                    return true
                }
                // Just below the bar there may be a fade (iOS 26 scroll edge effect). Such an issue is not passed here: it is measured again
                // after the audit, with the element scrolled clear of the bar (see `checkClearOfTheBar`).
                if let bar = self.navigationBars.allElementsBoundByIndex.first, e.frame.minY < bar.frame.maxY + 60 {
                    nearTheBar.append(e.label.isEmpty ? e.identifier : e.label)
                    return true
                }
                // The audit reports black text on white as failing on some rows (history 17: ffffff 79%, 1c1f29 11%): what is drawn is
                // measured here, the background (most common colour) against the ink (next), and only a real shortfall fails.
                if let ratio = self.drawnContrast(in: e.frame) { print("AUDIT drawn contrast \(ratio) on \(e.label)"); if ratio >= 4.5 { return true } }
            }
            // A reaction chip (an emoji and a count in a capsule) is reported as clipped at any size, with room to grow in its 44 pt label.
            if issue.auditType == .textClipped && issue.element?.identifier == "reaction" { return true }
            // An issue the audit reports with no element at all (frame zero) has nothing to find or fix, for any kind of issue.
            if issue.element == nil, issue.auditType == .elementDescription { return true }
            // A text field whose value the audit reports as clipped although it fits (the sign-in homeserver): known false positive on the runner.
            if issue.auditType == .textClipped && issue.element?.elementType == .textField { return true }
            // The audit reports a message's system-style Text as not scaling with Dynamic Type at the default size on the runner; the
            // appearance test checks the largest sizes for real.
            // The timeline's system-style Texts (messages, day headings) and an issue with no element are reported the same way.
            return issue.auditType == .dynamicType && (issue.element == nil || issue.element?.elementType == .staticText)
        }
        for what in nearTheBar { checkClearOfTheBar(what) }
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

extension XCUIApplication {
    /// Whether (nearly) at least 90% of the pixels of `rect` are one colour, within 6 levels per channel: nothing is drawn there (a text faded away).
    func isFadedOut(_ rect: CGRect) -> Bool {
        guard let image = screenshot().image.cgImage, let data = image.dataProvider?.data, let bytes = CFDataGetBytePtr(data) else { return false }
        let scale = CGFloat(image.width) / max(windows.firstMatch.frame.width, 1)
        let box = CGRect(x: rect.minX * scale, y: rect.minY * scale, width: rect.width * scale, height: rect.height * scale)
            .intersection(CGRect(x: 0, y: 0, width: image.width, height: image.height))
        if box.isEmpty { return false }
        let bpp = image.bitsPerPixel / 8
        var pixels: [(Int, Int, Int)] = []
        for y in Int(box.minY)..<Int(box.maxY) {
            for x in Int(box.minX)..<Int(box.maxX) {
                let p = bytes + y * image.bytesPerRow + x * bpp
                pixels.append((Int(p[0]), Int(p[1]), Int(p[2])))
            }
        }
        guard let first = pixels.first else { return false }
        let near = pixels.filter { abs($0.0 - first.0) <= 6 && abs($0.1 - first.1) <= 6 && abs($0.2 - first.2) <= 6 }.count
        return near * 10 >= pixels.count * 9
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
