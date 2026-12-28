package org.fedi3.client

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Person
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log

/**
 * Keeps a call going while the app is not on the screen.
 *
 * Android silences the microphone and stops the camera of an app in the
 * background unless a foreground service of those types runs. The service also
 * turns the screen off while the phone is held to the ear, and shows the call
 * in the notifications with a button to hang up.
 */
class CallService : Service() {
    private var proximity: PowerManager.WakeLock? = null
    private var awake: PowerManager.WakeLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "Ongoing call",
                NotificationManager.IMPORTANCE_DEFAULT
            )
            channel.setSound(null, null)
            channel.setShowBadge(false)
            getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        }
        val power = getSystemService(PowerManager::class.java)
        // The network and the audio go on with the screen off.
        awake = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "fedi3:call").apply {
            setReferenceCounted(false)
            acquire(MAX_CALL_MS)
        }
        if (power.isWakeLockLevelSupported(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK)) {
            proximity = power.newWakeLock(
                PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK, "fedi3:ear"
            ).apply { setReferenceCounted(false) }
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_HANG_UP) {
            onHangUp?.invoke()
            return START_NOT_STICKY
        }
        val video = intent?.getBooleanExtra(EXTRA_VIDEO, false) ?: false
        enterForeground(notification(intent), video)
        if (intent?.getBooleanExtra(EXTRA_NEAR_EAR, false) == true) {
            proximity?.acquire(MAX_CALL_MS)
        } else {
            proximity?.release(PowerManager.RELEASE_FLAG_WAIT_FOR_NO_PROXIMITY)
        }
        return START_NOT_STICKY
    }

    private fun notification(intent: Intent?): Notification {
        val title = intent?.getStringExtra(EXTRA_TITLE) ?: "Fedi3"
        val hangUpLabel = intent?.getStringExtra(EXTRA_HANG_UP) ?: "End call"
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val open = PendingIntent.getActivity(
            this, 0,
            Intent(this, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            flags
        )
        val hangUp = PendingIntent.getService(
            this, 1, Intent(this, CallService::class.java).setAction(ACTION_HANG_UP), flags
        )
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }
        builder
            .setContentTitle(title)
            .setContentText(intent?.getStringExtra(EXTRA_TEXT))
            .setSmallIcon(R.drawable.ic_notification)
            .setCategory(Notification.CATEGORY_CALL)
            .setOngoing(true)
            .setContentIntent(open)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val person = Person.Builder().setName(title).setImportant(true).build()
            builder.style = Notification.CallStyle.forOngoingCall(person, hangUp)
        } else {
            @Suppress("DEPRECATION")
            builder.addAction(
                Notification.Action.Builder(
                    android.R.drawable.ic_menu_close_clear_cancel, hangUpLabel, hangUp
                ).build()
            )
        }
        return builder.build()
    }

    private fun granted(permission: String) =
        checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    private fun enterForeground(notification: Notification, video: Boolean) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            // The microphone type exists since Android 11, and before it a
            // service without a type keeps the microphone.
            startForeground(NOTIFICATION_ID, notification)
            return
        }
        // Android refuses a type whose permission the user did not give.
        var types = 0
        if (granted(Manifest.permission.RECORD_AUDIO)) {
            types = types or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
        }
        if (video && granted(Manifest.permission.CAMERA)) {
            types = types or ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA
        }
        if (types == 0) types = ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
        try {
            startForeground(NOTIFICATION_ID, notification, types)
        } catch (error: RuntimeException) {
            // In the background Android refuses the microphone and the camera.
            // The call was answered in the foreground, so this is a late
            // change: the types that the service has already stay.
            Log.w("Fedi3", "Call service type refused", error)
            if (!inForeground) {
                startForeground(
                    NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
                )
            }
        }
        inForeground = true
    }

    private var inForeground = false

    /** The user swiped the app away: nobody is left to answer for the call. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        onHangUp?.invoke()
        stopSelf()
    }

    override fun onDestroy() {
        proximity?.release()
        awake?.release()
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL_ID = "fedi3_ongoing_call"
        private const val NOTIFICATION_ID = 1005
        private const val ACTION_HANG_UP = "org.fedi3.client.HANG_UP"
        private const val EXTRA_TITLE = "title"
        private const val EXTRA_TEXT = "text"
        private const val EXTRA_HANG_UP = "hangUp"
        private const val EXTRA_VIDEO = "video"
        private const val EXTRA_NEAR_EAR = "nearEar"

        /** A lock that is never released must not empty the battery. */
        private const val MAX_CALL_MS = 12 * 60 * 60 * 1000L

        /** Set by the activity that shows the call. */
        var onHangUp: (() -> Unit)? = null

        /** Starts the service, or updates it when the call changes. */
        fun start(
            context: Context, title: String, text: String, hangUp: String,
            video: Boolean, nearEar: Boolean
        ) {
            val intent = Intent(context, CallService::class.java)
                .putExtra(EXTRA_TITLE, title)
                .putExtra(EXTRA_TEXT, text)
                .putExtra(EXTRA_HANG_UP, hangUp)
                .putExtra(EXTRA_VIDEO, video)
                .putExtra(EXTRA_NEAR_EAR, nearEar)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        }

        fun stop(context: Context) {
            context.stopService(Intent(context, CallService::class.java))
        }
    }
}
