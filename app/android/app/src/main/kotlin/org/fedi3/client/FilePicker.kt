package org.fedi3.client

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import androidx.activity.result.contract.ActivityResultContract
import androidx.fragment.app.FragmentActivity
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.util.UUID
import kotlin.concurrent.thread

/**
 * Lets the user choose files with the page of the system. The Dart side is
 * `app/lib/services/android_file_picker.dart`.
 *
 * A file can come from another app, such as a cloud drive, which may need to download it and
 * may fail in any way. It is therefore copied away from the main thread, and whatever goes wrong
 * is an answer for the Dart side: an exception here would close the app.
 */
class FilePicker(private val activity: FragmentActivity) {
    private val main = Handler(Looper.getMainLooper())
    private var channel: MethodChannel? = null
    private var pending: MethodChannel.Result? = null

    // Android wants this registered before the activity starts.
    private val page = activity.registerForActivityResult(OpenFiles()) { onChosen(it) }

    fun listen(messenger: BinaryMessenger) {
        channel = MethodChannel(messenger, "org.fedi3.client/files").apply {
            setMethodCallHandler { call, result ->
                if (call.method != "open") {
                    result.notImplemented()
                } else if (pending != null) {
                    result.error("busy", "a file is already being chosen", null)
                } else {
                    open(
                        mimeTypes(
                            call.argument<List<String>>("mimeTypes").orEmpty(),
                            call.argument<List<String>>("extensions").orEmpty(),
                        ),
                        call.argument<Boolean>("multiple") == true,
                        result,
                    )
                }
            }
        }
    }

    fun dispose() {
        channel?.setMethodCallHandler(null)
        channel = null
        pending = null
    }

    private fun open(types: List<String>, multiple: Boolean, result: MethodChannel.Result) {
        pending = result
        try {
            page.launch(Request(types, multiple))
        } catch (e: ActivityNotFoundException) {
            pending = null
            result.error("unavailable", e.message, null)
        }
    }

    private fun onChosen(uris: List<Uri>) {
        val result = pending ?: return
        pending = null
        if (uris.isEmpty()) {
            result.success(emptyList<Any>())
            return
        }
        channel?.invokeMethod("reading", null)
        val context = activity.applicationContext
        thread(name = "file-picker") {
            clearOld(context)
            val files = uris.map { read(context, it) }
            main.post { result.success(files) }
        }
    }

    private fun mimeTypes(types: List<String>, extensions: List<String>): List<String> {
        val known = MimeTypeMap.getSingleton()
        return (types + extensions.mapNotNull { known.getMimeTypeFromExtension(it) }).distinct()
    }

    private class Request(val types: List<String>, val multiple: Boolean)

    private class OpenFiles : ActivityResultContract<Request, List<Uri>>() {
        override fun createIntent(context: Context, input: Request): Intent =
            Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, input.multiple)
                .setType(input.types.singleOrNull() ?: "*/*")
                .apply {
                    if (input.types.size > 1) {
                        putExtra(Intent.EXTRA_MIME_TYPES, input.types.toTypedArray())
                    }
                }

        override fun parseResult(resultCode: Int, intent: Intent?): List<Uri> {
            if (resultCode != Activity.RESULT_OK || intent == null) return emptyList()
            val many = intent.clipData?.let { clip ->
                (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri }
            }
            return if (many.isNullOrEmpty()) listOfNotNull(intent.data) else many
        }
    }

    companion object {
        /** The app keeps a file in memory while it prepares it. */
        private const val MAX_BYTES = 300L * 1024 * 1024
        private const val KEPT_MS = 24 * 60 * 60 * 1000L

        private class TooLarge : Exception("over $MAX_BYTES bytes")

        private fun folder(context: Context) = File(context.cacheDir, "picked")

        /** A copy of an earlier choice is of no use once it was sent. */
        private fun clearOld(context: Context) {
            val limit = System.currentTimeMillis() - KEPT_MS
            runCatching {
                folder(context).listFiles()
                    ?.filter { it.lastModified() < limit }
                    ?.forEach { it.deleteRecursively() }
            }
        }

        /** The copy of a file, or why there is none. Never throws. */
        internal fun read(context: Context, uri: Uri, maxBytes: Long = MAX_BYTES): Map<String, String?> {
            val resolver = context.contentResolver
            var name = "file"
            var copy: File? = null
            return try {
                val type = runCatching { resolver.getType(uri) }.getOrNull()
                name = fileName(runCatching { displayName(resolver, uri) }.getOrNull(), type)
                val dir = File(folder(context), UUID.randomUUID().toString())
                copy = dir
                check(dir.mkdirs()) { "no room for a copy" }
                val file = File(dir, name)
                val input = resolver.openInputStream(uri) ?: error("the file has no content")
                input.use { from ->
                    file.outputStream().use { to ->
                        val buffer = ByteArray(64 * 1024)
                        var total = 0L
                        while (true) {
                            val count = from.read(buffer)
                            if (count < 0) break
                            total += count
                            if (total > maxBytes) throw TooLarge()
                            to.write(buffer, 0, count)
                        }
                    }
                }
                mapOf("path" to file.path, "name" to name, "mimeType" to type)
            } catch (e: Throwable) {
                // Everything: the other app can hand over any exception.
                copy?.deleteRecursively()
                mapOf(
                    "name" to name,
                    "error" to if (e is TooLarge) "tooLarge" else "unreadable",
                    "detail" to e.toString(),
                )
            }
        }

        private fun displayName(resolver: ContentResolver, uri: Uri): String? =
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
                if (it.moveToFirst()) it.getString(0) else null
            }

        /** A name that is safe as a file and, when possible, tells the type. */
        private fun fileName(given: String?, type: String?): String {
            val clean = given.orEmpty().substringAfterLast('/')
                .filterNot { it.isISOControl() }.trim().trimStart('.')
            val extension = clean.substringAfterLast('.', "").takeIf { it.length in 1..10 }
            val stem = clean.removeSuffix(".$extension").take(60).ifEmpty { "file" }
            val end = extension ?: MimeTypeMap.getSingleton().getExtensionFromMimeType(type)
            return if (end == null) stem else "$stem.$end"
        }
    }
}
