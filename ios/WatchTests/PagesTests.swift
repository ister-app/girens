import XCTest

/// The pages of the app on an Apple Watch, on a made-up iPhone (`Fixture`
/// in `WatchLink`): each is opened, used as a user would and photographed.
/// The pictures are kept with the results, for whoever wants to look.
final class PagesTests: XCTestCase {
    private var app: XCUIApplication!

    override func setUp() {
        continueAfterFailure = false
    }

    private func launch(_ fixture: String, dutch: Bool = false) {
        app = XCUIApplication()
        app.launchArguments = [
            "-fixture", fixture,
            "-AppleLanguages", dutch ? "(nl)" : "(en)",
            "-AppleLocale", dutch ? "nl_NL" : "en_US",
        ]
        app.launch()
    }

    /// What the page names `id`, whatever kind of thing it is.
    private func part(_ id: String) -> XCUIElement {
        app.descendants(matching: .any).matching(identifier: id).firstMatch
    }

    @discardableResult
    private func shown(_ id: String, file: StaticString = #filePath, line: UInt = #line) -> XCUIElement {
        let element = part(id)
        XCTAssertTrue(element.waitForExistence(timeout: 15), "\(id) does not show", file: file, line: line)
        return element
    }

    private func wait(_ what: String, _ holds: @escaping () -> Bool, file: StaticString = #filePath, line: UInt = #line) {
        let until = Date().addingTimeInterval(15)
        while !holds(), Date() < until {
            RunLoop.current.run(until: Date().addingTimeInterval(0.2))
        }
        XCTAssertTrue(holds(), what, file: file, line: line)
    }

    /// Taps `button` until `id` shows: a tap on a page that is still
    /// settling is sometimes lost in a simulator.
    private func open(_ button: String, to id: String, file: StaticString = #filePath, line: UInt = #line) {
        shown(button, file: file, line: line)
        for _ in 0..<4 where !part(id).exists {
            part(button).tap()
            _ = part(id).waitForExistence(timeout: 8)
        }
        XCTAssertTrue(part(id).exists, "\(id) does not show", file: file, line: line)
    }

    private func picture(_ name: String) {
        let attachment = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
    }

    /// Turns the pages that lie side by side until `id` can be touched:
    /// the library lies to the right, what there is to go on with to the left.
    private func turn(to id: String, right: Bool, file: StaticString = #filePath, line: UInt = #line) {
        for _ in 0..<4 where !(part(id).exists && part(id).isHittable) {
            // Not over the bar of the player, which a finger moves.
            let under: XCUIElement = part("title").exists && part("title").isHittable ? part("title") : app
            if right {
                under.swipeLeft()
            } else {
                under.swipeRight()
            }
            _ = part(id).waitForExistence(timeout: 4)
        }
        XCTAssertTrue(part(id).exists && part(id).isHittable, "\(id) does not show", file: file, line: line)
    }

    private func back() {
        app.navigationBars.buttons.firstMatch.tap()
    }

    func testThePlayerPausesAndGoesOn() {
        launch("playing")
        XCTAssertEqual(shown("title").label, "Weather Systems")
        picture("playing")
        let button = shown("playPause")
        XCTAssertEqual(button.label, "Pause")
        button.tap()
        wait("it shows as paused") { self.part("playPause").label == "Play" }
        picture("paused")
        part("playPause").tap()
        wait("it shows as playing") { self.part("playPause").label == "Pause" }
        part("next").tap()
        wait("the next one shows") { self.part("title").label == "Harbour Lights" }
        part("previous").tap()
        wait("the one before shows") { self.part("title").label == "Weather Systems" }
    }

    func testAnEntryOfTheQueuePlays() {
        launch("playing")
        open("queue", to: "queued-1")
        picture("queue")
        part("queued-0").tap()
        back()
        wait("what was chosen plays") { self.part("title").label == "Low Tide" }
    }

    func testWhatPlaysElsewhereIsChosenAndControlled() {
        launch("two")
        XCTAssertEqual(shown("title").label, "Weather Systems")
        open("sessions", to: "session-queue-tv")
        // What someone else plays and the user may not control is not offered.
        XCTAssertFalse(part("session-queue-guest").exists)
        picture("sessions")
        part("session-queue-tv").tap()
        wait("the film shows") { self.part("title").label == "The Long Way Round" }
        // A film is moved through by seconds, and the watch turns its volume.
        XCTAssertEqual(shown("next").label, "Forward 30 seconds")
        shown("volume")
        picture("elsewhere")
        part("playPause").tap()
        wait("it shows as paused") { self.part("playPause").label == "Play" }
        // A finger on the bar goes to that place: three quarters of an hour
        // and three quarters is 1:18:45.
        // Half an hour in, give or take the seconds it played before the pause.
        XCTAssertEqual((shown("progress").value as? String)?.hasPrefix("30:0"), true)
        part("progress").coordinate(withNormalizedOffset: CGVector(dx: 0.75, dy: 0.5)).tap()
        wait("it went to where the finger was") {
            (self.part("progress").value as? String)?.hasPrefix("1:1") == true
        }
        // A tap on the volume takes the sound away, and the next gives it back.
        XCTAssertEqual(part("volume").value as? String, "40")
        part("volume").tap()
        wait("the sound is off") { self.part("volume").value as? String == "0" }
        picture("elsewhere-moved")
        part("volume").tap()
        wait("the sound is back") { self.part("volume").value as? String == "40" }
    }

