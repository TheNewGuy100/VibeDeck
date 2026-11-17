package com.vibedeck.desktop

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.webkit.CookieManager
import android.webkit.WebView
import android.webkit.WebViewClient
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** State shared with [YouTubeLoginActivity]: whether the sign-in screen is showing. */
object YouTubeLoginState {
  @Volatile var open = false
}

@InvokeArg
class BlobArgs {
  lateinit var data: String
}

/**
 * What only the platform can do for the YouTube Music account: show the Google sign-in in a
 * WebView, read the cookies that WebView keeps, renew them without a visible sign-in, and encrypt
 * the stored session with a Keystore key. The Rust side (`android_login.rs`) drives it.
 */
@TauriPlugin
class YouTubeLoginPlugin(private val activity: Activity) : Plugin(activity) {
  private val main = Handler(Looper.getMainLooper())

  private fun cookieHeader(): String {
    val cookies = CookieManager.getInstance()
    // The service's own hosts: what the requests that follow would send.
    val names = HashSet<String>()
    val parts = ArrayList<String>()
    for (url in listOf("https://music.youtube.com/", "https://www.youtube.com/")) {
      val header = cookies.getCookie(url) ?: continue
      for (item in header.split(";")) {
        val trimmed = item.trim()
        val name = trimmed.substringBefore("=")
        if (trimmed.isNotEmpty() && names.add(name)) parts.add(trimmed)
      }
    }
    return parts.joinToString("; ")
  }

  @Command
  fun open(invoke: Invoke) {
    if (!YouTubeLoginState.open) {
      YouTubeLoginState.open = true
      activity.startActivity(Intent(activity, YouTubeLoginActivity::class.java))
    }
    invoke.resolve()
  }

  @Command
  fun status(invoke: Invoke) {
    val result = JSObject()
    result.put("open", YouTubeLoginState.open)
    result.put("cookies", cookieHeader())
    invoke.resolve(result)
  }

  @Command
  fun close(invoke: Invoke) {
    YouTubeLoginActivity.finishIfOpen()
    invoke.resolve()
  }

  /** A hidden WebView loads the site, which makes the service issue fresh cookies; they are read back. */
  @SuppressLint("SetJavaScriptEnabled")
  @Command
  fun refresh(invoke: Invoke) {
    main.post {
      val webView = WebView(activity)
      var answered = false
      fun finish(error: String?) {
        if (answered) return
        answered = true
        val header = cookieHeader()
        webView.stopLoading()
        webView.destroy()
        if (error != null) {
          invoke.reject(error)
        } else {
          val result = JSObject()
          result.put("cookies", header)
          invoke.resolve(result)
        }
      }
      CookieManager.getInstance().setAcceptCookie(true)
      CookieManager.getInstance().setAcceptThirdPartyCookies(webView, true)
      webView.settings.javaScriptEnabled = true
      webView.settings.domStorageEnabled = true
      webView.webViewClient = object : WebViewClient() {
        override fun onPageFinished(view: WebView?, url: String?) {
          // The service rotates cookies from scripts that run after the load event.
          main.postDelayed({ finish(null) }, 3000)
        }
      }
      main.postDelayed({ finish("refresh_timeout") }, 25000)
      webView.loadUrl("https://music.youtube.com/")
    }
  }

  // ---- Keystore ----------------------------------------------------------------------------

  private fun key(): SecretKey {
    val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    (store.getKey(KEY_ALIAS, null) as? SecretKey)?.let { return it }
    val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
    generator.init(
      KeyGenParameterSpec.Builder(KEY_ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
        .setKeySize(256)
        .build()
    )
    return generator.generateKey()
  }

  /** `data` (base64) in, AES-GCM `iv + ciphertext` (base64) out. */
  @Command
  fun protect(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(BlobArgs::class.java)
      val cipher = Cipher.getInstance("AES/GCM/NoPadding")
      cipher.init(Cipher.ENCRYPT_MODE, key())
      val sealed = cipher.iv + cipher.doFinal(Base64.decode(args.data, Base64.NO_WRAP))
      val result = JSObject()
      result.put("data", Base64.encodeToString(sealed, Base64.NO_WRAP))
      invoke.resolve(result)
    } catch (error: Exception) {
      invoke.reject("keystore_protect_failed")
    }
  }

  @Command
  fun unprotect(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(BlobArgs::class.java)
      val blob = Base64.decode(args.data, Base64.NO_WRAP)
      val cipher = Cipher.getInstance("AES/GCM/NoPadding")
      cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, blob, 0, IV_BYTES))
      val plain = cipher.doFinal(blob, IV_BYTES, blob.size - IV_BYTES)
      val result = JSObject()
      result.put("data", Base64.encodeToString(plain, Base64.NO_WRAP))
      invoke.resolve(result)
    } catch (error: Exception) {
      invoke.reject("keystore_unprotect_failed")
    }
  }

  private companion object {
    const val KEY_ALIAS = "vibedeck-youtube-session"
    const val IV_BYTES = 12
  }
}
