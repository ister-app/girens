import Foundation
import Testing
@testable import WatchLink

/// A frame of AAC as a stream carries it: seven bytes that say what it is
/// (48 kHz, two channels), then `size` bytes of `fill`.
private func aac(_ size: Int, fill: UInt8) -> [UInt8] {
    let length = size + 7
    return [
        0xFF, 0xF1, 0x4C, UInt8(0x80 | (length >> 11)), UInt8(length >> 3 & 0xFF), UInt8((length & 0x07) << 5 | 0x1F), 0xFC,
    ] + [UInt8](repeating: fill, count: size)
}

/// Bytes as the packets of a transport stream: a table that names the
/// programme, one that names its sound, and the sound, stamped with `time`.
private func stream(_ sound: [UInt8], time: Int64, kind: UInt8 = 0x0F) -> [UInt8] {
    func packet(pid: Int, starts: Bool, _ payload: [UInt8]) -> [UInt8] {
        var bytes: [UInt8] = [0x47, UInt8((starts ? 0x40 : 0) | pid >> 8), UInt8(pid & 0xFF)]
        let room = 184
        if payload.count < room {
            // What is left over is filled up before the payload.
            let stuffing = room - payload.count
            bytes.append(0x30)
            bytes.append(UInt8(stuffing - 1))
            if stuffing > 1 {
                bytes.append(0x00)
                bytes.append(contentsOf: [UInt8](repeating: 0xFF, count: stuffing - 2))
            }
        } else {
            bytes.append(0x10)
        }
        return bytes + payload
    }
    let pat: [UInt8] = [0, 0x00, 0xB0, 13, 0, 1, 0xC1, 0, 0, 0, 1, 0xF0, 0x00, 0, 0, 0, 0]
    let pmt: [UInt8] = [0, 0x02, 0xB0, 18, 0, 1, 0xC1, 0, 0, 0xE1, 0x00, 0xF0, 0, kind, 0xE1, 0x00, 0xF0, 0, 0, 0, 0, 0]
    let stamp: [UInt8] = [
        UInt8(0x21 | (time >> 29 & 0x0E)), UInt8(time >> 22 & 0xFF), UInt8(0x01 | (time >> 14 & 0xFE)),
        UInt8(time >> 7 & 0xFF), UInt8(0x01 | (time << 1 & 0xFE)),
    ]
    var pes: [UInt8] = [0, 0, 1, 0xC0, 0, 0, 0x80, 0x80, 5] + stamp + sound
    var out = packet(pid: 0, starts: true, pat) + packet(pid: 0x1000, starts: true, pmt)
    var first = true
    while !pes.isEmpty {
        let take = min(184, pes.count)
        out += packet(pid: 0x100, starts: first, Array(pes[..<take]))
        pes.removeFirst(take)
        first = false
    }
    return out
}

/// The parts of an MPEG-4 file by name, those inside the ones that hold
/// others too.
private func boxes(_ data: [UInt8], into found: inout [String: [UInt8]]) {
    var at = 0
    while at + 8 <= data.count {
        let size = Int(data[at]) << 24 | Int(data[at + 1]) << 16 | Int(data[at + 2]) << 8 | Int(data[at + 3])
        let name = String(decoding: data[(at + 4)..<(at + 8)], as: UTF8.self)
        guard size >= 8, at + size <= data.count else { return }
        let content = Array(data[(at + 8)..<(at + size)])
        found[name] = content
        if ["moov", "trak", "mdia", "minf", "stbl"].contains(name) {
            boxes(content, into: &found)
        }
        at += size
    }
}

private func number(_ bytes: [UInt8], at: Int) -> Int {
    Int(bytes[at]) << 24 | Int(bytes[at + 1]) << 16 | Int(bytes[at + 2]) << 8 | Int(bytes[at + 3])
}

private func folder() -> URL {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent("carry-\(UUID().uuidString)")
    try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    return folder
}

@Suite struct AudioCopyTests {
    @Test func theSoundOfACopyIsNamedByItsLists() {
        let master = """
        #EXTM3U
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",NAME="Commentary",URI="other.m3u8"
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",NAME="Stereo",DEFAULT=YES,URI="sound.m3u8"
        #EXT-X-STREAM-INF:BANDWIDTH=1000,AUDIO="a"
        video.m3u8
        """
        let list = "#EXTM3U\n#EXTINF:2.0,\none.ts\n#EXTINF:2.0,\ntwo.ts\n#EXT-X-ENDLIST\n"
        #expect(AudioCopy.parts(master: master) { $0 == "sound.m3u8" ? list : nil } == ["one.ts", "two.ts"])
        // Sound only: the one stream there is.
        let plain = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1000\nsound.m3u8\n"
        #expect(AudioCopy.parts(master: plain) { $0 == "sound.m3u8" ? list : nil } == ["one.ts", "two.ts"])
        // A list of pieces by itself.
        #expect(AudioCopy.parts(master: list) { _ in nil } == ["one.ts", "two.ts"])
    }

