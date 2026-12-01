package com.vibedeck.desktop

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat

private const val PREFS = "vibedeck_after_update"
private const val ASKED_AT = "askedAt"
private const val FROM_VERSION = "fromVersion"
private const val CHANNEL_ID = "vibedeck_updated"
private const val NOTIFICATION_ID = 4210

/** The confirmation may sit on the screen for a while; much later, the update is somebody else's. */
private const val WINDOW_MS = 30 * 60 * 1000L

/** Whether this replacement of the app is the update that was asked for from inside it. */
fun isAskedUpdate(askedAt: Long, now: Long, fromVersion: Long, installedVersion: Long): Boolean =
  askedAt > 0 && now >= askedAt && now - askedAt <= WINDOW_MS && installedVersion > fromVersion

/**
 * Bringing the app back after it updated itself. The system ends the process to replace it, so a mark is left
 * before asking for the install and read by [UpdatedReceiver] in the new version.
 *
 * Android 10 and later may not let an app open its screen from the background, and says nothing when it refuses.
 * So a notification to open the app is posted first, and [MainActivity] takes it away when its screen shows.
 */
object AfterUpdate {
  private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

  private fun installedVersion(context: Context): Long {
    val info = context.packageManager.getPackageInfo(context.packageName, 0)
    @Suppress("DEPRECATION")
    return if (Build.VERSION.SDK_INT >= 28) info.longVersionCode else info.versionCode.toLong()
  }

  fun expect(context: Context) {
    // Written before the process may be ended.
    prefs(context).edit().putLong(ASKED_AT, System.currentTimeMillis()).putLong(FROM_VERSION, installedVersion(context)).commit()
  }

  fun forget(context: Context) {
    prefs(context).edit().clear().apply()
  }

  /** `true` once, when the app was just replaced by the update it asked for. */
  fun take(context: Context): Boolean {
    val stored = prefs(context)
    val asked = isAskedUpdate(stored.getLong(ASKED_AT, 0), System.currentTimeMillis(), stored.getLong(FROM_VERSION, 0), installedVersion(context))
    forget(context)
    return asked
  }

  fun offerToOpen(context: Context, open: Intent) {
    val notifications = NotificationManagerCompat.from(context)
    if (!notifications.areNotificationsEnabled()) return
    val words = AppLanguage.text(context)
    if (Build.VERSION.SDK_INT >= 26) {
      notifications.createNotificationChannel(NotificationChannel(CHANNEL_ID, words.getString(R.string.updates_channel), NotificationManager.IMPORTANCE_DEFAULT))
    }
    val tap = PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
    val notification = NotificationCompat.Builder(context, CHANNEL_ID)
      .setSmallIcon(R.drawable.ic_notification)
      .setContentTitle(words.getString(R.string.updated_title))
      .setContentText(words.getString(R.string.updated_text))
      .setContentIntent(tap)
      .setAutoCancel(true)
      .build()
    try {
      notifications.notify(NOTIFICATION_ID, notification)
    } catch (_: SecurityException) {
      // The permission was taken away in between.
    }
  }

  fun dismissOffer(context: Context) {
    NotificationManagerCompat.from(context).cancel(NOTIFICATION_ID)
  }
}

/** Runs in the new version once the system replaced the app. */
class UpdatedReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    if (intent.action != Intent.ACTION_MY_PACKAGE_REPLACED || !AfterUpdate.take(context)) return
    // Named, not looked up: a TV has no ordinary launcher entry to ask for.
    val open = Intent(context, MainActivity::class.java)
      .setAction(Intent.ACTION_MAIN)
      .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    AfterUpdate.offerToOpen(context, open)
    try {
      context.startActivity(open)
    } catch (_: Exception) {
      // The notification stays.
    }
  }
}