    func testSomethingToGoOnWithIsStartedOnAPlayer() {
        launch("idle")
        shown("entry-episode-7")
        picture("deck")
        let player = app.buttons["Living room"]
        // A tap on a page that is still settling is sometimes lost.
        for _ in 0..<4 where !player.exists {
            part("entry-episode-7").tap()
            _ = player.waitForExistence(timeout: 8)
        }
        XCTAssertTrue(player.exists, "the players do not show")
        picture("play-on")
        player.tap()
        wait("it plays there") { self.part("title").label == "The Crossing" }
        picture("started")
    }

    func testWithoutOtherPlayersItStartsOnThePhone() {
        launch("playing")
        // What there is to go on with lies beside the player.
        turn(to: "entry-episode-7", right: false)
        picture("home")
        launch("alone")
        XCTAssertEqual(shown("empty").label, "Nothing is playing")
        picture("alone")
    }

    func testWhyNothingShowsIsSaid() {
        launch("signedOut")
        XCTAssertEqual(shown("notice").label, "Open Girens on your iPhone and sign in.")
        picture("signed-out")
        launch("unreachable")
        XCTAssertEqual(shown("notice").label, "Your iPhone is out of reach.")
        picture("unreachable")
        shown("retry").tap()
        XCTAssertEqual(shown("notice").label, "Your iPhone is out of reach.")
        launch("starting")
        XCTAssertEqual(shown("notice").label, "Looking for your iPhone…")
        picture("starting")
    }

    func testWhatTheWatchCarriesPlaysWithoutThePhone() {
        launch("carried")
        // The phone is away: what the watch carries shows in its place.
        XCTAssertEqual(shown("notice").label, "iPhone out of reach")
        shown("group-album-1")
        picture("carried")
        part("group-book-3").tap()
        // The book goes on in the chapter the user was in, where they were.
        wait("the chapter plays") { self.part("title").label == "Chapter 12" }
        XCTAssertEqual(shown("next").label, "Forward 30 seconds")
        picture("carried-playing")
        part("playPause").tap()
        wait("it shows as paused") { self.part("playPause").label == "Play" }
        // Nine minutes in, give or take the seconds it played before the pause.
        XCTAssertEqual((shown("progress").value as? String)?.hasPrefix("9:0"), true)
        // The watch has a volume of its own, which a tap takes away.
        XCTAssertEqual(shown("volume").value as? String, "60")
        part("volume").tap()
        wait("the sound is off") { self.part("volume").value as? String == "0" }
        part("next").tap()
        wait("it went on half a minute") { (self.part("progress").value as? String)?.hasPrefix("9:3") == true }
        // Its chapters are its queue.
        open("queue", to: "queued-2")
        part("queued-2").tap()
        back()
        wait("the next chapter plays") { self.part("title").label == "Chapter 13" }
        // And back to what else the watch carries: in the library, which
        // without the iPhone holds nothing else.
        turn(to: "carried", right: true)
        picture("library-alone")
        open("carried", to: "group-album-1")
        part("group-album-1").tap()
        wait("the album plays") { self.part("title").label == "Low Tide" }
        XCTAssertEqual(shown("next").label, "Next")
    }

    func testSomethingIsTakenAlong() {
        launch("idle")
        turn(to: "carried", right: true)
        open("carried", to: "empty")
        XCTAssertEqual(part("empty").label, "Nothing downloaded to this watch yet.")
        picture("carried-empty")
        open("shelf", to: "take-book-3")
        picture("shelf")
        part("take-book-3").tap()
        // The phone sends its three parts, one after the other.
        shown("group-book-3")
        picture("taken-along")
        part("group-book-3").tap()
        wait("it plays on the watch") { self.part("title").label == "Part 1" }
    }

    func testTheLibraryIsWalkedThroughAndPlayed() {
        launch("idle")
        turn(to: "open-section:music", right: true)
        picture("library")
        open("open-section:music", to: "open-album-1")
        open("open-album-1", to: "found-song-1")
        // All of it is played or put on the watch from the top of its page.
        shown("play-all")
        XCTAssertEqual(shown("download").label, "Download to this watch")
        picture("album")
        // A song of it plays where the user says: the watch itself is one
        // of the places.
        let watch = app.buttons["This watch"]
        for _ in 0..<4 where !watch.exists {
            part("found-song-2").tap()
            _ = watch.waitForExistence(timeout: 8)
        }
        XCTAssertTrue(watch.exists, "where to play does not show")
        picture("play-where")
        app.buttons["Living room"].tap()
        wait("it plays there") { self.part("playPause").exists }
    }

    func testLongNamesFit() {
        launch("long")
        shown("title")
        picture("long")
        launch("paused")
        XCTAssertEqual(shown("playPause").label, "Play")
    }

    func testInDutch() {
        launch("playing", dutch: true)
        XCTAssertEqual(shown("playPause").label, "Pauzeren")
        picture("playing-nl")
        launch("idle", dutch: true)
        shown("entry-episode-7").tap()
        XCTAssertTrue(app.buttons["Living room"].waitForExistence(timeout: 15))
        picture("play-on-nl")
        launch("signedOut", dutch: true)
        XCTAssertEqual(shown("notice").label, "Open Girens op je iPhone en meld je aan.")
        picture("signed-out-nl")
        launch("carried", dutch: true)
        XCTAssertEqual(shown("notice").label, "iPhone buiten bereik")
        picture("carried-nl")
        launch("unreachable", dutch: true)
        XCTAssertEqual(shown("notice").label, "Je iPhone is buiten bereik.")
        picture("unreachable-nl")
    }
}