    @Test func thePiecesOfAStreamBecomeOneFileAPlayerReads() throws {
        let folder = folder()
        defer { try? FileManager.default.removeItem(at: folder) }
        // A hundred frames in two pieces, cut in the middle of a frame.
        var sound: [UInt8] = []
        var sizes: [Int] = []
        for index in 0..<100 {
            let size = 100 + index % 7
            sizes.append(size)
            sound += aac(size, fill: UInt8(index))
        }
        let cut = 5_000
        let ticks = Int64(1024 * 90_000 / 48_000)
        let one = folder.appendingPathComponent("one.ts"), two = folder.appendingPathComponent("two.ts")
        try Data(stream(Array(sound[..<cut]), time: 10_000)).write(to: one)
        try Data(stream(Array(sound[cut...]), time: 10_000 + 47 * ticks)).write(to: two)

        let made = try AudioCopy.write(parts: [one, two], to: folder.appendingPathComponent("out"))
        #expect(made.file.lastPathComponent == "out.m4a")
        #expect(made.written.kind == .m4a)
        #expect(made.written.durationMs == 100 * 1024 * 1000 / 48_000)

        let file = [UInt8](try Data(contentsOf: made.file))
        #expect(Int64(file.count) == made.written.bytes)
        var found: [String: [UInt8]] = [:]
        boxes(file, into: &found)
        let stsz = try #require(found["stsz"])
        #expect(number(stsz, at: 8) == 100)
        #expect((0..<100).map { number(stsz, at: 12 + $0 * 4) } == sizes)
        // The frames are where the file says they are, without what wrapped them.
        let stco = try #require(found["stco"])
        #expect(number(stco, at: 4) == 3)
        let first = number(stco, at: 8)
        #expect(Array(file[first..<first + 100]) == [UInt8](repeating: 0, count: 100))
        let third = number(stco, at: 16)
        #expect(file[third] == 88)
        #expect(first + sizes.reduce(0, +) == file.count)
        // 48 kHz, in the time of the sound itself.
        #expect(number(try #require(found["mdhd"]), at: 12) == 48_000)
        #expect(number(try #require(found["mdhd"]), at: 16) == 100 * 1024)
    }

    @Test func whatAPieceSaysAgainIsWrittenOnce() throws {
        let folder = folder()
        defer { try? FileManager.default.removeItem(at: folder) }
        let ticks = Int64(1024 * 90_000 / 48_000)
        // Ten frames, then a piece that starts three frames back.
        let one = (0..<10).flatMap { aac(50, fill: UInt8($0)) }
        let two = (7..<15).flatMap { aac(50, fill: UInt8($0)) }
        let first = folder.appendingPathComponent("one.ts"), second = folder.appendingPathComponent("two.ts")
        try Data(stream(one, time: 90_000)).write(to: first)
        try Data(stream(two, time: 90_000 + 7 * ticks)).write(to: second)
        let made = try AudioCopy.write(parts: [first, second], to: folder.appendingPathComponent("out"))
        #expect(made.written.durationMs == 15 * 1024 * 1000 / 48_000)
    }

    @Test func mp3StaysWhatItIs() throws {
        let folder = folder()
        defer { try? FileManager.default.removeItem(at: folder) }
        // 128 kbit/s at 44.1 kHz: 417 bytes a frame.
        let frame: [UInt8] = [0xFF, 0xFB, 0x90, 0x00] + [UInt8](repeating: 7, count: 413)
        let sound = (0..<20).flatMap { _ in frame }
        let part = folder.appendingPathComponent("one.ts")
        try Data(stream(sound, time: 0, kind: 0x03)).write(to: part)
        let made = try AudioCopy.write(parts: [part], to: folder.appendingPathComponent("out"))
        #expect(made.written.kind == .mp3)
        #expect([UInt8](try Data(contentsOf: made.file)) == sound)
        #expect(made.written.durationMs == 20 * 1152 * 1000 / 44_100)
    }

