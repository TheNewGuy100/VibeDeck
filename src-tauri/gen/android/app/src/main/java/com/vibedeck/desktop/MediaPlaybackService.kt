package com.vibedeck.desktop

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.media.AudioManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.util.LruCache
import android.support.v4.media.MediaMetadataCompat
import android.support.v4.media.session.MediaSessionCompat
import android.support.v4.media.session.PlaybackStateCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import androidx.media.AudioAttributesCompat
import androidx.media.AudioFocusRequestCompat
import androidx.media.AudioManagerCompat
import java.io.ByteArrayOutputStream
import java.net.HttpURLConnection
import java.net.URL

/** What the notification and the session show; sent by [MediaControlPlugin] on every change. */
data class MediaState(
  val hasTrack: Boolean = false,
  val title: String = "",
  val artist: String = "",
  val album: String = "",
  val durationMs: Long = 0,
  val positionMs: Long = 0,
  val playing: Boolean = false,
  /** An https address of the cover; empty when there is none. */
  val artworkUrl: String = "",
)

/**
 * Keeps the app alive while it plays in the background and exposes it to the system: a media
 * session (lock screen, Bluetooth buttons, other apps' media controls), a media notification, and
 * audio focus. The audio itself is played by the Rust side; this only shows and relays.
 */
class MediaPlaybackService : Service() {
  private lateinit var session: MediaSessionCompat
  private lateinit var audioManager: AudioManager
  private var focusRequest: AudioFocusRequestCompat? = null
  private var resumeOnFocusGain = false
  private var foreground = false
  private val main = Handler(Looper.getMainLooper())
  private val artworkCache = LruCache<String, Bitmap>(4)
  private var artwork: Bitmap? = null
  private var artworkFor = ""
  private var loadingFor = ""

  private val noisyReceiver = object : BroadcastReceiver() {
    override fun onReceive(context: Context?, intent: Intent?) {
      // Headphones or a Bluetooth device went away: do not start playing out loud.
      MediaBridge.send("pause")
    }
  }

  private val callback = object : MediaSessionCompat.Callback() {
    override fun onPlay() = MediaBridge.send("play")
    override fun onPause() = MediaBridge.send("pause")
    override fun onStop() = MediaBridge.send("pause")
    override fun onSkipToNext() = MediaBridge.send("next")
    override fun onSkipToPrevious() = MediaBridge.send("previous")
    override fun onSeekTo(pos: Long) = MediaBridge.send("seek", pos)
  }

