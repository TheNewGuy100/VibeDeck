package com.vibedeck.desktop

import android.app.UiModeManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.os.Bundle
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  companion object {
    const val EXTRA_RESUME_DOWNLOADS = "resumeDownloads"
  }

  private var page: WebView? = null

  override fun onWebViewCreate(webView: WebView) {
    page = webView
    webView.addJavascriptInterface(DeviceBridge(this), "VibeDeckDevice")
  }

  /** Hands Back to the system's own handling, with our callback switched off so it is not asked again. */
  private fun fallBack(callback: OnBackPressedCallback) {
    callback.isEnabled = false
    onBackPressedDispatcher.onBackPressed()
    callback.isEnabled = true
  }

  /** Tells the page what kind of device it runs on (the system knows; the user agent does not say). */
  class DeviceBridge(private val activity: MainActivity) {
    @JavascriptInterface
    fun isTelevision(): Boolean =
      activity.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK) ||
        (activity.getSystemService(Context.UI_MODE_SERVICE) as UiModeManager).currentModeType == Configuration.UI_MODE_TYPE_TELEVISION
  }

  // The page is stopped in the background: the queue, the media buttons and the seek are all
  // answered by the backend (D-021), and a page running with the screen off only costs processor.
  // WryActivity's `WebView.onPause` is not enough for that: it leaves the page's timers running
  // (measured: the renderer kept 5 to 17% of a core with the screen off), so they are paused here.
  override fun onStop() {
    super.onStop()
    // The pause is for every WebView of the app, so not while the sign-in screen is the one on top.
    if (!YouTubeLoginState.open) page?.pauseTimers()
  }

  override fun onStart() {
    super.onStart()
    // The app is on the screen: the offer to open it after an update has served.
    AfterUpdate.dismissOffer(this)
    page?.resumeTimers()
  }

  /**
   * The download notification's "Continuar" (and a tap on it) opens the app: an app that is visible may
   * start the download service again, which the system does not allow from the background.
   */
  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    if (intent.getBooleanExtra(EXTRA_RESUME_DOWNLOADS, false)) DownloadBridge.send("resume")
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    // The interface is dark: light icons on transparent bars, whatever the system theme is.
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
    )
    super.onCreate(savedInstanceState)

    // Back goes to the page first (the TV closes overlays and returns home there). Only when the page does
    // not handle it does the system take over, which leaves the app from the home screen.
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        val view = page ?: return fallBack(this)
        view.evaluateJavascript("(function(){ return !!(window.__vibedeckBack && window.__vibedeckBack()); })()") { handled ->
          if (handled != "true") fallBack(this)
        }
      }
    })

    // Edge-to-edge is enforced on recent Android versions, which would draw the page under the
    // status bar, the camera cutout and the navigation bar. The page is kept inside the safe area
    // (and above the keyboard) by padding the activity's content view with those insets.
    val content = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      val keyboard = insets.getInsets(WindowInsetsCompat.Type.ime())
      view.setPadding(bars.left, bars.top, bars.right, maxOf(bars.bottom, keyboard.bottom))
      WindowInsetsCompat.CONSUMED
    }
  }
}
