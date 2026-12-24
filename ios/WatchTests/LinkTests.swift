import XCTest

/// The watch and an iPhone that really talk to each other: the simulator of
/// a watch that belongs to the simulator of an iPhone, on which Girens
/// answers as the made-up phone `playing` (`ci/watch-link-test.sh` sets
/// that up). Not run with the tests of the pages: without that iPhone the
/// watch has nobody to ask.
final class LinkTests: XCTestCase {
    private var app: XCUIApplication!

    override func setUp() {
        continueAfterFailure = false
        app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        app.launch()
    }

    private func part(_ id: String) -> XCUIElement {
        app.descendants(matching: .any).matching(identifier: id).firstMatch
    }

    private func wait(_ what: String, seconds: TimeInterval = 30, _ holds: @escaping () -> Bool) {
        let until = Date().addingTimeInterval(seconds)
        while !holds(), Date() < until {
            RunLoop.current.run(until: Date().addingTimeInterval(0.3))
        }
        if !holds() {
            let attachment = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
            attachment.name = "link-failed"
            attachment.lifetime = .keepAlways
            add(attachment)
            let notice = part("notice")
            XCTFail("\(what); the watch shows: \(notice.exists ? notice.label : app.debugDescription)")
        }
    }

    private func picture(_ name: String) {
        let attachment = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
    }

    /// The watch asks, the iPhone answers, and a button on the watch is
    /// done on the iPhone. Whether Girens was running on the iPhone or has
    /// to be started for it is up to whoever runs this.
    func testTheWatchControlsWhatTheIPhoneTells() {
        // A phone that has to start the app first takes a while, and
        // simulators that just found each other take minutes before an app
        // on the one reaches an app on the other.
        wait("the iPhone told what plays", seconds: 600) {
            self.part("title").exists && self.part("title").label == "Weather Systems"
        }
        picture("link")
        XCTAssertEqual(part("playPause").label, "Pause")
        part("playPause").tap()
        wait("the iPhone paused") { self.part("playPause").label == "Play" }
        // Not only what the watch expects: what the iPhone tells, also later.
        RunLoop.current.run(until: Date().addingTimeInterval(8))
        XCTAssertEqual(part("playPause").label, "Play")
        part("next").tap()
        wait("the iPhone went on to the next") { self.part("title").label == "Harbour Lights" }
        part("playPause").tap()
        wait("the iPhone plays again") { self.part("playPause").label == "Pause" }
        part("previous").tap()
        wait("the iPhone went back") { self.part("title").label == "Weather Systems" }
        // The first entries: those further down are not made until they show.
        wait("the iPhone told its queue") {
            if !self.part("queued-1").exists, self.part("queue").exists {
                self.part("queue").tap()
            }
            return self.part("queued-1").waitForExistence(timeout: 8)
        }
        picture("link-queue")
    }
}