  override fun onCreate() {
    super.onCreate()
    audioManager = getSystemService(Context.AUDIO_SERVICE) as AudioManager
    createChannel()
    session = MediaSessionCompat(this, "VibeDeck").apply {
      setCallback(callback)
      isActive = true
    }
    ContextCompat.registerReceiver(this, noisyReceiver, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY), ContextCompat.RECEIVER_NOT_EXPORTED)
    instance = this
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    when (intent?.action) {
      ACTION_PLAY -> MediaBridge.send("play")
      ACTION_PAUSE -> MediaBridge.send("pause")
      ACTION_NEXT -> MediaBridge.send("next")
      ACTION_PREVIOUS -> MediaBridge.send("previous")
      ACTION_DISMISS -> if (!state.playing) {
        // The paused notification was swiped away: the user is done, so the standby ends too.
        abandonFocus()
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        foreground = false
        stopSelf()
        return START_NOT_STICKY
      }
    }
    apply(state)
    return START_NOT_STICKY
  }

  /** Brings the session, the notification and the audio focus in line with [next]. */
  fun apply(next: MediaState) {
    if (!next.hasTrack) {
      holdWake(false)
      abandonFocus()
      ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
      foreground = false
      stopSelf()
      return
    }
    ensureArtwork(next.artworkUrl)
    session.setMetadata(
      MediaMetadataCompat.Builder()
        .putString(MediaMetadataCompat.METADATA_KEY_TITLE, next.title)
        .putString(MediaMetadataCompat.METADATA_KEY_ARTIST, next.artist)
        .putString(MediaMetadataCompat.METADATA_KEY_ALBUM, next.album)
        .putLong(MediaMetadataCompat.METADATA_KEY_DURATION, next.durationMs)
        .apply { artwork?.let { putBitmap(MediaMetadataCompat.METADATA_KEY_ALBUM_ART, it); putBitmap(MediaMetadataCompat.METADATA_KEY_ART, it) } }
        .build()
    )
    session.setPlaybackState(
      PlaybackStateCompat.Builder()
        .setActions(
          PlaybackStateCompat.ACTION_PLAY or PlaybackStateCompat.ACTION_PAUSE or PlaybackStateCompat.ACTION_PLAY_PAUSE or
            PlaybackStateCompat.ACTION_SKIP_TO_NEXT or PlaybackStateCompat.ACTION_SKIP_TO_PREVIOUS or PlaybackStateCompat.ACTION_SEEK_TO
        )
        .setState(
          if (next.playing) PlaybackStateCompat.STATE_PLAYING else PlaybackStateCompat.STATE_PAUSED,
          next.positionMs,
          if (next.playing) 1f else 0f,
        )
        .build()
    )
    if (next.playing) requestFocus()
    holdWake(next.playing)
    val notification = buildNotification(next)
    // Every start of the service must be answered with startForeground within seconds; calling it
    // again for an update only refreshes the notification. A paused session stays in the foreground
    // too: detached, the process became a cached one, which the system freezes or kills after a
    // while, and then the play button of a headset reached nobody. Paused, the app costs nothing
    // (no wake lock, the audio output is stopped); swiping the notification away lets it go.
    val type = if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK else 0
    try {
      ServiceCompat.startForeground(this, NOTIFICATION_ID, notification, type)
      foreground = true
    } catch (_: Exception) {
      // Not allowed to run in the foreground right now (for example the app is in the background
      // and paused): the session stays, only the notification is missing.
    }
  }

  private fun action(icon: Int, title: String, action: String): NotificationCompat.Action {
    val intent = Intent(this, MediaPlaybackService::class.java).setAction(action)
    val pending = PendingIntent.getService(this, action.hashCode(), intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    return NotificationCompat.Action.Builder(icon, title, pending).build()
  }

  private fun buildNotification(state: MediaState): Notification {
    val open = PendingIntent.getActivity(
      this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
    val style = androidx.media.app.NotificationCompat.MediaStyle()
      .setMediaSession(session.sessionToken)
      .setShowActionsInCompactView(0, 1, 2)
    return NotificationCompat.Builder(this, CHANNEL_ID)
      .setSmallIcon(R.drawable.ic_notification)
      .setContentTitle(state.title)
      .setContentText(state.artist)
      .setLargeIcon(artwork)
      .setContentIntent(open)
      .setDeleteIntent(
        PendingIntent.getService(
          this, ACTION_DISMISS.hashCode(), Intent(this, MediaPlaybackService::class.java).setAction(ACTION_DISMISS),
          PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
      )
      .setOnlyAlertOnce(true)
      .setShowWhen(false)
      .setOngoing(state.playing)
      .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
      .addAction(action(android.R.drawable.ic_media_previous, AppLanguage.text(this).getString(R.string.media_previous), ACTION_PREVIOUS))
      .addAction(
        if (state.playing) action(android.R.drawable.ic_media_pause, AppLanguage.text(this).getString(R.string.media_pause), ACTION_PAUSE)
        else action(android.R.drawable.ic_media_play, AppLanguage.text(this).getString(R.string.media_play), ACTION_PLAY)
      )
      .addAction(action(android.R.drawable.ic_media_next, AppLanguage.text(this).getString(R.string.media_next), ACTION_NEXT))
      .setStyle(style)
      .build()
  }

  private fun createChannel() {
    if (Build.VERSION.SDK_INT < 26) return
    val words = AppLanguage.text(this)
    val channel = NotificationChannel(CHANNEL_ID, words.getString(R.string.playback_channel), NotificationManager.IMPORTANCE_LOW).apply {
      description = words.getString(R.string.playback_channel_about)
      setShowBadge(false)
    }
    (getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).createNotificationChannel(channel)
  }

  // ---- cover -----------------------------------------------------------------------------

  /** Loads the cover for [url] in the background (once per address); the notification is refreshed when it arrives. */
  private fun ensureArtwork(url: String) {
    if (url == artworkFor && (artwork != null || loadingFor == url)) return
    artworkFor = url
    artwork = null
    artworkCache.get(url)?.let { artwork = it; return }
    // Without a cover (local tracks, or one that cannot be fetched) the picture is the overlay alone.
    if (url.isEmpty()) {
      val plain = composeArtwork(null)
      artworkCache.put(url, plain)
      artwork = plain
      return
    }
    loadingFor = url
    Thread {
      val composed = composeArtwork(fetchArtwork(url))
      artworkCache.put(url, composed)
      main.post {
        if (loadingFor == url) loadingFor = ""
        if (artworkFor == url) {
          artwork = composed
          if (state.hasTrack) apply(state)
        }
      }
    }.start()
  }

  private val layers = HashMap<String, Bitmap?>()

  /**
   * A full-picture layer from res/drawable-nodpi/<name>.png, scaled to the picture; decoded once.
   * Null when the file is not there, so a layer can be added or taken away without touching the code.
   */
  private fun layerBitmap(name: String): Bitmap? {
    if (layers.containsKey(name)) return layers[name]
    val id = resources.getIdentifier(name, "drawable", packageName)
    val bitmap = if (id == 0) null else try {
      val raw = BitmapFactory.decodeResource(resources, id, BitmapFactory.Options().apply { inScaled = false })
      val scaled = Bitmap.createScaledBitmap(raw, ARTWORK_WIDTH, ARTWORK_HEIGHT, true)
      if (scaled !== raw) raw.recycle()
      scaled
    } catch (_: Exception) {
      null
    }
    layers[name] = bitmap
    return bitmap
  }

  private var mark: Bitmap? = null

  /** The app logo (res/drawable-nodpi/vibedeck_logo_mark.png) at the width the picture gives it; decoded once. */
  private fun markBitmap(): Bitmap? {
    mark?.let { return it }
    return try {
      val raw = BitmapFactory.decodeResource(resources, R.drawable.vibedeck_logo_mark, BitmapFactory.Options().apply { inScaled = false })
      val height = LOGO_WIDTH * raw.height / raw.width
      val scaled = Bitmap.createScaledBitmap(raw, LOGO_WIDTH, height, true)
      if (scaled !== raw) raw.recycle()
      mark = scaled
      scaled
    } catch (_: Exception) {
      null
    }
  }

  /**
   * The picture the notification and the lock screen show: the cover fills the part of the picture
   * the overlay leaves transparent (enlarged and cut at the middle, so it also shows through the
   * overlay's soft diagonal edge), and the overlay goes on top. [cover] is null when there is none.
   */
  private fun composeArtwork(cover: Bitmap?): Bitmap {
    val out = Bitmap.createBitmap(ARTWORK_WIDTH, ARTWORK_HEIGHT, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(out)
    val paint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    canvas.drawColor(0xFF0B0D12.toInt())
    if (cover != null) {
      val side = ARTWORK_WIDTH - COVER_LEFT
      val overflow = (side - ARTWORK_HEIGHT) / 2
      canvas.drawBitmap(cover, null, Rect(COVER_LEFT, -overflow, ARTWORK_WIDTH, ARTWORK_HEIGHT + overflow), paint)
    }
    // The overlay (degradê and edge), then the logo on top as its own layer, both drawn as they are.
    layerBitmap("vibedeck_overlay")?.let { canvas.drawBitmap(it, 0f, 0f, paint) }
    val logoLayer = layerBitmap("vibedeck_overlay_logo")
    if (logoLayer != null) {
      canvas.drawBitmap(logoLayer, 0f, 0f, paint)
    } else {
      // No logo layer was supplied: the app's own logo, at the upper left.
      markBitmap()?.let { canvas.drawBitmap(it, null, Rect(LOGO_LEFT, LOGO_TOP, LOGO_LEFT + it.width, LOGO_TOP + it.height), paint) }
    }
    return out
  }

  /** The image at an https [url], at most 2 MB and scaled to at most 512 px; null when it cannot be had. */
  private fun fetchArtwork(url: String): Bitmap? {
    if (!url.startsWith("https://")) return null
    return try {
      val connection = URL(url).openConnection() as HttpURLConnection
      connection.connectTimeout = 8000
      connection.readTimeout = 8000
      val bytes = connection.inputStream.use { input ->
        val out = ByteArrayOutputStream()
        val buffer = ByteArray(16 * 1024)
        while (true) {
          val read = input.read(buffer)
          if (read < 0) break
          out.write(buffer, 0, read)
          if (out.size() > MAX_ARTWORK_BYTES) return null
        }
        out.toByteArray()
      }
      val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
      BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
      var sample = 1
      while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= MAX_ARTWORK_SIDE) sample *= 2
      BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample })
    } catch (_: Exception) {
      null
    }
  }

  // ---- audio focus -------------------------------------------------------------------------

  private fun requestFocus() {
    if (focusRequest != null) return
    val request = AudioFocusRequestCompat.Builder(AudioManagerCompat.AUDIOFOCUS_GAIN)
      .setAudioAttributes(
        AudioAttributesCompat.Builder()
          .setUsage(AudioAttributesCompat.USAGE_MEDIA)
          .setContentType(AudioAttributesCompat.CONTENT_TYPE_MUSIC)
          .build()
      )
      .setOnAudioFocusChangeListener { change ->
        when (change) {
          AudioManager.AUDIOFOCUS_LOSS -> { resumeOnFocusGain = false; MediaBridge.send("pause") }
          AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> { resumeOnFocusGain = state.playing; MediaBridge.send("pause") }
          AudioManager.AUDIOFOCUS_GAIN -> if (resumeOnFocusGain) { resumeOnFocusGain = false; MediaBridge.send("play") }
        }
      }
      .build()
    if (AudioManagerCompat.requestAudioFocus(audioManager, request) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED) focusRequest = request
  }

  private fun abandonFocus() {
    focusRequest?.let { AudioManagerCompat.abandonAudioFocusRequest(audioManager, it) }
    focusRequest = null
    resumeOnFocusGain = false
  }

  private var wake: PowerManager.WakeLock? = null

  /** While music plays the processor stays awake, so the page can pick the next track with the screen off. */
  private fun holdWake(on: Boolean) {
    if (on) {
      if (wake == null) {
        val power = getSystemService(Context.POWER_SERVICE) as PowerManager
        wake = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "VibeDeck:playback").apply { setReferenceCounted(false) }
      }
      if (wake?.isHeld != true) wake?.acquire()
    } else if (wake?.isHeld == true) {
      wake?.release()
    }
  }

  override fun onDestroy() {
    holdWake(false)
    abandonFocus()
    try { unregisterReceiver(noisyReceiver) } catch (_: IllegalArgumentException) { }
    session.isActive = false
    session.release()
    if (instance === this) instance = null
    super.onDestroy()
  }

  override fun onBind(intent: Intent?): IBinder? = null

  companion object {
    private const val CHANNEL_ID = "vibedeck-playback"
    private const val NOTIFICATION_ID = 4242
    private const val MAX_ARTWORK_BYTES = 2_000_000
    private const val MAX_ARTWORK_SIDE = 512
    /** The composed picture is 2:1, like the overlay. */
    private const val ARTWORK_WIDTH = 1024
    private const val ARTWORK_HEIGHT = 512
    /** Where the overlay starts to let the cover through (its transparent area begins around here). */
    private const val COVER_LEFT = 200
    private const val LOGO_LEFT = 8
    private const val LOGO_TOP = 16
    private const val LOGO_WIDTH = 369
    const val ACTION_PLAY = "com.vibedeck.desktop.media.PLAY"
    const val ACTION_PAUSE = "com.vibedeck.desktop.media.PAUSE"
    const val ACTION_NEXT = "com.vibedeck.desktop.media.NEXT"
    const val ACTION_PREVIOUS = "com.vibedeck.desktop.media.PREVIOUS"
    const val ACTION_DISMISS = "com.vibedeck.desktop.media.DISMISS"

    @Volatile var state = MediaState()
    @Volatile var instance: MediaPlaybackService? = null
  }
}
