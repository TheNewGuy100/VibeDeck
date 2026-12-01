package com.vibedeck.desktop

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.content.ContextCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin

@InvokeArg
class MediaUpdateArgs {
  var hasTrack: Boolean = false
  var title: String = ""
  var artist: String = ""
  var album: String = ""
  var durationMs: Long = 0
  var positionMs: Long = 0
  var playing: Boolean = false
  var artworkUrl: String = ""
}

@InvokeArg
class LanguageArgs {
  var language: String = ""
}

/** The interface's side of the media session: it tells what is playing, [MediaPlaybackService] shows it. */
@TauriPlugin
class MediaControlPlugin(private val activity: Activity) : Plugin(activity) {
  private var askedForNotifications = false

  @Command
  fun setLanguage(invoke: Invoke) {
    val language = invoke.parseArgs(LanguageArgs::class.java).language
    if (language.isNotEmpty()) AppLanguage.save(activity, language)
    invoke.resolve()
  }

  @Command
  fun update(invoke: Invoke) {
    val args = invoke.parseArgs(MediaUpdateArgs::class.java)
    val next = MediaState(args.hasTrack, args.title, args.artist, args.album, args.durationMs, args.positionMs, args.playing, args.artworkUrl)
    MediaPlaybackService.state = next
    if (!next.hasTrack) {
      MediaPlaybackService.instance?.apply(next)
      invoke.resolve()
      return
    }
    askForNotifications()
    val running = MediaPlaybackService.instance
    if (running != null) {
      running.apply(next)
    } else {
      // Foreground services may only be started while the app is visible or playing; this is called
      // from a user action (play), which is why it works.
      ContextCompat.startForegroundService(activity, Intent(activity, MediaPlaybackService::class.java))
    }
    invoke.resolve()
  }

  /** Android 13+ shows the media notification only with this permission; asked once, when music first plays. */
  private fun askForNotifications() {
    if (askedForNotifications || Build.VERSION.SDK_INT < 33) return
    askedForNotifications = true
    if (ContextCompat.checkSelfPermission(activity, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
      activity.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 4243)
    }
  }
}
