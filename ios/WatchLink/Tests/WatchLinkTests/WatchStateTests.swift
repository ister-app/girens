import Foundation
import Testing
@testable import WatchLink

private func state(_ fixture: Fixture, at now: Double = 100) -> WatchState {
    var state = WatchState()
    if let snapshot = fixture.snapshot {
        state.received(snapshot, at: now)
    } else {
        state.lost()
    }
    return state
}

@Suite struct WatchStateTests {
    @Test func beforeAnythingIsHeardItWaits() {
        let state = WatchState()
        #expect(state.notice(at: 0) == .waiting)
        #expect(state.current(at: 0) == nil)
        #expect(state.sessions(at: 0).isEmpty)
        #expect(!state.stale)
    }

    @Test func everyFixtureShowsWhatItShould() {
        let shown: [Fixture: Notice?] = [
            .playing: nil, .paused: nil, .elsewhere: nil, .two: nil, .long: nil,
            .idle: .nothingPlays, .alone: .nothingPlays, .signedOut: .signedOut, .starting: .waiting,
            .unreachable: .unreachable, .carried: .unreachable,
        ]
        for fixture in Fixture.allCases {
            #expect(state(fixture).notice(at: 100) == shown[fixture]!, "\(fixture)")
        }
    }

    @Test func whatPlaysOnThePhoneShowsBeforeWhatPlaysElsewhere() {
        let state = state(.two)
        #expect(state.current(at: 100)?.id == "here")
        // The one of the phone first, and not what someone else plays and
        // the user may not control.
        #expect(state.choices(at: 100).map(\.id) == ["here", "queue-tv"])
    }

    @Test func whatPlaysElsewhereShowsBeforeAPhoneThatIsPaused() {
        var snapshot = Fixture.two.snapshot!
        snapshot.sessions[2].paused = true
        var state = WatchState()
        state.received(snapshot, at: 100)
        #expect(state.current(at: 100)?.id == "queue-tv")
        // Both paused: the phone again.
        snapshot.sessions[1].paused = true
        state.received(snapshot, at: 101)
        #expect(state.current(at: 101)?.id == "here")
    }

    @Test func someoneElsesSessionShowsOnlyWhenItMayBeControlled() {
        var snapshot = Fixture.two.snapshot!
        snapshot.sessions.removeAll { $0.id != "queue-guest" }
        var state = WatchState()
        state.received(snapshot, at: 100)
        #expect(state.current(at: 100) == nil)
        #expect(state.notice(at: 100) == .nothingPlays)
        snapshot.sessions[0].controllable = true
        state.received(snapshot, at: 101)
        #expect(state.current(at: 101)?.id == "queue-guest")
    }

    @Test func whatWasChosenStaysUntilItStops() {
        var state = state(.two)
        state.choose("queue-tv")
        #expect(state.current(at: 100)?.id == "queue-tv")
        state.received(Fixture.two.snapshot!, at: 105)
        #expect(state.current(at: 105)?.id == "queue-tv")
        // The television stopped.
        state.received(Fixture.playing.snapshot!, at: 110)
        #expect(state.chosen == nil)
        #expect(state.current(at: 110)?.id == "here")
        // And does not come back as chosen when it plays again.
        state.received(Fixture.two.snapshot!, at: 115)
        #expect(state.current(at: 115)?.id == "here")
        state.choose("queue-tv")
        state.choose(nil)
        #expect(state.current(at: 115)?.id == "here")
    }

    @Test func whatPlaysGoesOnBetweenTwoWordsOfThePhone() {
        let state = state(.playing)
        #expect(state.current(at: 100)?.positionMs == 62_000)
        #expect(state.current(at: 103.5)?.positionMs == 65_500)
        // Not past its end, and not back when the clock is set back.
        #expect(state.current(at: 100_000)?.positionMs == 245_000)
        #expect(state.current(at: 50)?.positionMs == 62_000)
    }

    @Test func whatIsPausedOrLoadingStandsStill() {
        #expect(state(.paused).current(at: 160)?.positionMs == 62_000)
        var snapshot = Fixture.playing.snapshot!
        snapshot.sessions[0].loading = true
        var state = WatchState()
        state.received(snapshot, at: 100)
        #expect(state.current(at: 160)?.positionMs == 62_000)
    }

    @Test func aSessionWithoutALengthHasNoProgress() {
        var session = Fixture.song
        #expect(session.progress! > 0.25 && session.progress! < 0.26)
        #expect(session.remaining == "-3:03")
        session.durationMs = nil
        #expect(session.progress == nil)
        #expect(session.remaining == nil)
        session.durationMs = 0
        #expect(session.progress == nil)
        session.durationMs = 1000
        #expect(session.progress == 1)
        #expect(session.remaining == "-0:00")
    }

