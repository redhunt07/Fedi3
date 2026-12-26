package org.fedi3.client

import android.content.Context
import android.media.MediaExtractor
import android.media.MediaFormat
import android.net.Uri
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.Effect
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.effect.FrameDropEffect
import androidx.media3.effect.Presentation
import androidx.media3.transformer.Composition
import androidx.media3.transformer.DefaultEncoderFactory
import androidx.media3.transformer.EditedMediaItem
import androidx.media3.transformer.EditedMediaItemSequence
import androidx.media3.transformer.Effects
import androidx.media3.transformer.ExportException
import androidx.media3.transformer.ExportResult
import androidx.media3.transformer.ProgressHolder
import androidx.media3.transformer.Transformer
import androidx.media3.transformer.VideoEncoderSettings
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.File
import kotlin.concurrent.thread
import kotlin.math.max
import kotlin.math.min

/**
 * Converts a video to H.264 and AAC in MP4 with the hardware codecs of the phone, before
 * it is encrypted or uploaded. The Dart side is `app/lib/services/video_compressor.dart`.
 */
@OptIn(UnstableApi::class)
class VideoCompressor(context: Context, messenger: BinaryMessenger) {
    private val context = context.applicationContext
    private val channel = MethodChannel(messenger, "org.fedi3.client/video")
    private val main = Handler(Looper.getMainLooper())
    private val running = mutableSetOf<Transformer>()

    init {
        channel.setMethodCallHandler { call, result ->
            if (call.method == "compress") compress(call, result) else result.notImplemented()
        }
    }

    /** Stops the work in progress when the app interface goes away. */
    fun dispose() {
        channel.setMethodCallHandler(null)
        running.forEach { it.cancel() }
        running.clear()
    }

    private class Source(
        val shortSide: Int,
        val frameRate: Int,
        val seconds: Double,
        val bitrate: Double,
        /** Already in the format every platform plays. */
        val compatible: Boolean,
    )

    /** Answers true when `output` was written, false when the video is fine as it is. */
    private fun compress(call: MethodCall, result: MethodChannel.Result) {
        val input = File(call.argument<String>("input")!!)
        val output = File(call.argument<String>("output")!!)
        val shortSide = call.argument<Int>("shortSide")!!
        val bitrate = call.argument<Int>("bitrate")!!
        val maxBytes = call.argument<Int>("maxBytes")!!
        thread(name = "video-probe") {
            val probed = runCatching { probe(input) }
            main.post {
                probed.onFailure { result.error("unreadable", it.message, null) }
                    .onSuccess { source ->
                        // A reported failure keeps the original file; an exception here would
                        // close the app.
                        try {
                            start(source, input, output, shortSide, bitrate, maxBytes, result)
                        } catch (e: RuntimeException) {
                            result.error("failed", e.message, null)
                        }
                    }
            }
        }
    }

    private fun start(
        source: Source,
        input: File,
        output: File,
        shortSide: Int,
        bitrate: Int,
        maxBytes: Int,
        result: MethodChannel.Result,
    ) {
        // Smaller pictures need fewer bits.
        val scale = min(1.0, source.shortSide.toDouble() / shortSide)
        val wanted = max(MIN_BITRATE.toDouble(), bitrate * scale * scale)
        if (source.compatible && source.shortSide <= shortSide &&
            source.bitrate <= wanted * 1.25 + AUDIO_BITRATE && input.length() <= maxBytes
        ) {
            result.success(false)
            return
        }
        // Long videos get fewer bits so that they fit the upload limit.
        val fitting = maxBytes * 0.9 * 8 / source.seconds - AUDIO_BITRATE
        if (fitting < MIN_BITRATE) {
            result.error("too_long", null, null)
            return
        }

        val effects = mutableListOf<Effect>()
        if (source.frameRate > 35) {
            effects += FrameDropEffect.createDefaultFrameDropEffect(30f)
        }
        if (source.shortSide > shortSide) {
            effects += Presentation.createForShortSide(shortSide)
        }
        val item = EditedMediaItem.Builder(MediaItem.fromUri(Uri.fromFile(input)))
            .setEffects(Effects(emptyList(), effects))
            .build()
        // HDR shows washed-out colors on most other devices and platforms.
        val composition = Composition.Builder(EditedMediaItemSequence.Builder(item).build())
            .setHdrMode(Composition.HDR_MODE_TONE_MAP_HDR_TO_SDR_USING_OPEN_GL)
            .build()
        val encoder = DefaultEncoderFactory.Builder(context)
            .setRequestedVideoEncoderSettings(
                VideoEncoderSettings.Builder().setBitrate(min(wanted, fitting).toInt()).build(),
            )
            .build()
        lateinit var transformer: Transformer
        transformer = Transformer.Builder(context)
            .setVideoMimeType(MimeTypes.VIDEO_H264)
            .setAudioMimeType(MimeTypes.AUDIO_AAC)
            .setEncoderFactory(encoder)
            // Without a rotation flag: players that cannot rotate show the video correctly.
            .setPortraitEncodingEnabled(true)
            .addListener(object : Transformer.Listener {
                override fun onCompleted(composition: Composition, exportResult: ExportResult) {
                    running -= transformer
                    result.success(
                        !source.compatible || output.length() < input.length(),
                    )
                }

                override fun onError(
                    composition: Composition,
                    exportResult: ExportResult,
                    exportException: ExportException,
                ) {
                    running -= transformer
                    result.error("failed", exportException.errorCodeName, null)
                }
            })
            .build()
        transformer.start(composition, output.path)
        running += transformer
        reportProgress(transformer)
    }

    private fun reportProgress(transformer: Transformer) {
        if (transformer !in running) return
        val holder = ProgressHolder()
        if (transformer.getProgress(holder) == Transformer.PROGRESS_STATE_AVAILABLE) {
            channel.invokeMethod("progress", holder.progress)
        }
        main.postDelayed({ reportProgress(transformer) }, 250)
    }

    private fun probe(file: File): Source {
        val extractor = MediaExtractor()
        try {
            extractor.setDataSource(file.path)
            val tracks = (0 until extractor.trackCount).map(extractor::getTrackFormat)
            fun MediaFormat.mime() = getString(MediaFormat.KEY_MIME).orEmpty()
            fun MediaFormat.int(key: String) = if (containsKey(key)) getInteger(key) else 0
            val video = tracks.first { it.mime().startsWith("video/") }
            val audio = tracks.firstOrNull { it.mime().startsWith("audio/") }
            val width = video.getInteger(MediaFormat.KEY_WIDTH)
            val height = video.getInteger(MediaFormat.KEY_HEIGHT)
            val seconds = max(0.1, video.getLong(MediaFormat.KEY_DURATION) / 1e6)
            val brand = file.inputStream().use { stream ->
                ByteArray(12).let { String(it, 0, max(0, stream.read(it)), Charsets.ISO_8859_1) }
            }
            return Source(
                shortSide = min(width, height),
                frameRate = video.int(MediaFormat.KEY_FRAME_RATE),
                seconds = seconds,
                bitrate = file.length() * 8 / seconds,
                compatible = video.mime() == MediaFormat.MIMETYPE_VIDEO_AVC &&
                    (audio == null || audio.mime() == MediaFormat.MIMETYPE_AUDIO_AAC) &&
                    brand.drop(4).startsWith("ftyp") && !brand.endsWith("qt  "),
            )
        } finally {
            extractor.release()
        }
    }

    private companion object {
        const val AUDIO_BITRATE = 128_000
        const val MIN_BITRATE = 700_000
    }
}
