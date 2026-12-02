package com.vibedeck.desktop

import java.net.URI

/** The cookies that mark a sign-in: the same two the Rust side asks for (`has_auth_cookie`). Names only. */
private val SIGN_IN_COOKIES = setOf("SAPISID", "__Secure-3PAPISID")

/** Whether the sign-in screen has done its job: on YouTube Music itself, with the account's cookie there. */
fun isSignedIn(address: String?, cookies: String?): Boolean {
  if (address == null || cookies == null) return false
  val uri = try {
    URI(address)
  } catch (_: Exception) {
    return false
  }
  if (uri.scheme != "https" || uri.host != "music.youtube.com") return false
  return cookies.split(";").any { it.substringBefore("=").trim() in SIGN_IN_COOKIES }
}

/**
 * Asked over and over while the screen is open; says when to close it. It has to be seen [needed] times in a
 * row, so that a page passed through on the way does not close the screen while cookies are still arriving.
 */
class SignInWatch(private val needed: Int = 3) {
  private var seen = 0

  fun check(address: String?, cookies: String?): Boolean {
    seen = if (isSignedIn(address, cookies)) seen + 1 else 0
    return seen >= needed
  }
}
