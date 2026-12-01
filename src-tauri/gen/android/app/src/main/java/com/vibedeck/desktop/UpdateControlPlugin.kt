package com.vibedeck.desktop

import android.app.Activity
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageInstaller
import android.net.ConnectivityManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.ContextCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
class InstallArgs {
  var path: String = ""
}

private const val ACTION_STATUS = "com.vibedeck.desktop.UPDATE_STATUS"

/**
 * The backend's side of the app updates. The APK arrives already verified by the backend; Android
 * still refuses one signed with another key.
 */
@TauriPlugin
class UpdateControlPlugin(private val activity: Activity) : Plugin(activity) {
  private var pending: Invoke? = null
  private var receiver: BroadcastReceiver? = null

  @Command
  fun network(invoke: Invoke) {
    val manager = activity.applicationContext.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
    val result = JSObject()
    result.put("metered", manager?.isActiveNetworkMetered ?: true)
    invoke.resolve(result)
  }

  @Command
  fun install(invoke: Invoke) {
    val apk = File(invoke.parseArgs(InstallArgs::class.java).path)
    val context = activity.applicationContext
    if (Build.VERSION.SDK_INT >= 26 && !context.packageManager.canRequestPackageInstalls()) {
      // The user has to allow VibeDeck to install apps, once; then they tap "update" again.
      try {
        activity.startActivity(
          Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
        )
      } catch (_: Exception) {
      }
      invoke.reject("install-permission")
      return
    }
    // An earlier attempt the system never answered is given up.
    finish("install-cancelled")
    pending = invoke
    try {
      listen(context)
      commit(context, apk)
    } catch (_: Exception) {
      finish("install-failed")
    }
  }

  private fun commit(context: Context, apk: File) {
    val installer = context.packageManager.packageInstaller
    val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
    params.setAppPackageName(context.packageName)
    val id = installer.createSession(params)
    try {
      installer.openSession(id).use { session ->
        session.openWrite("vibedeck.apk", 0, apk.length()).use { output ->
          apk.inputStream().use { it.copyTo(output) }
          session.fsync(output)
        }
        // The process ends when the app is replaced: the new version reads this to come back.
        AfterUpdate.expect(context)
        // Mutable: the system adds the status to this intent.
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or
          (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)
        val status = PendingIntent.getBroadcast(context, id, Intent(ACTION_STATUS).setPackage(context.packageName), flags)
        session.commit(status.intentSender)
      }
    } catch (error: Exception) {
      try {
        installer.abandonSession(id)
      } catch (_: Exception) {
      }
      throw error
    }
  }

  private fun listen(context: Context) {
    val listener = object : BroadcastReceiver() {
      override fun onReceive(received: Context, intent: Intent) {
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
          PackageInstaller.STATUS_PENDING_USER_ACTION -> {
            @Suppress("DEPRECATION")
            val confirm = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
            if (confirm == null) {
              finish("install-failed")
            } else {
              try {
                activity.startActivity(confirm)
              } catch (_: Exception) {
                finish("install-failed")
              }
            }
          }
          PackageInstaller.STATUS_SUCCESS -> finish(null)
          PackageInstaller.STATUS_FAILURE_ABORTED -> finish("install-cancelled")
          else -> finish("install-failed")
        }
      }
    }
    ContextCompat.registerReceiver(context, listener, IntentFilter(ACTION_STATUS), ContextCompat.RECEIVER_NOT_EXPORTED)
    receiver = listener
  }

  private fun finish(error: String?) {
    // Nothing was replaced: a later install by hand must not open the app.
    if (error != null) AfterUpdate.forget(activity.applicationContext)
    receiver?.let {
      try {
        activity.applicationContext.unregisterReceiver(it)
      } catch (_: Exception) {
      }
    }
    receiver = null
    val invoke = pending ?: return
    pending = null
    if (error == null) invoke.resolve() else invoke.reject(error)
  }
}
