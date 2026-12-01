package com.vibedeck.desktop

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.ServiceCompat

/**
 * What the notification shows about the downloads. `phase` is the backend's name for the state
 * (`downloading`, `waiting-network`, `waiting-space`, `waiting-wifi`, `paused-user`, `paused-system`,
 * `done`, `idle`); the counters are tracks.
 */
data class DownloadState(val phase: String = "idle", val saved: Int = 0, val total: Int = 0, val failed: Int = 0) {
  val active: Boolean
    get() = phase == "downloading" || phase == "waiting-network" || phase == "waiting-space" ||
      phase == "waiting-wifi" || phase == "waiting-player" || phase == "waiting-server" || phase == "paused-user"
}

/**
 * Keeps the app alive while the cache worker downloads with the app closed (a `dataSync` foreground
 * service) and shows the progress. The worker itself runs in the Rust side of the same process; this
 * only holds the process and tells the user. It stops when the work is done, and when the system's
 * time limit for this kind of service is reached ([onTimeout]).
 */
class DownloadService : Service() {
  override fun onCreate() {
    super.onCreate()
    DownloadNotifications.ensureChannel(this)
    instance = this
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    when (intent?.action) {
      ACTION_PAUSE -> DownloadBridge.send("pause")
      ACTION_RESUME -> DownloadBridge.send("resume")
    }
    // Every start must be answered with startForeground within seconds, whatever happens next.
    enterForeground(DownloadNotifications.build(this, state))
    apply(state)
    return START_NOT_STICKY
  }

  private fun enterForeground(notification: Notification) {
    val type = if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0
    try {
      ServiceCompat.startForeground(this, DownloadNotifications.ID, notification, type)
    } catch (_: Exception) {
      // Not allowed to run in the foreground right now (the system's limit, or the app is hidden):
      // the worker goes on while the process lives; only the notification is missing.
    }
  }

  /**
   * Android puts the Wi-Fi radio in power save when the screen is off: the router holds the packets until
   * the phone wakes to listen, and a body in flight can stall for seconds. A Wi-Fi lock keeps the radio
   * in high performance while tracks are being fetched (a wake lock does not touch the radio).
   */
  private var wifi: WifiManager.WifiLock? = null

  private fun holdWifi(hold: Boolean) {
    try {
      if (hold) {
        if (wifi == null) {
          val manager = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
          val mode = if (Build.VERSION.SDK_INT >= 29) WifiManager.WIFI_MODE_FULL_LOW_LATENCY else WifiManager.WIFI_MODE_FULL_HIGH_PERF
          wifi = manager.createWifiLock(mode, "VibeDeck:downloads").apply { setReferenceCounted(false) }
        }
        if (wifi?.isHeld == false) {
          wifi?.acquire()
          DownloadBridge.send("wifi-lock-on")
        }
      } else if (wifi?.isHeld == true) {
        wifi?.release()
        DownloadBridge.send("wifi-lock-off")
      }
    } catch (_: Exception) {
      // The lock is an optimisation: without it the downloads still work.
    }
  }

  /** Brings the service and its notification in line with [next]. */
  fun apply(next: DownloadState) {
    holdWifi(next.phase == "downloading" || next.phase == "waiting-server" || next.phase == "waiting-player")
    when {
      next.phase == "idle" -> {
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        stopSelf()
      }
      // Finished, or stopped by the system: the notification stays (detached) as the last word.
      next.phase == "done" || next.phase == "paused-system" || next.phase == "paused-plan" -> {
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_DETACH)
        DownloadNotifications.show(this, DownloadNotifications.build(this, next))
        stopSelf()
      }
      else -> enterForeground(DownloadNotifications.build(this, next))
    }
  }

  /**
   * Android 15 limits `dataSync` services to six hours in a day and calls this when it is reached; the
   * service must stop within moments. The worker is told to hold (what is saved stays, the queue stays
   * in the index), and the notification says why and offers to continue.
   */
  override fun onTimeout(startId: Int, fgsType: Int) {
    DownloadBridge.send("timeout")
    val stopped = state.copy(phase = "paused-system")
    state = stopped
    apply(stopped)
  }

  override fun onDestroy() {
    holdWifi(false)
    if (instance === this) instance = null
    super.onDestroy()
  }

  override fun onBind(intent: Intent?): IBinder? = null

  companion object {
    const val ACTION_PAUSE = "com.vibedeck.desktop.downloads.PAUSE"
    const val ACTION_RESUME = "com.vibedeck.desktop.downloads.RESUME"

    @Volatile var state = DownloadState()
    @Volatile var instance: DownloadService? = null
  }
}

/** The notification's look, in one place: the service and the plugin both post it. */
object DownloadNotifications {
  const val ID = 4343
  // The first version of the channel was "silent" (low importance), which the lock screen hides. A
  // channel's importance cannot be raised after it exists, so this is a new one, still without sound.
  private const val CHANNEL_ID = "vibedeck-downloads-v2"
  private const val OLD_CHANNEL_ID = "vibedeck-downloads"