    @Test func pauseShowsAtOnceAndAnOldAnswerDoesNotUndoIt() {
        var state = state(.playing)
        state.sent(.pause, session: "here", at: 102)
        #expect(state.current(at: 102)?.paused == true)
        #expect(state.current(at: 103)?.positionMs == 64_000)
        // An answer that was on its way: still playing, it says.
        state.received(Fixture.playing.snapshot!, at: 102.5)
        #expect(state.current(at: 103)?.paused == true)
        // Later the phone is believed again.
        state.received(Fixture.paused.snapshot!, at: 104.5)
        #expect(state.current(at: 105)?.paused == true)
        state.received(Fixture.playing.snapshot!, at: 110)
        #expect(state.current(at: 110)?.paused == false)
    }

    @Test func whatThePhoneDoesNotDoShowsAgainAsItIs() {
        var state = state(.playing)
        state.sent(.pause, session: "here", at: 102)
        // Nothing new is told: after a while what was told last counts.
        #expect(state.current(at: 102 + settleSeconds + 0.1)?.paused == false)
    }

    @Test func playShowsAtOnceFromWhereItStands() {
        var state = state(.paused)
        state.sent(.play, session: "here", at: 130)
        #expect(state.current(at: 130)?.paused == false)
        #expect(state.current(at: 131)?.positionMs == 63_000)
    }

    @Test func seekingShowsAtOnceAndStaysWithinTheItem() {
        var state = state(.playing)
        state.sent(.seekBy, session: "here", value: 30, at: 100)
        #expect(state.current(at: 100)?.positionMs == 92_000)
        // It waits there until the player tells that it arrived.
        #expect(state.current(at: 101)?.positionMs == 92_000)
        state.sent(.seekBy, session: "here", value: -600, at: 101)
        #expect(state.current(at: 101)?.positionMs == 0)
        state.sent(.seekTo, session: "here", value: 999_000_000, at: 101)
        #expect(state.current(at: 101)?.positionMs == 245_000)
        state.sent(.seekTo, session: "here", value: 10_000, at: 101)
        #expect(state.current(at: 101.5)?.positionMs == 10_000)
    }

    @Test func thePlaceAskedForShowsUntilThePlayerIsThere() {
        var state = state(.playing)
        var told = Fixture.playing.snapshot!
        let before = told.sessions[0].positionMs
        state.sent(.seekTo, session: "here", value: 200_000, at: 100)
        // The player is still fetching: it tells where it was, for seconds.
        state.received(told, at: 101)
        #expect(state.current(at: 101)?.positionMs == 200_000)
        state.received(told, at: 100 + settleSeconds + 4)
        #expect(state.current(at: 100 + settleSeconds + 4)?.positionMs == 200_000)
        // It arrived: from there it plays on, by what it tells.
        told.sessions[0].positionMs = 200_300
        state.received(told, at: 107)
        #expect(state.current(at: 107)?.positionMs == 200_300)
        #expect(state.current(at: 109)?.positionMs == 202_300)
        // What it tells after that is believed, wherever it is.
        told.sessions[0].positionMs = before
        state.received(told, at: 110)
        #expect(state.current(at: 110)?.positionMs == before)
    }

    @Test func aPlayerThatNeverGetsThereShowsAgainAsItIs() {
        var state = state(.playing)
        let told = Fixture.playing.snapshot!
        state.sent(.seekTo, session: "here", value: 200_000, at: 100)
        state.received(told, at: 101)
        #expect(state.current(at: 100 + seekSeconds - 1)?.positionMs == 200_000)
        let after = 100 + seekSeconds + 1
        #expect(state.current(at: after)?.positionMs == told.sessions[0].positionMs + Int64((after - 101) * 1000))
    }

    @Test func whatTheWatchPlaysItselfGoesToThePlaceAskedForAtOnce() {
        var state = WatchState()
        var own = Session(id: WatchState.ownSession, title: "Song", positionMs: 5000, durationMs: 300_000)
        state.plays(own, at: 100)
        state.sent(.seekTo, session: WatchState.ownSession, value: 120_000, at: 101)
        #expect(state.current(at: 101)?.positionMs == 120_000)
        // Its player is read every second, and is not there yet.
        own.positionMs = 6000
        state.plays(own, at: 102)
        #expect(state.current(at: 104)?.positionMs == 120_000)
        own.positionMs = 120_100
        state.plays(own, at: 105)
        #expect(state.current(at: 106)?.positionMs == 121_100)
        // Nothing plays any more: nothing is waited for either.
        state.sent(.seekBy, session: WatchState.ownSession, value: 30, at: 106)
        state.plays(nil, at: 107)
        state.plays(own, at: 108)
        #expect(state.current(at: 108)?.positionMs == 120_100)
    }

