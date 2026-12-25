import Foundation

/// The copy of a stream as one file of sound.
///
/// A server that only streams hands a copy out as a list of short files,
/// each a piece of an MPEG transport stream. The player of an iPhone plays
/// such a copy when a server on the phone itself hands it out; a watch may
/// run no such server. So the sound is taken out of the pieces here and
/// written as one file a watch plays from its disk: AAC in an MPEG-4 file
/// (`.m4a`), MP3 as it is (`.mp3`). Nothing is converted: the sound is what
/// the server sent.
public enum AudioCopy {
    public enum Failure: Error, Equatable {
        /// The pieces hold no sound this can write: neither AAC nor MP3.
        case noSound
        /// The sound in the pieces is not what its first piece said.
        case mixed
        /// A file could not be read or written.
        case file(String)
        /// More than an MPEG-4 file of this kind holds.
        case tooLarge
    }

    public enum Kind: String, Sendable {
        case m4a, mp3
    }

    public struct Written: Equatable, Sendable {
        public var kind: Kind
        public var durationMs: Int64
        public var bytes: Int64
    }

    /// The names of the pieces of the sound of a copy, in the order they
    /// play, as its lists name them: `master` is the list the copy starts
    /// at, `list` gives the text of a list it names.
    public static func parts(master: String, list: (String) -> String?) -> [String] {
        let lines = master.split(whereSeparator: \.isNewline).map { $0.trimmingCharacters(in: .whitespaces) }
        // A list of pieces itself.
        if lines.contains(where: { $0.hasPrefix("#EXTINF") }) {
            return lines.filter { !$0.isEmpty && !$0.hasPrefix("#") }
        }
        // The sound that is the default, or else the first there is; a copy
        // with no sound of its own has it in its first stream.
        let sounds = lines.filter { $0.hasPrefix("#EXT-X-MEDIA:") && $0.contains("TYPE=AUDIO") }
        let sound = sounds.first { $0.contains("DEFAULT=YES") } ?? sounds.first
        let named = sound.flatMap { attribute("URI", of: $0) }
            ?? lines.first { !$0.isEmpty && !$0.hasPrefix("#") }
        guard let named, let text = list(named) else { return [] }
        return text.split(whereSeparator: \.isNewline)
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty && !$0.hasPrefix("#") }
    }

    /// What the name of a file of sound ends in, by how the file begins:
    /// a copy on a device has a name that does not tell. `nil` for what a
    /// watch does not play.
    public static func ending(ofFileStarting bytes: [UInt8]) -> String? {
        guard bytes.count >= 12 else { return nil }
        if bytes[4...7].elementsEqual("ftyp".utf8) {
            return "m4a"
        }
        if bytes.starts(with: "ID3".utf8) || (bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0) {
            return "mp3"
        }
        if bytes.starts(with: "fLaC".utf8) {
            return "flac"
        }
        if bytes.starts(with: "RIFF".utf8), bytes[8...11].elementsEqual("WAVE".utf8) {
            return "wav"
        }
        return nil
    }

    private static func attribute(_ name: String, of line: String) -> String? {
        guard let start = line.range(of: "\(name)=\"") else { return nil }
        let rest = line[start.upperBound...]
        guard let end = rest.firstIndex(of: "\"") else { return nil }
        return String(rest[..<end])
    }

    /// Writes the sound of `parts`, the pieces of a stream in the order they
    /// play, as one file. `target` is the file without what its name ends
    /// in: that follows from the sound, and is in what is given back.
    /// `progress` hears how many of the pieces are done.
    public static func write(
        parts: [URL], to target: URL, progress: (Int, Int) -> Void = { _, _ in }
    ) throws -> (file: URL, written: Written) {
        var sound = Sound()
        let frames = target.appendingPathExtension("frames")
        _ = FileManager.default.createFile(atPath: frames.path, contents: nil)
        guard let out = FileHandle(forWritingAtPath: frames.path) else {
            throw Failure.file(frames.path)
        }
        defer { try? FileManager.default.removeItem(at: frames) }
        do {
            for (index, part) in parts.enumerated() {
                guard let data = try? Data(contentsOf: part) else {
                    throw Failure.file(part.path)
                }
                let taken = try sound.take(piece: [UInt8](data))
                if !taken.isEmpty {
                    out.write(Data(taken))
                }
                progress(index + 1, parts.count)
            }
            try out.close()
        } catch {
            try? out.close()
            throw error
        }
        guard let format = sound.format, !sound.sizes.isEmpty else {
            throw Failure.noSound
        }
        let kind: Kind = format.mp3 ? .mp3 : .m4a
        let file = target.appendingPathExtension(kind.rawValue)
        try? FileManager.default.removeItem(at: file)
        let durationMs = Int64(sound.sizes.count) * Int64(format.samplesPerFrame) * 1000 / Int64(format.sampleRate)
        if format.mp3 {
            // The frames of MP3 are a file of MP3 as they are.
            do {
                try FileManager.default.moveItem(at: frames, to: file)
            } catch {
                throw Failure.file(file.path)
            }
        } else {
            let total = sound.sizes.reduce(Int64(0)) { $0 + Int64($1) }
            let head = try MPEG4.head(format: format, sizes: sound.sizes, bytes: total)
            _ = FileManager.default.createFile(atPath: file.path, contents: head)
            guard let whole = FileHandle(forWritingAtPath: file.path),
                  let read = FileHandle(forReadingAtPath: frames.path) else {
                throw Failure.file(file.path)
            }
            defer {
                try? whole.close()
                try? read.close()
            }
            whole.seekToEndOfFile()
            while true {
                let chunk = read.readData(ofLength: 1 << 20)
                if chunk.isEmpty { break }
                whole.write(chunk)
            }
        }
        let size = (try? FileManager.default.attributesOfItem(atPath: file.path)[.size] as? NSNumber)?.int64Value ?? 0
        return (file, Written(kind: kind, durationMs: durationMs, bytes: size))
    }
}

