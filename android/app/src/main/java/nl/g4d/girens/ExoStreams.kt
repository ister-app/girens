package nl.g4d.girens

import android.net.Uri
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.ParsableByteArray
import androidx.media3.common.util.TimestampAdjuster
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.analytics.PlayerId
import androidx.media3.exoplayer.hls.BundledHlsMediaChunkExtractor
import androidx.media3.exoplayer.hls.DefaultHlsExtractorFactory
import androidx.media3.exoplayer.hls.HlsExtractorFactory
import androidx.media3.exoplayer.hls.HlsMediaChunkExtractor
import androidx.media3.extractor.ExtractorInput
import androidx.media3.extractor.ExtractorOutput
import androidx.media3.extractor.TrackOutput
import androidx.media3.extractor.ts.DefaultTsPayloadReaderFactory
import androidx.media3.extractor.ts.ElementaryStreamReader
import androidx.media3.extractor.ts.H265Reader
import androidx.media3.extractor.ts.PesReader
import androidx.media3.extractor.ts.SeiReader
import androidx.media3.extractor.ts.TsExtractor
import androidx.media3.extractor.ts.TsPayloadReader

/**
 * Reads the segments of a stream for the player of Android, with the sound a
 * server hands on in MPEG-TS that the player does not read by itself: DTS as
 * FFmpeg writes it, which it only reads when asked, and TrueHD, which it does
 * not read from MPEG-TS at all ([TrueHdReader]).
 *
 * And with Dolby Vision, which MPEG-TS has no word for that the player
 * knows: the first picture of the video tells whether it is there
 * ([DolbyVideo]), and the video is then named as such, so that the decoder
 * for it gets it.
 */
@OptIn(UnstableApi::class)
internal object Streams : HlsExtractorFactory {
    private const val FLAGS = DefaultTsPayloadReaderFactory.FLAG_IGNORE_SPLICE_INFO_STREAM or
        DefaultTsPayloadReaderFactory.FLAG_ENABLE_HDMV_DTS_AUDIO_STREAMS

    private val usual = DefaultHlsExtractorFactory(FLAGS, false)

    /** Whether the screen shows Dolby Vision: without, the video is left as it is. */
    @Volatile var dolbyScreen = false

    /**
     * What the first picture of what plays told: `null` before it was read,
     * and then whether it has Dolby Vision, and a second layer with it.
     */
    @Volatile var dolby: Dolby? = null

    class Dolby(val there: Boolean, val layered: Boolean)

    override fun createExtractor(
        uri: Uri,
        format: Format,
        muxedCaptionFormats: List<Format>?,
        timestampAdjuster: TimestampAdjuster,
        responseHeaders: Map<String, List<String>>,
        sniffingExtractorInput: ExtractorInput,
        playerId: PlayerId,
    ): HlsMediaChunkExtractor {
        if (uri.lastPathSegment?.endsWith(".ts") != true) {
            return usual.createExtractor(
                uri, format, muxedCaptionFormats, timestampAdjuster, responseHeaders, sniffingExtractorInput, playerId,
            )
        }
        val readers = Readers(DefaultTsPayloadReaderFactory(FLAGS, muxedCaptionFormats ?: emptyList()))
        return BundledHlsMediaChunkExtractor(
            TsExtractor(TsExtractor.MODE_HLS, timestampAdjuster, readers),
            format,
            timestampAdjuster,
        )
    }
}

@OptIn(UnstableApi::class)
private class Readers(private val usual: TsPayloadReader.Factory) : TsPayloadReader.Factory {
    override fun createInitialPayloadReaders() = usual.createInitialPayloadReaders()

    override fun createPayloadReader(streamType: Int, esInfo: TsPayloadReader.EsInfo): TsPayloadReader? = when {
        streamType == TRUEHD -> PesReader(TrueHdReader(esInfo.language))
        streamType == HEVC && Streams.dolbyScreen ->
            PesReader(DolbyVideo(H265Reader(SeiReader(emptyList(), MimeTypes.VIDEO_MP2T), MimeTypes.VIDEO_MP2T)))
        else -> usual.createPayloadReader(streamType, esInfo)
    }

    private companion object {
        /** The type of a stream of TrueHD, as a Blu-ray and FFmpeg write it. */
        const val TRUEHD = 0x83
        const val HEVC = 0x24
    }
}

