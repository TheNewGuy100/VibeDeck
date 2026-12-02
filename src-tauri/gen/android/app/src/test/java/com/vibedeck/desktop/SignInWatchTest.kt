package com.vibedeck.desktop

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SignInWatchTest {
  private val home = "https://music.youtube.com/"
  private val signedIn = "VISITOR=1; SAPISID=x"

  @Test
  fun needsBothThePlaceAndTheCookie() {
    assertTrue(isSignedIn(home, signedIn))
    assertTrue(isSignedIn("https://music.youtube.com/library?x=1", "__Secure-3PAPISID=x"))
    assertFalse(isSignedIn(home, "VISITOR=1"))
    assertFalse(isSignedIn(home, null))
    // The cookie is already there on the way, before YouTube Music is reached.
    assertFalse(isSignedIn("https://www.youtube.com/signin", signedIn))
    assertFalse(isSignedIn("https://accounts.google.com/v3/signin/identifier?continue=https://music.youtube.com/", signedIn))
    assertFalse(isSignedIn("https://music.youtube.com.example.org/", signedIn))
    // A name that only contains the cookie's is another cookie.
    assertFalse(isSignedIn(home, "NOTSAPISID=x"))
  }

  @Test
  fun closesOnlyAfterSeeingItInARow() {
    val watch = SignInWatch(needed = 3)
    val seen = listOf(home, home, "https://www.youtube.com/", home, home, home).map { watch.check(it, signedIn) }
    assertEquals(listOf(false, false, false, false, false, true), seen)
  }
}
