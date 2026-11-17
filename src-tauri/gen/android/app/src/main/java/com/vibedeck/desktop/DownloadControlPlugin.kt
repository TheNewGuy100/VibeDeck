package com.vibedeck.desktop

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Build
import androidx.core.content.ContextCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin

@InvokeArg
class DownloadUpdateArgs {
  var phase: String = "idle"
  var saved: Int = 0
  var total: Int = 0
  var failed: Int = 0
}

/**
 * The backend's side of the download notification: it says what the downloads are doing, this keeps
 * [DownloadService] and its notification in line. It also reports whether the network is metered, so
 * the backend can honour "only on Wi-Fi".
 */
@TauriPlugin
class DownloadControlPlugin(private val activity: Activity) : Plugin(activity) {
  private var askedForNotifications = false
  private var metered: Boolean? = null

  init {
    watchMeteredNetwork()
  }

  @Command
  fun update(invoke: Invoke) {
    val args = invoke.parseArgs(DownloadUpdateArgs::class.java)
    val next = DownloadState(args.phase, args.saved, args.total, args.failed)
    val before = DownloadService.state
    DownloadService.state = next
    val running = DownloadService.instance
    val context = activity.applicationContext
    when {
      next.phase == "idle" -> {
        running?.apply(next) ?: DownloadNotifications.cancel(context)
      }
      next.phase == "done" -> {
        // Only say "everything is downloaded" when the downloads were on their way a moment ago.
        if (running != null) running.apply(next)
        else if (before.active) DownloadNotifications.show(context, DownloadNotifications.build(context, next))
      }
      next.phase == "paused-system" -> {
        running?.apply(next) ?: DownloadNotifications.show(context, DownloadNotifications.build(context, next))
      }
      else -> {
        askForNotifications()
        if (running != null) {
          running.apply(next)
        } else {
          try {
            // Starting a foreground service is allowed while the app is visible (downloads are turned
            // on by the user) or while it already runs in the foreground; otherwise the worker simply
            // goes on while the process lives.
            ContextCompat.startForegroundService(context, Intent(context, DownloadService::class.java))
          } catch (_: Exception) {
          }
        }
      }
    }
    invoke.resolve()
  }

  /** Android 13+ shows notifications only with this permission; asked once, when downloads first run. */
  private fun askForNotifications() {
    if (askedForNotifications || Build.VERSION.SDK_INT < 33) return
    askedForNotifications = true
    if (ContextCompat.checkSelfPermission(activity, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
      activity.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 4244)
    }
  }

  /** Tells the backend whenever the active network turns metered or unmetered (Wi-Fi is not metered). */
  private fun watchMeteredNetwork() {
    val manager = activity.applicationContext.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return
    fun report(capabilities: NetworkCapabilities?) {
      val now = capabilities != null && !capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
      if (metered == now) return
      metered = now
      DownloadBridge.send("metered", if (now) 1 else 0)
    }
    try {
      manager.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
        override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) = report(capabilities)
        override fun onLost(network: Network) = report(null)
      })
    } catch (_: Exception) {
      // Without the callback the network is taken as unmetered: "only on Wi-Fi" then never holds.
    }
  }
}