/**
 * Reads HEVC that may carry Dolby Vision, and names it so when it does.
 *
 * Dolby Vision is HEVC with, in every picture, a unit of type 62 that tells
 * how to show it, and in a copy of a Blu-ray units of type 63 with a second
 * layer. The unit comes last in a picture, after the player has said what
 * the stream is, so the first picture is held back until all of it is in.
 * What it told holds for the segments that follow.
 *
 * The reader of the player ends a picture where that unit begins and leaves
 * it out, which is why a decoder then shows plain HDR: [DolbyTrack] puts it
 * back in the picture it belongs to.
 */
@OptIn(UnstableApi::class)
private class DolbyVideo(private val real: ElementaryStreamReader) : ElementaryStreamReader {
    private val held = ArrayList<ByteArray>()
    private var holding = false
    private var heldTime = 0L
    private var heldFlags = 0
    private var track: DolbyTrack? = null

    override fun seek() {
        held.clear()
        holding = false
        real.seek()
        track?.forget()
    }

    override fun createTracks(extractorOutput: ExtractorOutput, idGenerator: TsPayloadReader.TrackIdGenerator) {
        real.createTracks(
            object : ExtractorOutput by extractorOutput {
                override fun track(id: Int, type: Int): TrackOutput {
                    val made = extractorOutput.track(id, type)
                    return if (type == C.TRACK_TYPE_VIDEO) DolbyTrack(made).also { track = it } else made
                }
            },
            idGenerator,
        )
    }

    override fun packetStarted(pesTimeUs: Long, flags: Int) {
        if (Streams.dolby == null && !holding) {
            holding = true
            heldTime = pesTimeUs
            heldFlags = flags
        } else {
            release()
            real.packetStarted(pesTimeUs, flags)
        }
    }

    override fun consume(data: ParsableByteArray) {
        if (!holding) return real.consume(data)
        val bytes = ByteArray(data.bytesLeft())
        data.readBytes(bytes, 0, bytes.size)
        held += bytes
        if (held.sumOf { it.size } > MOST) release()
    }

    override fun packetFinished() {
        release()
        real.packetFinished()
    }

    override fun endOfInputReached() {
        release()
        real.endOfInputReached()
        track?.finish()
    }

    /** The first picture is in: says what it has, and hands it on. */
    private fun release() {
        if (!holding) return
        holding = false
        if (Streams.dolby == null) {
            var told = false
            var layered = false
            var zeros = 0
            var type = false
            for (bytes in held) {
                for (byte in bytes) {
                    if (type) {
                        when ((byte.toInt() shr 1) and 0x3f) {
                            DolbyTrack.TELLS -> told = true
                            DolbyTrack.LAYER -> layered = true
                        }
                        type = false
                    }
                    if (byte.toInt() == 0) {
                        zeros++
                    } else {
                        type = zeros >= 2 && byte.toInt() == 1
                        zeros = 0
                    }
                }
            }
            Streams.dolby = Streams.Dolby(told, layered)
            Log.i("girens", "The video has ${if (told) "" else "no "}Dolby Vision${if (layered) ", with a second layer" else ""}")
        }
        real.packetStarted(heldTime, heldFlags)
        for (bytes in held) real.consume(ParsableByteArray(bytes))
        held.clear()
    }

    private companion object {
        /** A picture is not larger than this many bytes. */
        const val MOST = 16 shl 20
    }
}

/**
 * The video as the player gets it: named as Dolby Vision when it is that,
 * each picture with the unit of Dolby Vision that follows it.
 *
 * The reader says where a picture ends after it wrote what follows, in bytes
 * back from where it is. So this keeps where the units it wrote begin, and
 * moves the end of a picture past the units of Dolby Vision behind it.
 */
@OptIn(UnstableApi::class)
private class DolbyTrack(private val out: TrackOutput) : TrackOutput by out {
    private class Unit(val at: Long, val type: Int)
    private class Picture(val time: Long, val flags: Int, val from: Long, val to: Long, val crypto: TrackOutput.CryptoData?)

    private val units = ArrayDeque<Unit>()
    private var written = 0L
    private var zeros = 0
    private var begun = -1L
    private var waiting: Picture? = null

    /** Whether the pictures are to be made whole: only for what is named Dolby Vision. */
    private val whole get() = Streams.dolby.let { it != null && it.there && !it.layered }