/// What the sound is, as its first frame says.
struct SoundFormat: Equatable {
    var mp3: Bool
    var sampleRate: Int
    var channels: Int
    /// AAC: what kind (2 is LC), and where its rate is in the table of rates.
    var objectType: Int
    var rateIndex: Int
    var samplesPerFrame: Int
}

/// The sound of the pieces of a stream, taken out piece by piece.
struct Sound {
    private(set) var format: SoundFormat?
    /// How long each frame is that was taken, in bytes.
    private(set) var sizes: [UInt32] = []
    /// What is left of a frame that goes on in the next piece.
    private var rest: [UInt8] = []
    /// When the next frame is due, in the ticks of the stream (90 000 a
    /// second): a piece that starts before it says again what was said.
    private var due: Int64?

    /// The frames in `piece`, without what wraps them, to write as they are.
    mutating func take(piece: [UInt8]) throws -> [UInt8] {
        var out: [UInt8] = []
        out.reserveCapacity(piece.count)
        for packet in TransportStream.sound(in: piece) {
            try take(packet.bytes, at: packet.time, into: &out)
        }
        return out
    }

    private mutating func take(_ bytes: [UInt8], at time: Int64?, into out: inout [UInt8]) throws {
        // A frame that was cut where a packet starts goes on in it: the time
        // of the packet is that of the first frame that starts in it.
        var data = rest
        let carried = !data.isEmpty
        data.append(contentsOf: bytes)
        rest = []
        var at = 0
        var clock = carried ? nil : time
        while at < data.count {
            guard let frame = Frame.read(data, at: at) else {
                if data.count - at < 9 {
                    // Too little to tell: it may be the start of a frame.
                    rest = Array(data[at...])
                    return
                }
                // Not the start of a frame: on to the next one.
                at = Frame.next(in: data, after: at) ?? data.count
                continue
            }
            guard at + frame.length <= data.count else {
                rest = Array(data[at...])
                return
            }
            if format == nil {
                format = frame.format
            } else if format?.mp3 != frame.format.mp3 || format?.sampleRate != frame.format.sampleRate {
                throw AudioCopy.Failure.mixed
            }
            let ticks = Int64(frame.format.samplesPerFrame) * 90_000 / Int64(frame.format.sampleRate)
            // Said before, by the piece that came before this one?
            var said = false
            if let clock, let due {
                said = clock < due - ticks / 2
            }
            if !said {
                out.append(contentsOf: data[(at + frame.header)..<(at + frame.length)])
                sizes.append(UInt32(frame.length - frame.header))
                due = (clock ?? due).map { $0 + ticks }
            }
            if let now = clock {
                clock = now + ticks
            } else if carried, at == 0 {
                clock = time
            }
            at += frame.length
        }
    }
}

/// A frame of sound: of AAC as a stream carries it (ADTS), or of MP3.
struct Frame {
    /// How long it is with what goes before it.
    var length: Int
    /// How much goes before it that a file of MPEG-4 does not keep; nothing
    /// for MP3, which is kept whole.
    var header: Int
    var format: SoundFormat