    @Test func volumeShowsAtOnceOnlyWhereTheWatchSetsIt() {
        var state = state(.two)
        state.sent(.volume, session: "queue-tv", value: 140, at: 100)
        #expect(state.sessions(at: 100).first { $0.id == "queue-tv" }?.volume == 100)
        state.sent(.volume, session: "queue-tv", value: 25, at: 100.5)
        #expect(state.sessions(at: 101).first { $0.id == "queue-tv" }?.volume == 25)
        // Setting the volume does not move the film.
        #expect(state.sessions(at: 101).first { $0.id == "queue-tv" }?.positionMs == 1_801_000)
        // The phone has buttons for it.
        state.sent(.volume, session: "here", value: 25, at: 101)
        #expect(state.current(at: 101)?.volume == nil)
    }

    @Test func nextIsLeftToThePhone() {
        var state = state(.playing)
        let before = state
        state.sent(.next, session: "here", at: 101)
        #expect(state == before)
        state.sent(.pause, session: "gone", at: 101)
        #expect(state == before)
    }

    @Test func whatWasAskedOfASessionThatStoppedIsForgotten() {
        var state = state(.two)
        state.sent(.pause, session: "queue-tv", at: 100)
        state.received(Fixture.playing.snapshot!, at: 100.5)
        state.received(Fixture.two.snapshot!, at: 101)
        #expect(state.sessions(at: 101).first { $0.id == "queue-tv" }?.paused == false)
    }

    @Test func aPhoneThatIsLostKeepsShowingWhatItToldLast() {
        var state = state(.playing)
        state.lost()
        #expect(state.link == .unreachable)
        #expect(state.stale)
        // The player still shows, marked as old.
        #expect(state.notice(at: 105) == nil)
        #expect(state.current(at: 105)?.id == "here")
        state.found()
        #expect(state.link == .connected)
        #expect(!state.stale)
    }

    @Test func aPhoneThatIsLostWithNothingPlayingSaysSo() {
        var state = state(.idle)
        state.lost()
        #expect(state.notice(at: 100) == .unreachable)
        state.received(Fixture.idle.snapshot!, at: 101)
        #expect(state.notice(at: 101) == .nothingPlays)

        var never = WatchState()
        never.lost()
        #expect(never.notice(at: 0) == .unreachable)
        never.found()
        #expect(never.notice(at: 0) == .waiting)
    }

    @Test func aPhoneWithoutTheAppSaysSoUntilItAnswers() {
        var state = WatchState()
        state.companionMissing()
        #expect(state.notice(at: 0) == .notInstalled)
        state.lost()
        #expect(state.notice(at: 0) == .notInstalled)
        state.received(Fixture.playing.snapshot!, at: 1)
        #expect(state.notice(at: 1) == nil)
    }

    @Test func anAppThatIsTooOldSaysToUpdateUntilItIsUnderstood() {
        var state = state(.playing)
        state.received(Reply(refusal: .update), at: 101)
        #expect(state.notice(at: 101) == .update)
        state.received(Reply(snapshot: Fixture.playing.snapshot), at: 102)
        #expect(state.notice(at: 102) == nil)
        // An older phone refuses a question it does not know.
        state.received(Reply(snapshot: Fixture.playing.snapshot, refusal: .unknown), at: 103)
        #expect(state.notice(at: 103) == .update)
        // A stage of a newer phone.
        var newer = WatchState()
        newer.received(Snapshot(stage: .other), at: 0)
        #expect(newer.notice(at: 0) == .update)
    }

    @Test func aMessageShowsForAWhile() {
        var state = state(.playing)
        state.received(Reply(snapshot: Fixture.playing.snapshot, refusal: .failed, message: "Could not play."), at: 101)
        #expect(state.message == "Could not play.")
        #expect(state.notice(at: 101) == nil)
        state.clearMessage(at: 103, after: 4)
        #expect(state.message != nil)
        state.clearMessage(at: 105, after: 4)
        #expect(state.message == nil)
        state.received(Reply(message: ""), at: 106)
        #expect(state.message == nil)
        state.say("No answer.", at: 107)
        #expect(state.message == "No answer.")
        state.clearMessage(at: 107)
        #expect(state.message == nil)
    }

    @Test func anAnswerWithoutHowThingsStandStillCountsAsAnAnswer() {
        var state = state(.playing)
        state.lost()
        state.received(Reply(deck: []), at: 101)
        #expect(state.link == .connected)
    }

    @Test func onlyPlayersThatAreOnCanBeChosen() {
        #expect(state(.playing).devices.map(\.name) == ["Living room", "iPad"])
        #expect(state(.alone).devices.isEmpty)
        #expect(WatchState().devices.isEmpty)
    }