  fun ensureChannel(context: Context) {
    if (Build.VERSION.SDK_INT < 26) return
    // Shown on the lock screen like a normal notification, but never with sound, vibration or lights.
    val words = AppLanguage.text(context)
    val channel = NotificationChannel(CHANNEL_ID, words.getString(R.string.downloads_channel), NotificationManager.IMPORTANCE_DEFAULT).apply {
      description = words.getString(R.string.downloads_channel_about)
      setShowBadge(false)
      setSound(null, null)
      enableVibration(false)
      enableLights(false)
      lockscreenVisibility = Notification.VISIBILITY_PUBLIC
    }
    val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    manager.deleteNotificationChannel(OLD_CHANNEL_ID)
    manager.createNotificationChannel(channel)
  }

  fun show(context: Context, notification: Notification) {
    try {
      NotificationManagerCompat.from(context).notify(ID, notification)
    } catch (_: SecurityException) {
      // No permission to notify (Android 13+, not granted): the downloads go on, silently.
    }
  }

  fun cancel(context: Context) = NotificationManagerCompat.from(context).cancel(ID)

  private fun text(context: Context, state: DownloadState): Pair<String, String> {
    val words = AppLanguage.text(context)
    val count = words.getString(R.string.download_count, state.saved, state.total)
    fun downloading(line: Int) = words.getString(R.string.downloading_title) to words.getString(line, count)
    fun paused(line: String) = words.getString(R.string.downloads_paused) to line
    return when (state.phase) {
      "downloading" -> words.getString(R.string.downloading_title) to count
      "waiting-network" -> downloading(R.string.waiting_network)
      "waiting-space" -> downloading(R.string.waiting_space)
      "waiting-wifi" -> downloading(R.string.waiting_wifi)
      "waiting-player" -> downloading(R.string.waiting_player)
      "waiting-server" -> downloading(R.string.waiting_server)
      "paused-user" -> paused(count)
      "paused-system" -> paused(words.getString(R.string.paused_system, count))
      "paused-plan" -> paused(words.getString(R.string.paused_plan, count))
      "done" -> words.getString(R.string.downloads_done) to
        (if (state.failed > 0) words.getString(R.string.done_songs_failed, state.saved, state.failed) else words.getString(R.string.done_songs, state.saved))
      else -> words.getString(R.string.downloads_channel) to ""
    }
  }

  fun build(context: Context, state: DownloadState): Notification {
    val (title, body) = text(context, state)
    val builder = NotificationCompat.Builder(context, CHANNEL_ID)
      .setSmallIcon(if (state.phase == "done") android.R.drawable.stat_sys_download_done else android.R.drawable.stat_sys_download)
      .setContentTitle(title)
      .setContentText(body)
      .setOnlyAlertOnce(true)
      .setSilent(true)
      .setShowWhen(false)
      .setCategory(NotificationCompat.CATEGORY_PROGRESS)
      .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
      .setContentIntent(openApp(context, resume = state.phase == "paused-system"))
    when (state.phase) {
      "downloading", "waiting-network", "waiting-space", "waiting-wifi", "waiting-player", "waiting-server" -> {
        builder.setOngoing(true)
        if (state.total > 0) builder.setProgress(state.total, state.saved, false)
        builder.addAction(serviceAction(context, android.R.drawable.ic_media_pause, "Pausar", DownloadService.ACTION_PAUSE))
      }
      "paused-user" -> {
        builder.setOngoing(true)
        if (state.total > 0) builder.setProgress(state.total, state.saved, false)
        builder.addAction(serviceAction(context, android.R.drawable.ic_media_play, "Continuar", DownloadService.ACTION_RESUME))
      }
      // After the system's stop the service cannot be restarted from the background: continuing means
      // opening the app, which is allowed to start it again.
      "paused-system" -> builder
        .setAutoCancel(true)
        .addAction(NotificationCompat.Action.Builder(android.R.drawable.ic_media_play, "Continuar", openApp(context, resume = true)).build())
      "paused-plan" -> builder.setAutoCancel(true)
      "done" -> builder.setAutoCancel(true).setTimeoutAfter(15_000)
    }
    return builder.build()
  }

  private fun serviceAction(context: Context, icon: Int, title: String, action: String): NotificationCompat.Action {
    val intent = Intent(context, DownloadService::class.java).setAction(action)
    val pending = PendingIntent.getService(context, action.hashCode(), intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    return NotificationCompat.Action.Builder(icon, title, pending).build()
  }

  private fun openApp(context: Context, resume: Boolean): PendingIntent {
    val intent = Intent(context, MainActivity::class.java)
      .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
      .putExtra(MainActivity.EXTRA_RESUME_DOWNLOADS, resume)
    return PendingIntent.getActivity(context, if (resume) 1 else 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
  }
}
