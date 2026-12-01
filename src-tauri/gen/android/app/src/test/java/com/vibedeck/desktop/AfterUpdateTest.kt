package com.vibedeck.desktop

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AfterUpdateTest {
  private val asked = 1_000_000_000L
  private val minute = 60_000L

  @Test
  fun theUpdateAskedForFromTheApp() {
    assertTrue(isAskedUpdate(asked, asked + minute, 10002, 10003))
  }

  @Test
  fun anInstallNobodyAskedForFromTheApp() {
    assertFalse(isAskedUpdate(0, asked, 0, 10003))
  }

  @Test
  fun muchLaterItIsSomebodyElsesInstall() {
    assertFalse(isAskedUpdate(asked, asked + 31 * minute, 10002, 10003))
  }

  @Test
  fun theSameVersionAgainOrAClockSetBack() {
    assertFalse(isAskedUpdate(asked, asked + minute, 10003, 10003))
    assertFalse(isAskedUpdate(asked, asked - minute, 10002, 10003))
  }
}
