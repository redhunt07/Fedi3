package org.fedi3.client

import android.content.ActivityNotFoundException
import android.net.Uri
import android.os.Handler
import android.os.Looper
import androidx.activity.result.contract.ActivityResultContracts
import androidx.fragment.app.FragmentActivity
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel
import kotlin.concurrent.thread

/** Writes a JSON file where the user chooses, with the page of the system. */
class DocumentSaver(private val activity: FragmentActivity) {
    private val main = Handler(Looper.getMainLooper())
    private var text = ""
    private var pending: MethodChannel.Result? = null

    // Android wants this registered before the activity starts.
    private val page = activity.registerForActivityResult(
        ActivityResultContracts.CreateDocument("application/json")
    ) { uri -> onChosen(uri) }

    fun listen(messenger: BinaryMessenger) {
        MethodChannel(messenger, "org.fedi3.client/document")
            .setMethodCallHandler { call, result ->
                if (call.method != "save") {
                    result.notImplemented()
                } else if (pending != null) {
                    result.error("busy", "a file is already being saved", null)
                } else {
                    text = call.argument<String>("text") ?: ""
                    pending = result
                    try {
                        page.launch(call.argument<String>("name") ?: "fedi3.json")
                    } catch (e: ActivityNotFoundException) {
                        pending = null
                        text = ""
                        result.error("unavailable", e.message, null)
                    }
                }
            }
    }

    private fun onChosen(uri: Uri?) {
        val result = pending ?: return
        val content = text
        pending = null
        text = ""
        if (uri == null) {
            result.success(false)
            return
        }
        // The place can be a cloud drive, too slow for the main thread.
        thread {
            val failure = runCatching {
                val out = activity.contentResolver.openOutputStream(uri, "wt")
                    ?: error("cannot open the file")
                out.use { it.write(content.toByteArray()) }
            }.exceptionOrNull()
            main.post {
                if (failure == null) {
                    result.success(true)
                } else {
                    result.error("write", failure.message, null)
                }
            }
        }
    }
}
