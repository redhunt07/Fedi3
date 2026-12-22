package org.fedi3.client

import android.graphics.Bitmap
import android.graphics.ColorSpace
import android.graphics.ImageDecoder
import android.os.Build
import android.os.Handler
import android.os.Looper
import androidx.annotation.RequiresApi
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import kotlin.concurrent.thread
import kotlin.math.max

/**
 * Converts HEIC and AVIF photos, which many browsers and platforms cannot show, to JPEG.
 * The Dart side is `app/lib/services/photo_converter.dart`.
 */
class PhotoConverter(messenger: BinaryMessenger) {
    private val channel = MethodChannel(messenger, "org.fedi3.client/photo")
    private val main = Handler(Looper.getMainLooper())

    init {
        channel.setMethodCallHandler { call, result ->
            if (call.method != "toJpeg") return@setMethodCallHandler result.notImplemented()
            val bytes = call.argument<ByteArray>("bytes")!!
            val maxEdge = call.argument<Int>("maxEdge")!!
            thread(name = "photo-converter") {
                // Null when this phone cannot read the photo, or runs out of memory.
                val jpeg = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                    runCatching { toJpeg(bytes, maxEdge) }.getOrNull()
                } else {
                    null
                }
                main.post { result.success(jpeg) }
            }
        }
    }

    fun dispose() = channel.setMethodCallHandler(null)

    @RequiresApi(Build.VERSION_CODES.P)
    private fun toJpeg(bytes: ByteArray, maxEdge: Int): ByteArray? {
        val source = ImageDecoder.createSource(ByteBuffer.wrap(bytes))
        // The decoder also applies the rotation written in the file.
        val bitmap = ImageDecoder.decodeBitmap(source) { decoder, info, _ ->
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            decoder.setTargetColorSpace(ColorSpace.get(ColorSpace.Named.SRGB))
            val edge = max(info.size.width, info.size.height)
            if (edge > maxEdge) {
                val scale = maxEdge.toDouble() / edge
                decoder.setTargetSize(
                    max(1, (info.size.width * scale).toInt()),
                    max(1, (info.size.height * scale).toInt()),
                )
            }
        }
        try {
            // JPEG has no transparency.
            if (bitmap.hasAlpha()) return null
            val out = ByteArrayOutputStream()
            // The core compresses it once more, at the quality the user chose.
            return if (bitmap.compress(Bitmap.CompressFormat.JPEG, 95, out)) out.toByteArray() else null
        } finally {
            bitmap.recycle()
        }
    }
}
