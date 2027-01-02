package org.fedi3.client

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Network
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.util.Log

import io.flutter.FlutterInjector
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.embedding.engine.dart.DartExecutor
import io.flutter.plugin.common.MethodChannel

/**
 * Brings new activity to the user while the UI is in the background.
 *
 * On a phone that push wakes up (see [PushWake]) it runs for the time it takes to
 * fetch and show the news. On the others it stays and waits for them by itself.
 *
 * The service hosts its own headless Flutter engine that runs the
 * `backgroundMain` entrypoint. That entrypoint is push-only: it keeps a request
 * open at the relay and starts the local core only when there is something to
 * deliver, stopping it again after a quiet period. No core and no P2P swarm
 * stay alive while the phone is idle. Measured idle cost is about 16 MB of
 * additional PSS and well under 1% of one core.
 */
class KeepAliveService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    private var engine: FlutterEngine? = null
    private var channel: MethodChannel? = null
    private var networkCallback: ConnectivityManager.NetworkCallback? = null
    private var wakeLock: PowerManager.WakeLock? = null

    private fun ensureEngine() {
        if (engine != null) return
        val loader = FlutterInjector.instance().flutterLoader()
        loader.startInitialization(applicationContext)
        loader.ensureInitializationComplete(applicationContext, null)
        // FlutterEngine registers generated plugins itself; registering them a
        // second time replaced plugin instances and made flutter_secure_storage
        // lose its Keystore key in the headless engine.
        val flutterEngine = FlutterEngine(applicationContext)
        val entrypoint = DartExecutor.DartEntrypoint(
            loader.findAppBundlePath(),
            "backgroundMain"
        )
        val channel = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, CHANNEL_NAME)
        channel.setMethodCallHandler { call, result ->
            when (call.method) {
                "hold" -> {
                    wakeLock?.acquire(call.argument<Number>("ms")?.toLong() ?: 0L)
                    result.success(null)
                }
                "release" -> {
                    releaseWakeLock()
                    result.success(null)
                }
                // Asked when there is nothing left to do: with push the phone is
                // woken up again, without it the service has to stay. It is of no use
                // to a user who turned the notifications off.
                "finish" -> {
                    val stops = call.argument<Boolean>("silent") == true ||
                        PushWake.works(this)
                    if (stops) stopSelf()
                    result.success(stops)
                }
                else -> result.notImplemented()
            }
        }
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, CALL_CHANNEL_NAME)
            .setMethodCallHandler { call, result ->
                if (call.method == "expectOnLock") {
                    MainActivity.expectCall()
                    result.success(null)
                } else {
                    result.notImplemented()
                }
            }
        DeviceKey.listen(this, flutterEngine.dartExecutor.binaryMessenger)
        flutterEngine.dartExecutor.executeDartEntrypoint(entrypoint)
        engine = flutterEngine
        this.channel = channel
        watchNetwork(channel)
    }

    /** The request that waits for news is lost when the phone changes network. */
    private fun watchNetwork(channel: MethodChannel) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.N) return
        val main = Handler(Looper.getMainLooper())
        var current: Network? = null
        val callback = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                val changed = current != null && current != network
                current = network
                if (!changed) return
                main.post { if (engine != null) channel.invokeMethod("networkChanged", null) }
            }
        }
        getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(callback)
        networkCallback = callback
    }

    private fun releaseWakeLock() {
        wakeLock?.let { if (it.isHeld) it.release() }
    }

    override fun onCreate() {
        super.onCreate()
        wakeLock = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "fedi3:delivery")
            .apply { setReferenceCounted(false) }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "Background sync",
                NotificationManager.IMPORTANCE_LOW
            )
            channel.setShowBadge(false)
            channel.description = "Checks for new activity and wakes Fedi3 when needed"
            getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        }
        // Android gives startForegroundService() a five second window. Enter the
        // foreground from onCreate, before onStartCommand and before the headless
        // Flutter engine is created, so a busy main thread cannot miss the window.
        startForegroundNotification(prefs(this).getString(KEY_TEXT, null))
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val text = intent?.getStringExtra(EXTRA_TEXT) ?: prefs(this).getString(KEY_TEXT, null)
        if (text != null) {
            prefs(this).edit().putString(KEY_TEXT, text).apply()
        }
        startForegroundNotification(text)
        val running = engine != null
        if (intent?.getBooleanExtra(EXTRA_WAKE, false) == true) {
            // The phone may sleep again as soon as the push is delivered.
            wakeLock?.acquire(WAKE_MS)
            // A request left open while the phone slept may be a dead one.
            if (running) channel?.invokeMethod("wake", null)
        }
        ensureEngine()
        return START_STICKY
    }

    private fun startForegroundNotification(text: String?) {
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            Notification.Builder(this)
        }
        val openAppIntent = Intent(this, MainActivity::class.java).apply {
            // singleTask in the manifest plus CLEAR_TOP keeps one Fedi3 task:
            // the notification must not spawn a second activity whose core
            // would start from scratch and appear offline.
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or
                Intent.FLAG_ACTIVITY_CLEAR_TOP or
                Intent.FLAG_ACTIVITY_SINGLE_TOP
        }
        val openApp = PendingIntent.getActivity(
            this,
            0,
            openAppIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        val notification: Notification = builder
            .setContentTitle("Fedi3")
            .setContentText(text ?: defaultText())
            .setSmallIcon(android.R.drawable.stat_notify_sync)
            .setOngoing(true)
            .setContentIntent(openApp)
            .build()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            // Android 15 caps dataSync foreground services at six hours per day;
            // remoteMessaging has no such limit and matches what this service does.
            startForeground(
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_REMOTE_MESSAGING
            )
        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    override fun onDestroy() {
        networkCallback?.let {
            getSystemService(ConnectivityManager::class.java).unregisterNetworkCallback(it)
        }
        networkCallback = null
        engine?.destroy()
        engine = null
        channel = null
        releaseWakeLock()
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL_ID = "fedi3_keepalive"
        private const val CHANNEL_NAME = "org.fedi3.client/background"
        private const val CALL_CHANNEL_NAME = "org.fedi3.client/call"
        private const val NOTIFICATION_ID = 1003
        private const val PREFS = "fedi3_keepalive"
        private const val KEY_ENABLED = "enabled"
        private const val KEY_TEXT = "text"
        const val EXTRA_TEXT = "text"
        private const val EXTRA_WAKE = "wake"
        private const val WAKE_MS = 30_000L
        private const val TAG = "KeepAliveService"

        /**
         * The service is on from the first start, before the app has passed its text:
         * the same words as `backgroundServiceNotificationBody`, in the language of the phone.
         */
        private fun defaultText(): String =
            if (java.util.Locale.getDefault().language == "it") "Controllo nuove attività"
            else "Checking for new activity"

        private fun prefs(context: Context) =
            context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

        /** Defaults to enabled: notifications are the point of the service. */
        fun isEnabled(context: Context): Boolean =
            prefs(context).getBoolean(KEY_ENABLED, true)

        fun setEnabled(context: Context, enabled: Boolean, text: String?) {
            prefs(context).edit().putBoolean(KEY_ENABLED, enabled).apply()
            if (text != null) {
                prefs(context).edit().putString(KEY_TEXT, text).apply()
            }
        }

        fun start(context: Context, text: String?) {
            val intent = Intent(context, KeepAliveService::class.java).putExtra(EXTRA_TEXT, text)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        }

        /** Something is waiting at the relay. */
        fun wake(context: Context) {
            if (!isEnabled(context) || MainActivity.inFront) return
            val intent = Intent(context, KeepAliveService::class.java).putExtra(EXTRA_WAKE, true)
            try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
            } catch (error: IllegalStateException) {
                // Android refuses it to an app with battery limits when Google did not
                // deliver the push as urgent. The next one or the app fetches the news.
                Log.w(TAG, "Not allowed to start in the background", error)
            }
        }

        fun stop(context: Context) {
            context.stopService(Intent(context, KeepAliveService::class.java))
        }
    }
}