    override fun format(format: Format) {
        if (!whole || format.sampleMimeType != MimeTypes.VIDEO_H265) return out.format(format)
        // With a second layer (profile 7, of a Blu-ray) it stays plain HEVC,
        // which shows it as HDR: few devices decode both layers. Profile 8
        // lies over video that is HDR without it too; 5 is in colours only
        // Dolby Vision knows.
        val transfer = format.colorInfo?.colorTransfer
        val profile = if (transfer == C.COLOR_TRANSFER_ST2084 || transfer == C.COLOR_TRANSFER_HLG) "08" else "05"
        val level = if (format.width > 1920 || format.height > 1080) "06" else "03"
        out.format(
            format.buildUpon()
                .setSampleMimeType(MimeTypes.VIDEO_DOLBY_VISION)
                .setCodecs("dvhe.$profile.$level")
                .build(),
        )
    }

    override fun sampleData(data: ParsableByteArray, length: Int, sampleDataPart: Int) {
        val bytes = data.data
        val from = data.position
        out.sampleData(data, length, sampleDataPart)
        val base = written
        written += length
        if (!whole) return
        for (i in 0 until length) {
            val byte = bytes[from + i].toInt()
            if (begun >= 0) {
                unit(Unit(begun, (byte shr 1) and 0x3f))
                begun = -1
            }
            if (byte == 0) {
                zeros++
            } else {
                // With the third zero before it, as the reader counts.
                if (byte == 1 && zeros >= 2) begun = base + i - minOf(zeros, 3)
                zeros = 0
            }
        }
    }

    override fun sampleMetadata(timeUs: Long, flags: Int, size: Int, offset: Int, cryptoData: TrackOutput.CryptoData?) {
        if (!whole) return out.sampleMetadata(timeUs, flags, size, offset, cryptoData)
        finish()
        val to = written - offset
        waiting = Picture(timeUs, flags, to - size, to, cryptoData)
        settle()
    }

    /** A unit begins: the picture that waits ends there, when it is not of Dolby Vision. */
    private fun unit(unit: Unit) {
        units.addLast(unit)
        while (units.size > KEPT) units.removeFirst()
        settle()
    }

    /** Ends the picture that waits at the first unit behind it that is not of Dolby Vision. */
    private fun settle() {
        val picture = waiting ?: return
        val next = units.firstOrNull { it.at >= picture.to && it.type != TELLS && it.type != LAYER } ?: return
        hand(picture, next.at)
    }

    /** Nothing follows: the picture that waits takes the units of Dolby Vision behind it. */
    fun finish() {
        val picture = waiting ?: return
        hand(picture, if (units.any { it.at >= picture.to }) written else picture.to)
    }

    fun forget() {
        waiting = null
        units.clear()
        zeros = 0
        begun = -1
    }

    private fun hand(picture: Picture, to: Long) {
        waiting = null
        out.sampleMetadata(picture.time, picture.flags, (to - picture.from).toInt(), (written - to).toInt(), picture.crypto)
    }

    companion object {
        /** The type of the unit that tells how to show a picture, and of one of the second layer. */
        const val TELLS = 62
        const val LAYER = 63
        private const val KEPT = 64
    }
}

/**
 * Reads TrueHD from MPEG-TS.
 *
 * The stream is a row of access units of 1/1200 second, each beginning with its
 * own length. A device takes them sixteen at a time, the first row beginning on
 * a unit with a major sync: that is how the player hands on TrueHD from a
 * Matroska file too, and how its sink counts what it wrote.
 */
@OptIn(UnstableApi::class)
internal class TrueHdReader(private val language: String?) : ElementaryStreamReader {
    private var output: TrackOutput? = null
    private var formatId: String? = null
    private var hasFormat = false

    /** The beginning of the unit that is being read, as far as it has come in. */
    private val head = ByteArray(HEAD)
    private var headFill = 0

    /** Bytes of the unit that are still to come, past its beginning. */
    private var left = 0
    private var unitSize = 0

    /** The unit being read is left out: nothing was found to begin on yet. */
    private var dropping = false
    private var synced = false

    /** Whatever comes until the next packet is left out: a length could not be right. */
    private var lost = false

    /** The time of the packet, for the first unit that begins in it. */
    private var packetUs = C.TIME_UNSET
    private var unitUs = 0L
    private var unitLengthUs = 0L

    private var rowUs = 0L
    private var rowSize = 0
    private var rowUnits = 0

    override fun seek() {
        headFill = 0
        left = 0
        dropping = false
        synced = false
        lost = false
        packetUs = C.TIME_UNSET
        rowSize = 0
        rowUnits = 0
    }

    override fun createTracks(extractorOutput: ExtractorOutput, idGenerator: TsPayloadReader.TrackIdGenerator) {
        idGenerator.generateNewId()
        formatId = idGenerator.formatId
        output = extractorOutput.track(idGenerator.trackId, C.TRACK_TYPE_AUDIO)
    }

