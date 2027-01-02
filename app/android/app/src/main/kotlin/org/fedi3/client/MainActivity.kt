package org.fedi3.client

import android.app.NotificationManager
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.provider.Settings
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
    private val overLock = CallOverLock(this)
    private val documentSaver = DocumentSaver(this)
    private val filePicker = FilePicker(this)
    private val main = Handler(Looper.getMainLooper())
    private val stopKeepAlive = Runnable { KeepAliveService.stop(this) }
    private var resumed = false
    private var inCall = false
    private var openedByCallAt: Long? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        current = this
        if (savedInstanceState == null) onOpenedBy(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        onOpenedBy(intent)
    }

    override fun onDestroy() {
        if (current === this) {
            current = null
            inFront = false
        }
        main.removeCallbacks(stopKeepAlive)
        overLock.dispose()
        super.onDestroy()
    }

    /** The notification of a call opens the app by itself on a locked phone. */
    private fun onOpenedBy(intent: Intent?) {
        val again = (intent?.flags ?: 0) and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
        if (!again && intent?.action == "SELECT_NOTIFICATION" &&
            intent.getIntExtra("notificationId", 0) == CALL_NOTIFICATION_ID
        ) {
            openedByCallAt = SystemClock.elapsedRealtime()
            expectCall()
        }
    }

    private fun expectCall() {
        // The page of the call in progress must not be covered by another one.
        if (!inCall) overLock.expect()
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        videoCompressor = VideoCompressor(this, flutterEngine.dartExecutor.binaryMessenger)
        photoConverter = PhotoConverter(flutterEngine.dartExecutor.binaryMessenger)
        documentSaver.listen(flutterEngine.dartExecutor.binaryMessenger)
        filePicker.listen(flutterEngine.dartExecutor.binaryMessenger)
        DeviceKey.listen(this, flutterEngine.dartExecutor.binaryMessenger)
        PushWake.listen(this, flutterEngine.dartExecutor.binaryMessenger)
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, channelName)
            .setMethodCallHandler { call, result ->
                when (call.method) {
                    "setEnabled" -> {
                        val enabled = call.argument<Boolean>("enabled") ?: false
                        val text = call.argument<String>("text")
                        KeepAliveService.setEnabled(this, enabled, text)
                        if (enabled && !resumed) {
                            KeepAliveService.start(this, text)
                        }
                        if (!enabled) KeepAliveService.stop(this)
                        result.success(enabled)
                    }
                    "stopNow" -> {
                        // The account changed: the engine of the service still
                        // holds the previous one. onPause starts a fresh one.
                        main.removeCallbacks(stopKeepAlive)
                        KeepAliveService.stop(this)
                        result.success(null)
                    }
                    "isEnabled" -> result.success(KeepAliveService.isEnabled(this))
                    "isRunning" -> result.success(isServiceRunning())
                    "limits" -> result.success(limits())
                    "liftLimit" -> {
                        liftLimit(call.arguments as? String)
                        result.success(null)
                    }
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
                    inCall = true
                    keepScreenOn(video)
                    result.success(null)
                }
                "stop" -> {
                    CallService.stop(this)
                    inCall = false
                    keepScreenOn(false)
                    result.success(null)
                }
                "expectOnLock" -> {
                    expectCall()
                    result.success(null)
                }
                "comesNow" -> result.success(
                    openedByCallAt?.let { SystemClock.elapsedRealtime() - it < CALL_COMES_MS }
                        ?: false
                )
                "showOnLock" -> {
                    openedByCallAt = null
                    overLock.show()
                    result.success(null)
                }
                "hideOnLock" -> {
                    overLock.hide()
                    result.success(null)
                }
                "leaveLock" -> {
                    overLock.leave()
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
        PushWake.stopListening(flutterEngine.dartExecutor.binaryMessenger)
        videoCompressor?.dispose()
        videoCompressor = null
        photoConverter?.dispose()
        photoConverter = null
        filePicker.dispose()
        super.cleanUpFlutterEngine(flutterEngine)
    }

    override fun onResume() {
        super.onResume()
        resumed = true
        inFront = true
        // The UI is visible again: the activity's engine already delivers
        // notifications, so the keep-alive service is not needed. Under the
        // lock screen Android can resume and pause the activity at once: the
        // service must not start from scratch each time.
        main.removeCallbacks(stopKeepAlive)
        main.postDelayed(stopKeepAlive, STAYS_OPEN_MS)
    }

    override fun onPause() {
        // Start the foreground service while the app is still foreground, so
        // the five second startForeground window cannot be lost behind a slow
        // Flutter engine teardown in onStop.
        resumed = false
        inFront = false
        startKeepAlive()
        super.onPause()
    }

    override fun onStop() {
        // Safety net when onPause was skipped (for example during a fast task
        // switch); starting an already running service is harmless.
        startKeepAlive()
        super.onStop()
    }

    private fun startKeepAlive() {
        main.removeCallbacks(stopKeepAlive)
        if (KeepAliveService.isEnabled(this)) KeepAliveService.start(this, null)
    }

    /** What keeps calls and messages from the user while the app is closed. */
    private fun limits(): List<String> = buildList {
        val power = getSystemService(PowerManager::class.java)
        if (!getSystemService(NotificationManager::class.java).areNotificationsEnabled()) {
            add("notifications")
        }
        if (!power.isIgnoringBatteryOptimizations(packageName)) add("battery")
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE &&
            !getSystemService(NotificationManager::class.java).canUseFullScreenIntent()
        ) {
            add("fullScreen")
        }
    }

    /** Opens the page of the system where the user lifts the limit [name]. */
    private fun liftLimit(name: String?) {
        val app = Uri.parse("package:$packageName")
        val page = when {
            name == "notifications" && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O ->
                Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                    .putExtra(Settings.EXTRA_APP_PACKAGE, packageName)
            name == "notifications" -> Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, app)
            name == "battery" ->
                Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, app)
            name == "fullScreen" &&
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE ->
                Intent(Settings.ACTION_MANAGE_APP_USE_FULL_SCREEN_INTENT, app)
            else -> return
        }
        try {
            startActivity(page)
        } catch (_: ActivityNotFoundException) {
            // Some phones lack the page: this one leads to all of them.
            startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, app))
        }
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

    companion object {
        /** The notification of an incoming call, see NotificationService in Dart. */
        private const val CALL_NOTIFICATION_ID = 1004
        private const val STAYS_OPEN_MS = 1_500L
        private const val CALL_COMES_MS = 10_000L
        private var current: MainActivity? = null

        /** The interface is in view and hears of news by itself. */
        var inFront = false
            private set

        /**
         * A call reached the service while the activity is hidden. Android does
         * not deliver an intent to an activity that may not appear, so it must
         * be allowed to before the notification opens it.
         */
        fun expectCall() {
            current?.expectCall()
        }
    }
}