    @Test func aFileIsKnownByHowItBegins() {
        func start(_ text: String, at: Int = 0) -> [UInt8] {
            var bytes = [UInt8](repeating: 0, count: 12)
            bytes.replaceSubrange(at..<at + text.utf8.count, with: Array(text.utf8))
            return bytes
        }
        #expect(AudioCopy.ending(ofFileStarting: start("ftypM4A ", at: 4)) == "m4a")
        #expect(AudioCopy.ending(ofFileStarting: start("ID3")) == "mp3")
        #expect(AudioCopy.ending(ofFileStarting: [0xFF, 0xFB] + [UInt8](repeating: 0, count: 10)) == "mp3")
        #expect(AudioCopy.ending(ofFileStarting: start("fLaC")) == "flac")
        var wave = start("RIFF")
        wave.replaceSubrange(8..<12, with: Array("WAVE".utf8))
        #expect(AudioCopy.ending(ofFileStarting: wave) == "wav")
        // A film in a box a watch does not open, and too little to tell.
        #expect(AudioCopy.ending(ofFileStarting: [0x1A, 0x45, 0xDF, 0xA3] + [UInt8](repeating: 0, count: 8)) == nil)
        #expect(AudioCopy.ending(ofFileStarting: [0xFF]) == nil)
    }

    @Test func piecesWithoutSoundAreRefused() throws {
        let folder = folder()
        defer { try? FileManager.default.removeItem(at: folder) }
        let part = folder.appendingPathComponent("one.ts")
        try Data([UInt8](repeating: 0, count: 4000)).write(to: part)
        #expect(throws: AudioCopy.Failure.noSound) {
            _ = try AudioCopy.write(parts: [part], to: folder.appendingPathComponent("out"))
        }
        #expect(!FileManager.default.fileExists(atPath: folder.appendingPathComponent("out.frames").path))
    }
}

@Suite struct LuggageTests {
    @Test func piecesAreKeptInGroupsInTheirOrder() {
        let luggage = Fixture.carried.luggage
        #expect(luggage.groups.map(\.id) == ["book-3", "album-1"])
        let book = luggage.groups[0]
        #expect(book.title == "A Year of Tides")
        #expect(book.subtitle == "Ines Varga")
        #expect(book.pieces.map(\.id) == ["chapter-1", "chapter-2", "chapter-3"])
        // The chapter the user was in, and how far that is in the book.
        #expect(book.next?.id == "chapter-2")
        #expect(abs((book.progress ?? 0) - Double(31 * 60 + 9 * 60) / Double(93 * 60)) < 0.001)
        // An album starts at its first song and has no place to go on from.
        #expect(luggage.groups[1].next?.id == "track-1")
        #expect(luggage.groups[1].progress == nil)
        #expect(luggage.queue(group: "album-1", from: "track-4").map(\.id) == ["track-4", "track-5"])
    }

    @Test func whatWasHeardIsNotedForThePhone() {
        var luggage = Fixture.carried.luggage
        luggage.played("chapter-2", group: "book-3", positionMs: 600_000, ended: false)
        luggage.played("chapter-2", group: "book-3", positionMs: 700_000, ended: false)
        #expect(luggage.marks == [Mark(item: "chapter-2", positionMs: 700_000, durationMs: 28 * 60_000)])
        #expect(luggage.group("book-3")?.next?.positionMs == 700_000)
        // A song is noted once it was heard, not on the way.
        luggage.played("track-1", group: "album-1", positionMs: 30_000, ended: false)
        #expect(luggage.marks.count == 1)
        luggage.played("track-1", group: "album-1", positionMs: 245_000, ended: true)
        #expect(luggage.marks.last == Mark(item: "track-1", positionMs: 245_000, durationMs: 245_000))
        // A chapter that was heard to the end starts over the next time.
        luggage.played("chapter-2", group: "book-3", positionMs: 28 * 60_000, ended: true)
        #expect(luggage.pieces.first { $0.id == "chapter-2" }?.positionMs == 0)
        #expect(luggage.marks.last?.positionMs == Int64(28 * 60_000))

        // What was told goes; what was noted while it was on its way stays.
        let sent = luggage.marks
        luggage.played("chapter-3", group: "book-3", positionMs: 5_000, ended: false)
        luggage.told(sent)
        #expect(luggage.marks == [Mark(item: "chapter-3", positionMs: 5_000, durationMs: 34 * 60_000)])
    }