    @Test func aWatchThatIsAPlayerItselfIsNotShownTwice() {
        var watch = Fixture.film
        watch.id = "queue-watch"
        watch.device = "Apple Watch"
        watch.deviceId = "0A1B-watch"
        let snapshot = Snapshot(
            stage: .ready, server: "Home", sessions: [watch, Fixture.song],
            devices: Fixture.devices + [Device(id: "0a1b-WATCH", name: "Apple Watch", platform: "Linux")]
        )
        var state = WatchState()
        state.received(snapshot, at: 100)
        // A watch that does not know its name to the server shows all.
        #expect(state.devices.map(\.name) == ["Living room", "iPad", "Apple Watch"])
        #expect(state.sessions(at: 100).map(\.id) == ["queue-watch", "here"])

        state.ownDevice = "0a1b-watch"
        state.received(snapshot, at: 100)
        #expect(state.devices.map(\.name) == ["Living room", "iPad"])
        #expect(state.sessions(at: 100).map(\.id) == ["here"])
    }

    @Test func timesAreWrittenAsAPlayerShowsThem() {
        #expect(clock(0) == "0:00")
        #expect(clock(59_999) == "0:59")
        #expect(clock(187_000) == "3:07")
        #expect(clock(3_765_000) == "1:02:45")
        #expect(clock(-5) == "0:00")
    }
}

@Suite struct FixtureTests {
    /// The phone of a fixture, asked as the watch asks.
    private func ask(_ request: Request, _ fixture: Fixture, _ snapshot: inout Snapshot?) -> Reply? {
        fixture.answer(Wire.request(Wire.encode(request))!, snapshot: &snapshot)
    }

    @Test func aMadeUpPhoneDoesWhatIsAsked() {
        var snapshot = Fixture.playing.snapshot
        #expect(ask(.state, .playing, &snapshot)?.snapshot == Fixture.playing.snapshot)
        #expect(ask(.control(.pause, session: "here"), .playing, &snapshot)?.snapshot?.sessions[0].paused == true)
        #expect(snapshot?.sessions[0].paused == true)
        #expect(ask(.control(.next, session: "here"), .playing, &snapshot)?.snapshot?.sessions[0].title == "Harbour Lights")
        #expect(ask(.queue(session: "here"), .playing, &snapshot)?.queue?.playing == 2)
        #expect(ask(.skipTo(session: "here", index: 0), .playing, &snapshot)?.snapshot?.sessions[0].title == "Low Tide")
        #expect(ask(.skipTo(session: "here", index: 99), .playing, &snapshot)?.refusal == .failed)
        #expect(ask(.control(.pause, session: "gone"), .playing, &snapshot)?.refusal == .failed)
        #expect(ask(.deck, .playing, &snapshot)?.deck?.count == 3)
    }

    @Test func playingStartsASessionWhereItWasAsked() {
        var snapshot = Fixture.idle.snapshot
        let here = ask(.play(item: "book-3"), .idle, &snapshot)
        #expect(here?.snapshot?.sessions.map(\.id) == ["here"])
        #expect(here?.snapshot?.sessions[0].here == true)
        let there = ask(.play(item: "movie-1", device: "device-tv"), .idle, &snapshot)
        #expect(there?.snapshot?.sessions.last?.device == "Living room")
        #expect(there?.snapshot?.sessions.count == 2)
        #expect(ask(.play(item: "nothing"), .idle, &snapshot)?.refusal == .failed)
    }

    @Test func aPhoneThatIsAwayAnswersNothingAndAnUnknownQuestionIsRefused() {
        var none = Fixture.unreachable.snapshot
        #expect(ask(.state, .unreachable, &none) == nil)
        var snapshot = Fixture.playing.snapshot
        #expect(ask(Request(what: "lyrics"), .playing, &snapshot)?.refusal == .unknown)
        var newer = Request.state
        newer.version = linkVersion + 1
        #expect(ask(newer, .playing, &snapshot)?.refusal == .unknown)
    }

    @Test func theWatchFollowsAMadeUpPhoneThroughAnEvening() {
        var snapshot = Fixture.idle.snapshot
        var state = WatchState()
        state.received(ask(.state, .idle, &snapshot)!, at: 0)
        #expect(state.notice(at: 0) == .nothingPlays)
        state.received(ask(.play(item: "movie-1", device: "device-tv"), .idle, &snapshot)!, at: 1)
        #expect(state.notice(at: 1) == nil)
        let film = state.current(at: 1)!
        #expect(film.device == "Living room")
        state.sent(.pause, session: film.id, at: 5)
        state.received(ask(.control(.pause, session: film.id), .idle, &snapshot)!, at: 5.2)
        #expect(state.current(at: 60)?.paused == true)
        #expect(state.current(at: 60)?.positionMs == 0)
    }
}
