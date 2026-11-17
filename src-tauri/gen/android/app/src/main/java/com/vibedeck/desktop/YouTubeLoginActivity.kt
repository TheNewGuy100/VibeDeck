package com.vibedeck.desktop

import android.annotation.SuppressLint
import android.graphics.Color
import android.os.Bundle
import android.webkit.CookieManager
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import java.lang.ref.WeakReference

/**
 * The Google sign-in for YouTube Music, in a WebView of its own. It does not read or send anything:
 * the cookies stay in the WebView's cookie store, and the Rust side polls [YouTubeLoginPlugin] for
 * them and closes this screen once the session was captured.
 */
class YouTubeLoginActivity : AppCompatActivity() {
  private var webView: WebView? = null

  @SuppressLint("SetJavaScriptEnabled")
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
    )
    super.onCreate(savedInstanceState)
    current = WeakReference(this)
    YouTubeLoginState.open = true

    val root = FrameLayout(this)
    root.setBackgroundColor(Color.parseColor("#0B0D12"))
    val view = WebView(this)
    root.addView(view, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT))
    setContentView(root)
    ViewCompat.setOnApplyWindowInsetsListener(root) { container, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      val keyboard = insets.getInsets(WindowInsetsCompat.Type.ime())
      container.setPadding(bars.left, bars.top, bars.right, maxOf(bars.bottom, keyboard.bottom))
      WindowInsetsCompat.CONSUMED
    }

    CookieManager.getInstance().setAcceptCookie(true)
    CookieManager.getInstance().setAcceptThirdPartyCookies(view, true)
    view.settings.javaScriptEnabled = true
    view.settings.domStorageEnabled = true
    view.webViewClient = WebViewClient()
    view.loadUrl(LOGIN_URL)
    webView = view

    onBackPressedDispatcher.addCallback(this, object : androidx.activity.OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        if (view.canGoBack()) view.goBack() else finish()
      }
    })
  }

  override fun onDestroy() {
    YouTubeLoginState.open = false
    webView?.destroy()
    webView = null
    if (current?.get() === this) current = null
    super.onDestroy()
  }

  companion object {
    private var current: WeakReference<YouTubeLoginActivity>? = null

    // The same sign-in address the desktop uses; it ends at YouTube Music once the user is in.
    private const val LOGIN_URL =
      "https://accounts.google.com/v3/signin/identifier?continue=https://www.youtube.com/signin?action_handle_signin%3Dtrue%26app%3Ddesktop%26hl%3Dpt%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F%26feature%3D__FEATURE__&hl=pt-BR&ltmpl=music&passive=true&service=youtube&uilel=3&flowName=GlifWebSignIn&flowEntry=ServiceLogin"

    fun finishIfOpen() {
      current?.get()?.runOnUiThread { current?.get()?.finish() }
    }
  }
}