    @Test func aGroupGoesWithItsFiles() {
        var luggage = Fixture.carried.luggage
        #expect(luggage.remove(group: "book-3") == ["chapter-1.m4a", "chapter-2.m4a", "chapter-3.m4a"])
        #expect(luggage.groups.map(\.id) == ["album-1"])
        // A piece that comes again takes the place of the one there was.
        let again = Carried(
            id: "track-1", title: "Low Tide", group: "album-1", groupTitle: "Weather Systems", durationMs: 245_000,
            file: "new.m4a"
        )
        #expect(luggage.add(again) == "track-1.m4a")
        #expect(luggage.pieces.count == 5)
    }

    @Test func itIsWrittenAndReadBack() throws {
        var luggage = Fixture.carried.luggage
        luggage.played("chapter-1", group: "book-3", positionMs: 1_000, ended: false)
        let read = try JSONDecoder().decode(Luggage.self, from: JSONEncoder().encode(luggage))
        #expect(read == luggage)
        let piece = luggage.pieces[0]
        let label = Parcel.label(piece, cover: Data([1, 2, 3]))
        #expect(Parcel.read(label)?.piece == piece)
        #expect(Parcel.read(label)?.cover == Data([1, 2, 3]))
        #expect(Parcel.read(["piece": Data([0])]) == nil)
    }
}

@Suite struct OwnSessionTests {
    private let book = Session(
        id: WatchState.ownSession, title: "Chapter 12", subtitle: "A Year of Tides", positionMs: 60_000,
        durationMs: 1_680_000, hasQueue: true
    )

    @Test func whatTheWatchPlaysShowsWithoutThePhone() {
        var state = WatchState()
        state.lost()
        #expect(state.notice(at: 10) == .unreachable)
        state.plays(book, at: 10)
        #expect(state.notice(at: 10) == nil)
        // It moves on by itself.
        #expect(state.current(at: 25)?.positionMs == 75_000)
        state.plays(nil, at: 30)
        #expect(state.notice(at: 30) == .unreachable)
    }

    @Test func itComesBeforeWhatThePhonePlays() {
        var state = WatchState()
        state.received(Fixture.two.snapshot!, at: 100)
        state.plays(book, at: 100)
        #expect(state.current(at: 100)?.id == WatchState.ownSession)
        #expect(state.choices(at: 100).map(\.id) == [WatchState.ownSession, "here", "queue-tv"])
        // Paused, what plays on the phone is what the buttons are for.
        var paused = book
        paused.paused = true
        state.plays(paused, at: 100)
        #expect(state.current(at: 100)?.id == "here")
        // Unless the user chose it, which a word of the phone does not undo.
        state.choose(WatchState.ownSession)
        state.received(Fixture.two.snapshot!, at: 101)
        #expect(state.current(at: 101)?.id == WatchState.ownSession)
    }

    @Test func thePhoneIsAskedWhatThereIsToTakeAlong() {
        var snapshot = Fixture.idle.snapshot
        let shelf = Fixture.idle.answer(.shelf, snapshot: &snapshot)
        #expect(shelf?.shelf?.map(\.id) == ["book-3", "album-1", "talk-9"])
        let carry = Wire.reply(Wire.encode(Fixture.idle.answer(.carry(item: "book-3"), snapshot: &snapshot)!))
        #expect(carry.carrying == [Carrying(id: "book-3", title: "A Year of Tides", stage: .sending, count: 3)])
        let marks = [Mark(item: "chapter-2", positionMs: 5, durationMs: 9)]
        #expect(Wire.request(Wire.encode(Request.heard(marks)))?.ask == .heard(marks))
        // A phone that is older refuses what it does not know.
        var old = Request.shelf
        old.what = "something new"
        #expect(Fixture.idle.answer(old, snapshot: &snapshot)?.refusal == .unknown)
    }
}

@Test func theLibraryIsAskedAndAnswered() throws {
    let asked = try #require(Wire.request(Wire.encode(Request.browse(item: "album-1"))))
    #expect(asked.ask == .browse(item: "album-1", offset: 0))
    #expect(Wire.request(Wire.encode(Request.browse(offset: 60)))?.ask == .browse(item: nil, offset: 60))
    var snapshot = Fixture.idle.snapshot
    let reply = try #require(Fixture.idle.answer(asked, snapshot: &snapshot))
    let read = Wire.reply(Wire.encode(reply))
    #expect(read.found?.map(\.title) == ["Low Tide", "Cold Front", "Isobars"])
    #expect(read.found?.first?.carries == true)
    // What an older phone says of an entry still reads.
    let old = try JSONDecoder().decode(Entry.self, from: Data(#"{"id":"a","title":"A","video":false}"#.utf8))
    #expect(old.opens == nil)
}
