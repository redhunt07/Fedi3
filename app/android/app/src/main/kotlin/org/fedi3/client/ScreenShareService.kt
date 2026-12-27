package org.fedi3.client

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper

/**
 * Foreground service that must be running before a MediaProjection is created.
 *
 * Android 14+ (and 13 when targeting 34) throws
 * `SecurityException: Media projections require a foreground service of type
 * FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION` from
 * `MediaProjectionManager.getMediaProjection` otherwise, which crashes the app
 * as soon as screen sharing starts.
 */
class ScreenShareService : Service() {
    private val handler = Handler(Looper.getMainLooper())
    private var typeAttempts = 0

    override fun onBind(intent: Intent?): IBinder? = null

    private fun ensureChannel() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = getSystemService(NotificationManager::class.java)
        if (manager.getNotificationChannel(CHANNEL_ID) != null) return
        val channel = NotificationChannel(
            CHANNEL_ID,
            "Screen sharing",
            NotificationManager.IMPORTANCE_LOW
        )
        channel.setShowBadge(false)
        channel.description = "Active while you share your screen in a call"
        manager.createNotificationChannel(channel)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        ensureChannel()
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            Notification.Builder(this)
        }
        val openApp = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        val notification: Notification = builder
            .setContentTitle("Fedi3")
            .setContentText("Sharing your screen")
            .setSmallIcon(android.R.drawable.ic_menu_share)
            .setOngoing(true)
            .setContentIntent(openApp)
            .build()
        typeAttempts = 0
        projectionReady = false
        startOrRetry(notification)
        return START_NOT_STICKY
    }

    /**
     * Starts the foreground service with the mediaProjection type.
     *
     * Android 14+ rejects `startForeground(..., MEDIA_PROJECTION)` until the
     * app holds either CAPTURE_VIDEO_OUTPUT or the PROJECT_MEDIA app-op, and
     * the app-op only exists once the user grants the projection consent.
     * Starting with dataSync keeps the service alive while the consent dialog
     * is open; the retry switches it to mediaProjection as soon as the app-op
     * exists, before the projection is created.
     */
    private fun startOrRetry(notification: Notification) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            startForeground(NOTIFICATION_ID, notification)
            projectionReady = true
            return
        }
        try {
            startForeground(
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
            )
            projectionReady = true
        } catch (e: SecurityException) {
            // Type 0 is prohibited on Android 14+, so fall back to a declared
            // type that needs no projection app-op. The retry upgrades the
            // service to mediaProjection as soon as the user grants consent.
            startForeground(
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
            )
            if (typeAttempts++ < 40) {
                handler.postDelayed({ startOrRetry(notification) }, 250)
            }
        }
    }

    override fun onDestroy() {
        projectionReady = false
        handler.removeCallbacksAndMessages(null)
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL_ID = "fedi3_screenshare"
        private const val NOTIFICATION_ID = 1006

        /**
         * True once the service runs as a mediaProjection foreground service.
         * The app waits for it after the user's consent and before creating
         * the projection: creating it earlier throws a SecurityException that
         * kills the process.
         */
        @Volatile
        var projectionReady = false
            private set

        fun start(context: Context) {
            val intent = Intent(context, ScreenShareService::class.java)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        }

        fun stop(context: Context) {
            context.stopService(Intent(context, ScreenShareService::class.java))
        }
    }
}
