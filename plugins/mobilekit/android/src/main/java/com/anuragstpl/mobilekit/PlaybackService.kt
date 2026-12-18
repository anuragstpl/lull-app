package com.anuragstpl.mobilekit

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat

/**
 * Keeps the app's sound playing with the screen off.
 *
 * The sound itself comes from the Rust audio engine; this service only tells Android
 * that the app is doing something the user started and can see (the notification),
 * so the system neither freezes nor kills it overnight. It also holds a partial wake
 * lock while it runs, and its notification has a Stop button.
 */
class PlaybackService : Service() {
    private var wakeLock: PowerManager.WakeLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP_FROM_NOTIFICATION -> {
                stopRequested = true
                onStopPressed?.invoke()
                finish()
                return START_NOT_STICKY
            }
            ACTION_STOP -> {
                finish()
                return START_NOT_STICKY
            }
        }
        val title = intent?.getStringExtra(EXTRA_TITLE) ?: "Playing"
        val text = intent?.getStringExtra(EXTRA_TEXT) ?: ""
        val notification = build(title, text)
        val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
        } else {
            0
        }
        ServiceCompat.startForeground(this, NOTIFICATION_ID, notification, type)
        if (wakeLock == null) {
            val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
            wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "mobilekit:playback").apply {
                setReferenceCounted(false)
                // Safety net: never hold the CPU longer than a long night.
                acquire(14L * 60 * 60 * 1000)
            }
        }
        return START_NOT_STICKY
    }

    private fun finish() {
        wakeLock?.let { if (it.isHeld) it.release() }
        wakeLock = null
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        wakeLock?.let { if (it.isHeld) it.release() }
        wakeLock = null
        super.onDestroy()
    }

    private fun build(title: String, text: String): Notification {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && nm.getNotificationChannel(CHANNEL_ID) == null) {
            val channel = NotificationChannel(CHANNEL_ID, "Playing", NotificationManager.IMPORTANCE_LOW).apply {
                description = "Shown while sounds are playing"
                setShowBadge(false)
                setSound(null, null)
                enableVibration(false)
            }
            nm.createNotificationChannel(channel)
        }
        val open = packageManager.getLaunchIntentForPackage(packageName)?.apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val openPi = open?.let {
            PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        }
        val stopPi = PendingIntent.getService(
            this,
            1,
            Intent(this, PlaybackService::class.java).setAction(ACTION_STOP_FROM_NOTIFICATION),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_stat_playing)
            .setContentTitle(title)
            .setContentText(text)
            .setContentIntent(openPi)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setCategory(NotificationCompat.CATEGORY_TRANSPORT)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .addAction(0, "Stop", stopPi)
            .build()
    }

    companion object {
        const val CHANNEL_ID = "playing"
        const val NOTIFICATION_ID = 7001
        const val ACTION_START = "com.anuragstpl.mobilekit.START"
        const val ACTION_STOP = "com.anuragstpl.mobilekit.STOP"
        const val ACTION_STOP_FROM_NOTIFICATION = "com.anuragstpl.mobilekit.STOP_FROM_NOTIFICATION"
        const val EXTRA_TITLE = "title"
        const val EXTRA_TEXT = "text"

        /** Set by the plugin: tells the web screens that Stop was pressed. */
        var onStopPressed: (() -> Unit)? = null

        /**
         * Stop was pressed in the notification. The web screens may be paused while the app is
         * in the background, so the sound engine (Rust) polls this through `consume_stop`.
         */
        @Volatile
        var stopRequested = false

        fun start(context: Context, title: String, text: String) {
            val i = Intent(context, PlaybackService::class.java)
                .setAction(ACTION_START)
                .putExtra(EXTRA_TITLE, title)
                .putExtra(EXTRA_TEXT, text)
            ContextCompat.startForegroundService(context, i)
        }

        fun stop(context: Context) {
            // stopService is allowed from the background too; onDestroy releases the wake lock.
            context.stopService(Intent(context, PlaybackService::class.java))
        }
    }
}
