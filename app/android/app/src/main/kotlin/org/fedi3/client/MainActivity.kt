package org.fedi3.client

import android.net.ConnectivityManager
import android.os.Build
import android.view.WindowManager
import io.flutter.embedding.android.FlutterFragmentActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

// A FragmentActivity because the fingerprint prompt needs one.
class MainActivity : FlutterFragmentActivity() {
    private val channelName = "org.fedi3.client/keepalive"
    private val callChannelName = "org.fedi3.client/call"
    private val networkChannelName = "org.fedi3.client/network"
    private val privacyChannelName = "org.fedi3.client/privacy"
    private var videoCompressor: VideoCompressor? = null
    private var photoConverter: PhotoConverter? = null

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        videoCompressor = VideoCompressor(this, flutterEngine.dartExecutor.binaryMessenger)
        photoConverter = PhotoConverter(flutterEngine.dartExecutor.binaryMessenger)
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, channelName)
            .setMethodCallHandler { call, result ->
                when (call.method) {
                    "setEnabled" -> {
                        val enabled = call.argument<Boolean>("enabled") ?: false
                        val text = call.argument<String>("text")
                        KeepAliveService.setEnabled(this, enabled, text)
                        if (enabled && !hasWindowFocus()) {
                            KeepAliveService.start(this, text)
                        }
                        if (!enabled) KeepAliveService.stop(this)
                        result.success(enabled)
                    }
                    "isEnabled" -> result.success(KeepAliveService.isEnabled(this))
                    "isRunning" -> result.success(isServiceRunning())
                    "startScreenShare" -> {
                        // The projection can only be created while a
                        // mediaProjection foreground service is running.
                        ScreenShareService.start(this)
                        result.success(true)
                    }
                    "isScreenShareReady" ->
                        result.success(ScreenShareService.projectionReady)
                    "stopScreenShare" -> {
                        ScreenShareService.stop(this)
                        result.success(true)
                    }
                    else -> result.notImplemented()
                }
            }
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, networkChannelName)
            .setMethodCallHandler { call, result ->
                when (call.method) {
                    "isMetered" -> result.success(
                        getSystemService(ConnectivityManager::class.java)
                            ?.isActiveNetworkMetered ?: true
                    )
                    else -> result.notImplemented()
                }
            }
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, privacyChannelName)
            .setMethodCallHandler { call, result ->
                when (call.method) {
                    "hideInRecents" -> {
                        // Unlike FLAG_SECURE it leaves screenshots and screen
                        // sharing to the user.
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                            setRecentsScreenshotEnabled(call.argument<Boolean>("hidden") != true)
                        }
                        result.success(null)
                    }
                    else -> result.notImplemented()
                }
            }
        val calls = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, callChannelName)
        CallService.onHangUp = { calls.invokeMethod("hangUp", null) }
        calls.setMethodCallHandler { call, result ->
            when (call.method) {
                "start" -> {
                    val video = call.argument<Boolean>("video") ?: false
                    CallService.start(
                        this,
                        title = call.argument<String>("title") ?: "Fedi3",
                        text = call.argument<String>("text") ?: "",
                        hangUp = call.argument<String>("hangUp") ?: "",
                        video = video,
                        nearEar = call.argument<Boolean>("nearEar") ?: false
                    )
                    keepScreenOn(video)
                    result.success(null)
                }
                "stop" -> {
                    CallService.stop(this)
                    keepScreenOn(false)
                    result.success(null)
                }
                else -> result.notImplemented()
            }
        }
    }

    /** Nobody touches the phone during a video call. */
    private fun keepScreenOn(on: Boolean) {
        val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
        if (on) window.addFlags(flag) else window.clearFlags(flag)
    }

    override fun cleanUpFlutterEngine(flutterEngine: FlutterEngine) {
        // The call lives in this engine and ends with it.
        CallService.onHangUp = null
        CallService.stop(this)
        videoCompressor?.dispose()
        videoCompressor = null
        photoConverter?.dispose()
        photoConverter = null
        super.cleanUpFlutterEngine(flutterEngine)
    }

    override fun onStart() {
        super.onStart()
        // The UI is visible again: the activity's engine already delivers
        // notifications, so the keep-alive service is not needed.
        KeepAliveService.stop(this)
    }

    override fun onPause() {
        // Start the foreground service while the app is still foreground, so
        // the five second startForeground window cannot be lost behind a slow
        // Flutter engine teardown in onStop.
        if (KeepAliveService.isEnabled(this)) {
            KeepAliveService.start(this, null)
        }
        super.onPause()
    }

    override fun onStop() {
        // Safety net when onPause was skipped (for example during a fast task
        // switch); starting an already running service is harmless.
        if (KeepAliveService.isEnabled(this)) {
            KeepAliveService.start(this, null)
        }
        super.onStop()
    }

    private fun isServiceRunning(): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val manager = getSystemService(android.app.ActivityManager::class.java)
            manager.getRunningServices(Int.MAX_VALUE).forEach { service ->
                if (service.service.className == KeepAliveService::class.java.name) return true
            }
        }
        return false
    }
}