    override fun packetStarted(pesTimeUs: Long, flags: Int) {
        lost = false
        if (pesTimeUs != C.TIME_UNSET) packetUs = pesTimeUs
    }

    override fun consume(data: ParsableByteArray) {
        val output = output ?: return
        while (data.bytesLeft() > 0) {
            if (lost) {
                data.skipBytes(data.bytesLeft())
                return
            }
            if (left > 0) {
                val taken = minOf(left, data.bytesLeft())
                if (dropping) data.skipBytes(taken) else output.sampleData(data, taken)
                left -= taken
                if (left == 0) unitRead(output)
                continue
            }
            // The beginning of a unit: its length, then as much as tells what it is.
            val wanted = if (headFill < 2) 2 else minOf(unitSize, HEAD)
            val taken = minOf(wanted - headFill, data.bytesLeft())
            data.readBytes(head, headFill, taken)
            headFill += taken
            if (headFill < wanted) return
            if (headFill == 2) {
                unitSize = (((head[0].toInt() and 0x0f) shl 8) or (head[1].toInt() and 0xff)) * 2
                if (unitSize < 4) {
                    // Not a unit: wait for a packet, and for a major sync in it.
                    headFill = 0
                    synced = false
                    rowSize = 0
                    rowUnits = 0
                    lost = true
                    continue
                }
                if (minOf(unitSize, HEAD) > 2) continue
            }
            begin(output)
        }
    }

    /** The beginning of a unit is in [head]: decide what to do with the unit. */
    private fun begin(output: TrackOutput) {
        val major = headFill >= 8 &&
            head[4] == 0xf8.toByte() && head[5] == 0x72.toByte() && head[6] == 0x6f.toByte() && head[7] == 0xba.toByte()
        if (major && headFill >= HEAD && !hasFormat) describe(output)
        if (major && hasFormat) synced = true
        dropping = !synced
        if (packetUs != C.TIME_UNSET) {
            unitUs = packetUs
            packetUs = C.TIME_UNSET
        }
        if (!dropping) {
            if (rowUnits == 0) rowUs = unitUs
            output.sampleData(ParsableByteArray(head, headFill), headFill)
        }
        left = unitSize - headFill
        headFill = 0
        if (left == 0) unitRead(output)
    }

    private fun unitRead(output: TrackOutput) {
        unitUs += unitLengthUs
        if (dropping) return
        rowSize += unitSize
        rowUnits += 1
        if (rowUnits == ROW) {
            output.sampleMetadata(rowUs, C.BUFFER_FLAG_KEY_FRAME, rowSize, 0, null)
            rowSize = 0
            rowUnits = 0
        }
    }

    /** Tells the player what the stream is, from the major sync in [head]. */
    private fun describe(output: TrackOutput) {
        val rateBits = (head[8].toInt() ushr 4) and 0x0f
        val rate = when (rateBits) {
            0 -> 48_000
            1 -> 96_000
            2 -> 192_000
            8 -> 44_100
            9 -> 88_200
            10 -> 176_400
            else -> return
        }
        // Two bits, two bits, the speakers of the mix of six (5 bits), two bits, those of the mix of eight (13).
        val bits = ((head[9].toInt() and 0xff) shl 16) or ((head[10].toInt() and 0xff) shl 8) or (head[11].toInt() and 0xff)
        val eight = channels(bits and 0x1fff)
        val six = channels((bits ushr 15) and 0x1f)
        val samples = 40 shl (rateBits and 7)
        unitLengthUs = samples * 1_000_000L / rate
        output.format(
            Format.Builder()
                .setId(formatId)
                .setContainerMimeType(MimeTypes.VIDEO_MP2T)
                .setSampleMimeType(MimeTypes.AUDIO_TRUEHD)
                .setChannelCount(if (eight > 0) eight else six)
                .setSampleRate(rate)
                .setLanguage(language)
                .build(),
        )
        hasFormat = true
    }

    private fun channels(speakers: Int): Int =
        SPEAKERS.indices.sumOf { if ((speakers ushr it) and 1 == 1) SPEAKERS[it] else 0 }

    private companion object {
        /** As much of a unit as holds the major sync and what it says of the stream. */
        const val HEAD = 12

        /** Units a device takes at a time. */
        const val ROW = 16

        /** How many speakers each bit of a channel assignment stands for. */
        val SPEAKERS = intArrayOf(2, 1, 1, 2, 2, 2, 2, 1, 1, 2, 2, 1, 1)
    }
}