    private static let aacRates = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350]

    static func read(_ data: [UInt8], at: Int) -> Frame? {
        guard at + 7 <= data.count, data[at] == 0xFF, data[at + 1] & 0xE0 == 0xE0 else { return nil }
        let layer = (data[at + 1] >> 1) & 0x03
        if data[at + 1] & 0xF0 == 0xF0, layer == 0 {
            // AAC.
            let protected = data[at + 1] & 0x01 == 0
            let rateIndex = Int((data[at + 2] >> 2) & 0x0F)
            guard rateIndex < aacRates.count else { return nil }
            let channels = Int((data[at + 2] & 0x01) << 2 | (data[at + 3] >> 6))
            let length = Int(data[at + 3] & 0x03) << 11 | Int(data[at + 4]) << 3 | Int(data[at + 5] >> 5)
            let header = protected ? 9 : 7
            guard length > header else { return nil }
            return Frame(length: length, header: header, format: SoundFormat(
                mp3: false, sampleRate: aacRates[rateIndex], channels: channels,
                objectType: Int(data[at + 2] >> 6) + 1, rateIndex: rateIndex, samplesPerFrame: 1024
            ))
        }
        // MPEG sound, of which only the third layer is written.
        guard layer == 1 else { return nil }
        let version = (data[at + 1] >> 3) & 0x03
        let bitrateIndex = Int(data[at + 2] >> 4), rateIndex = Int((data[at + 2] >> 2) & 0x03)
        guard version != 1, bitrateIndex != 0, bitrateIndex != 15, rateIndex != 3 else { return nil }
        let one = version == 3
        let rates = one ? [44100, 48000, 32000] : version == 2 ? [22050, 24000, 16000] : [11025, 12000, 8000]
        let bitrates = one
            ? [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320]
            : [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160]
        let padding = Int((data[at + 2] >> 1) & 0x01)
        let length = (one ? 144 : 72) * bitrates[bitrateIndex] * 1000 / rates[rateIndex] + padding
        return Frame(length: length, header: 0, format: SoundFormat(
            mp3: true, sampleRate: rates[rateIndex], channels: data[at + 3] >> 6 == 3 ? 1 : 2,
            objectType: 0, rateIndex: 0, samplesPerFrame: one ? 1152 : 576
        ))
    }

    /// Where the next frame may start after `at`.
    static func next(in data: [UInt8], after at: Int) -> Int? {
        var index = at + 1
        while index + 1 < data.count {
            if data[index] == 0xFF, data[index + 1] & 0xE0 == 0xE0 {
                return index
            }
            index += 1
        }
        return nil
    }
}

/// An MPEG transport stream: packets of 188 bytes, of which those of the
/// sound are wanted.
enum TransportStream {
    /// The sound in `data`: what each packet of it carried, with the time
    /// it is stamped with where it has one.
    static func sound(in data: [UInt8]) -> [(bytes: [UInt8], time: Int64?)] {
        var tables: Int?
        var wanted: Int?
        var found: [(bytes: [UInt8], time: Int64?)] = []
        var at = 0
        // The first packet may not start the file.
        while at < data.count, data[at] != 0x47 { at += 1 }
        while at + 188 <= data.count {
            defer { at += 188 }
            guard data[at] == 0x47 else { continue }
            let starts = data[at + 1] & 0x40 != 0
            let pid = Int(data[at + 1] & 0x1F) << 8 | Int(data[at + 2])
            let control = (data[at + 3] >> 4) & 0x03
            guard control & 0x01 != 0 else { continue }
            var payload = at + 4
            if control & 0x02 != 0 {
                payload += 1 + Int(data[at + 4])
            }
            let end = at + 188
            guard payload < end else { continue }
            if pid == 0, starts {
                // Which programme there is, and where its table is.
                let table = payload + 1 + Int(data[payload])
                var entry = table + 8
                let last = min(end, table + 3 + (Int(data[table + 1] & 0x0F) << 8 | Int(data[table + 2])) - 4)
                while entry + 4 <= last {
                    if data[entry] != 0 || data[entry + 1] != 0 {
                        tables = Int(data[entry + 2] & 0x1F) << 8 | Int(data[entry + 3])
                        break
                    }
                    entry += 4
                }
            } else if pid == tables, starts, wanted == nil {
                // What the programme is made of: the first sound of it.
                let table = payload + 1 + Int(data[payload])
                guard table + 12 <= end else { continue }
                let last = min(end, table + 3 + (Int(data[table + 1] & 0x0F) << 8 | Int(data[table + 2])) - 4)
                var entry = table + 12 + (Int(data[table + 10] & 0x0F) << 8 | Int(data[table + 11]))
                while entry + 5 <= last {
                    let kind = data[entry]
                    if kind == 0x0F || kind == 0x03 || kind == 0x04 {
                        wanted = Int(data[entry + 1] & 0x1F) << 8 | Int(data[entry + 2])
                        break
                    }
                    entry += 5 + (Int(data[entry + 3] & 0x0F) << 8 | Int(data[entry + 4]))
                }
            } else if pid == wanted {
                var from = payload
                var time: Int64?
                if starts {
                    guard payload + 9 <= end, data[payload] == 0, data[payload + 1] == 0, data[payload + 2] == 1 else {
                        continue
                    }
                    let flags = data[payload + 7]
                    from = payload + 9 + Int(data[payload + 8])
                    if flags & 0x80 != 0, payload + 14 <= end {
                        let p = payload + 9
                        time = Int64(data[p] & 0x0E) << 29 | Int64(data[p + 1]) << 22 | Int64(data[p + 2] & 0xFE) << 14
                            | Int64(data[p + 3]) << 7 | Int64(data[p + 4]) >> 1
                    }
                }
                guard from <= end else { continue }
                if starts || found.isEmpty {
                    found.append((Array(data[from..<end]), time))
                } else {
                    found[found.count - 1].bytes.append(contentsOf: data[from..<end])
                }
            }
        }
        return found
    }
}

