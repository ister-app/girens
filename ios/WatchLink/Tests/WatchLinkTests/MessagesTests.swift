import Foundation
import Testing
@testable import WatchLink

@Suite struct MessagesTests {
    @Test func everyRequestComesBackAsItWasAsked() {
        let asked: [(Request, Ask)] = [
            (.state, .state),
            (.control(.pause, session: "here"), .control(.pause, session: "here", value: nil)),
            (.control(.seekBy, session: "q", value: -15), .control(.seekBy, session: "q", value: -15)),
            (.control(.volume, session: "q", value: 30), .control(.volume, session: "q", value: 30)),
            (.queue(session: "q"), .queue(session: "q")),
            (.skipTo(session: "q", index: 3), .skipTo(session: "q", index: 3)),
            (.deck, .deck),
            (.play(item: "movie-1"), .play(item: "movie-1", device: nil)),
            (.play(item: "movie-1", device: "tv"), .play(item: "movie-1", device: "tv")),
            (.cover(item: "movie-1", picture: "cover", pixels: 180), .cover(item: "movie-1", picture: "cover", pixels: 180)),
        ]
        for (request, ask) in asked {
            let read = Wire.request(Wire.encode(request))
            #expect(read == request)
            #expect(read?.ask == ask)
            #expect(read?.version == linkVersion)
        }
    }

    @Test func aRequestThatMissesWhatItNeedsIsNotOne() {
        var request = Request(what: "control")
        request.session = "here"
        #expect(request.ask == nil)
        request.control = "volume"
        #expect(request.ask == nil)
        request.control = "dance"
        #expect(request.ask == nil)
        #expect(Request(what: "queue").ask == nil)
        #expect(Request(what: "play").ask == nil)
        #expect(Request(what: "somethingNew").ask == nil)
        var skip = Request.skipTo(session: "q", index: 0)
        skip.value = -1
        #expect(skip.ask == nil)
    }

    @Test func aPictureIsAskedNoLargerThanAWatchShows() {
        #expect(Request.cover(item: "a", picture: "cover", pixels: 5000).ask == .cover(item: "a", picture: "cover", pixels: 600))
        #expect(Request.cover(item: "a", picture: "cover", pixels: 0).ask == .cover(item: "a", picture: "cover", pixels: 40))
    }

    @Test func whatIsNotARequestIsRead() {
        #expect(Wire.request(Data()) == nil)
        #expect(Wire.request(Data("not json".utf8)) == nil)
        // A newer watch asks with fields this phone does not know.
        let newer = Data(#"{"version":7,"what":"lyrics","session":"here","colour":"blue"}"#.utf8)
        let read = Wire.request(newer)
        #expect(read?.what == "lyrics")
        #expect(read?.version == 7)
        #expect(read?.ask == nil)
    }

    @Test func everyFixtureComesBackAsItWasTold() {
        for fixture in Fixture.allCases {
            let reply = Reply(snapshot: fixture.snapshot, queue: fixture.queue, deck: fixture.deck)
            #expect(Wire.reply(Wire.encode(reply)) == reply)
        }
    }

    @Test func aNewerPhoneWithMoreToTellIsStillRead() {
        let newer = Data("""
        {"version":2,"mood":"fine","snapshot":{"stage":"ready","server":"Home","weather":"rain",
         "sessions":[{"id":"here","title":"Song","here":true,"mine":true,"paused":false,"loading":false,
                      "positionMs":1000,"controllable":true,"hasNext":true,"hasPrevious":false,
                      "hasQueue":true,"video":false,"lyrics":"la la"}],
         "devices":[{"id":"d","name":"Pad","platform":"iPadOS","online":true,"battery":80}]}}
        """.utf8)
        let reply = Wire.reply(newer)
        #expect(reply.refusal == nil)
        #expect(reply.snapshot?.sessions.first?.title == "Song")
        #expect(reply.snapshot?.sessions.first?.durationMs == nil)
        #expect(reply.snapshot?.devices.first?.name == "Pad")
    }

    @Test func aStageThisWatchDoesNotKnowIsAnotherOne() {
        let newer = Data(#"{"version":2,"snapshot":{"stage":"sleeping","sessions":[],"devices":[]}}"#.utf8)
        #expect(Wire.reply(newer).snapshot?.stage == .other)
        let refusal = Data(#"{"version":1,"refusal":"tired"}"#.utf8)
        #expect(Wire.reply(refusal).refusal == .other)
    }

    @Test func whatANewerPhoneWritesThatCannotBeReadSaysToUpdate() {
        // A session without the fields this watch needs.
        let newer = Data(#"{"version":2,"snapshot":{"stage":"ready","sessions":[{"id":"here"}],"devices":[]}}"#.utf8)
        #expect(Wire.reply(newer).refusal == .update)
        // Only things this watch has no field for.
        #expect(Wire.reply(Data(#"{"version":2,"lyrics":"la"}"#.utf8)).refusal == .update)
        // The same from a phone of this version is just broken.
        let same = Data(#"{"version":1,"snapshot":{"stage":"ready","sessions":[{"id":"here"}],"devices":[]}}"#.utf8)
        #expect(Wire.reply(same).refusal == .failed)
        #expect(Wire.reply(Data()).refusal == .failed)
        #expect(Wire.reply(Data("garbage".utf8)).refusal == .failed)
    }

    @Test func aReplyThatIsTooLargeLosesItsPictureAndNotTheRest() {
        var bytes = [UInt8](repeating: 0, count: 80_000)
        for index in bytes.indices { bytes[index] = UInt8(truncatingIfNeeded: index &* 31) }
        let reply = Reply(snapshot: Fixture.playing.snapshot, image: Data(bytes))
        let sent = Wire.encode(reply)
        #expect(sent.count <= messageLimit)
        let read = Wire.reply(sent)
        #expect(read.image == nil)
        #expect(read.snapshot == Fixture.playing.snapshot)

        let small = Reply(image: Data(bytes.prefix(20_000)))
        #expect(Wire.reply(Wire.encode(small)).image?.count == 20_000)
    }

    @Test func aReplyThatCannotBeMadeSmallerSaysItFailed() {
        let entries = (0..<3000).map { Entry(id: "track-\($0)", title: "A track with a name \($0)") }
        let sent = Wire.encode(Reply(queue: QueueList(entries: entries)))
        #expect(sent.count <= messageLimit)
        #expect(Wire.reply(sent).refusal == .failed)
    }

    @Test func aLongQueueIsToldInPartAroundWhatPlays() {
        let entries = (0..<500).map { Entry(id: "track-\($0)", title: "Track \($0)") }
        let short = QueueList.part(of: Array(entries.prefix(80)), playing: 79)
        #expect(short.entries.count == 80 && short.offset == nil && short.place(of: 79) == 79)

        let middle = QueueList.part(of: entries, playing: 250)
        #expect(middle.entries.count == 80)
        #expect(middle.entries[middle.playing!].id == "track-250")
        #expect(middle.place(of: 0) == 210)
        #expect(Wire.encode(Reply(snapshot: Fixture.two.snapshot, queue: middle)).count < messageLimit / 2)

        let start = QueueList.part(of: entries, playing: 3)
        #expect(start.offset == 0 && start.playing == 3)
        let end = QueueList.part(of: entries, playing: 499)
        #expect(end.entries.last?.id == "track-499" && end.entries[end.playing!].id == "track-499")
        let none = QueueList.part(of: entries, playing: nil)
        #expect(none.offset == 0 && none.playing == nil)
        let beyond = QueueList.part(of: entries, playing: 9000)
        #expect(beyond.entries.last?.id == "track-499")
    }
}