/// The start of an MPEG-4 file of AAC: what tells a player where each frame
/// is, before the frames themselves.
enum MPEG4 {
    /// How many frames go in a run, each about a second: a player that goes
    /// to a place finds the run first.
    private static let run = 44

    static func head(format: SoundFormat, sizes: [UInt32], bytes: Int64) throws -> Data {
        let ticks = UInt64(sizes.count) * UInt64(format.samplesPerFrame)
        guard bytes < Int64(UInt32.max) - 16, ticks < UInt64(UInt32.max) else {
            throw AudioCopy.Failure.tooLarge
        }
        let length = UInt32(ticks)
        let rate = UInt32(format.sampleRate)
        let matrix: [UInt32] = [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000]

        // What the sound is: AAC of this kind, rate and number of channels.
        let config: [UInt8] = [
            UInt8(format.objectType << 3 | format.rateIndex >> 1),
            UInt8((format.rateIndex & 0x01) << 7 | format.channels << 3),
        ]
        var decoder = Bytes()
        decoder.u8(0x40)
        decoder.u8(0x15)
        decoder.u24(0)
        decoder.u32(0)
        decoder.u32(0)
        decoder.u8(0x05)
        decoder.u8(UInt8(config.count))
        decoder.raw(config)
        var stream = Bytes()
        stream.u16(0)
        stream.u8(0)
        stream.u8(0x04)
        stream.u8(UInt8(decoder.data.count))
        stream.raw(decoder.data)
        stream.u8(0x06)
        stream.u8(1)
        stream.u8(0x02)
        var esds = Bytes()
        esds.u32(0)
        esds.u8(0x03)
        esds.u8(UInt8(stream.data.count))
        esds.raw(stream.data)

        var mp4a = Bytes()
        mp4a.zeros(6)
        mp4a.u16(1)
        mp4a.zeros(8)
        mp4a.u16(UInt16(format.channels))
        mp4a.u16(16)
        mp4a.zeros(4)
        mp4a.u32(rate < 0x10000 ? rate << 16 : 0)
        mp4a.box("esds", esds.data)
        var stsd = Bytes()
        stsd.u32(0)
        stsd.u32(1)
        stsd.box("mp4a", mp4a.data)

        var stts = Bytes()
        stts.u32(0)
        stts.u32(1)
        stts.u32(UInt32(sizes.count))
        stts.u32(UInt32(format.samplesPerFrame))

        let runs = (sizes.count + run - 1) / run
        let last = sizes.count - (runs - 1) * run
        var stsc = Bytes()
        stsc.u32(0)
        stsc.u32(last == run || runs == 1 ? 1 : 2)
        stsc.u32(1)
        stsc.u32(UInt32(runs == 1 ? last : run))
        stsc.u32(1)
        if last != run, runs > 1 {
            stsc.u32(UInt32(runs))
            stsc.u32(UInt32(last))
            stsc.u32(1)
        }

        var stsz = Bytes()
        stsz.u32(0)
        stsz.u32(0)
        stsz.u32(UInt32(sizes.count))
        for size in sizes {
            stsz.u32(size)
        }

        // Where each run starts is known once the length of all that goes
        // before the frames is: written with nothing first, then for real.
        func whole(first: UInt32) -> Data {
            var stco = Bytes()
            stco.u32(0)
            stco.u32(UInt32(runs))
            var offset = first
            for index in 0..<runs {
                stco.u32(offset)
                let from = index * run
                for size in sizes[from..<min(from + run, sizes.count)] {
                    offset += size
                }
            }
            var stbl = Bytes()
            stbl.box("stsd", stsd.data)
            stbl.box("stts", stts.data)
            stbl.box("stsc", stsc.data)
            stbl.box("stsz", stsz.data)
            stbl.box("stco", stco.data)

            var url = Bytes()
            url.u32(1)
            var dref = Bytes()
            dref.u32(0)
            dref.u32(1)
            dref.box("url ", url.data)
            var dinf = Bytes()
            dinf.box("dref", dref.data)
            var smhd = Bytes()
            smhd.u32(0)
            smhd.u32(0)
            var minf = Bytes()
            minf.box("smhd", smhd.data)
            minf.box("dinf", dinf.data)
            minf.box("stbl", stbl.data)

            var mdhd = Bytes()
            mdhd.u32(0)
            mdhd.u32(0)
            mdhd.u32(0)
            mdhd.u32(rate)
            mdhd.u32(length)
            mdhd.u16(0x55C4)
            mdhd.u16(0)
            var hdlr = Bytes()
            hdlr.u32(0)
            hdlr.u32(0)
            hdlr.raw(Array("soun".utf8))
            hdlr.zeros(12)
            hdlr.raw(Array("SoundHandler".utf8) + [0])
            var mdia = Bytes()
            mdia.box("mdhd", mdhd.data)
            mdia.box("hdlr", hdlr.data)
            mdia.box("minf", minf.data)

            var tkhd = Bytes()
            tkhd.u32(0x0000_0007)
            tkhd.u32(0)
            tkhd.u32(0)
            tkhd.u32(1)
            tkhd.u32(0)
            tkhd.u32(length)
            tkhd.zeros(8)
            tkhd.u16(0)
            tkhd.u16(0)
            tkhd.u16(0x0100)
            tkhd.u16(0)
            matrix.forEach { tkhd.u32($0) }
            tkhd.u32(0)
            tkhd.u32(0)
            var trak = Bytes()
            trak.box("tkhd", tkhd.data)
            trak.box("mdia", mdia.data)

            var mvhd = Bytes()
            mvhd.u32(0)
            mvhd.u32(0)
            mvhd.u32(0)
            mvhd.u32(rate)
            mvhd.u32(length)
            mvhd.u32(0x0001_0000)
            mvhd.u16(0x0100)
            mvhd.zeros(10)
            matrix.forEach { mvhd.u32($0) }
            mvhd.zeros(24)
            mvhd.u32(2)
            var moov = Bytes()
            moov.box("mvhd", mvhd.data)
            moov.box("trak", trak.data)

            var ftyp = Bytes()
            ftyp.raw(Array("M4A ".utf8))
            ftyp.u32(0)
            ftyp.raw(Array("M4A mp42isom".utf8))
            var file = Bytes()
            file.box("ftyp", ftyp.data)
            file.box("moov", moov.data)
            // The frames follow, under their own heading.
            file.u32(UInt32(bytes + 8))
            file.raw(Array("mdat".utf8))
            return Data(file.data)
        }
        return whole(first: UInt32(whole(first: 0).count))
    }
}

/// Bytes, written a number at a time, the most significant byte first.
struct Bytes {
    var data: [UInt8] = []

    mutating func u8(_ value: UInt8) { data.append(value) }
    mutating func u16(_ value: UInt16) { data.append(UInt8(value >> 8)); data.append(UInt8(value & 0xFF)) }
    mutating func u24(_ value: UInt32) {
        data.append(UInt8(value >> 16 & 0xFF)); data.append(UInt8(value >> 8 & 0xFF)); data.append(UInt8(value & 0xFF))
    }
    mutating func u32(_ value: UInt32) {
        u16(UInt16(value >> 16))
        u16(UInt16(value & 0xFFFF))
    }
    mutating func zeros(_ count: Int) { data.append(contentsOf: [UInt8](repeating: 0, count: count)) }
    mutating func raw(_ bytes: [UInt8]) { data.append(contentsOf: bytes) }
    /// A part of an MPEG-4 file: how long it is, its name, and what is in it.
    mutating func box(_ name: String, _ content: [UInt8]) {
        u32(UInt32(content.count + 8))
        raw(Array(name.utf8))
        raw(content)
    }
}
