package com.vibedeck.desktop

/**
 * Where the media session reports what the user asked for: the play/pause, next, previous and seek
 * buttons of the notification, the lock screen and Bluetooth headsets, and audio focus changes.
 * The Rust side (`android_media.rs`) implements [nativeCommand] and passes each command on to the
 * interface, which owns the queue.
 */
object MediaBridge {
  /** `command` is one of `play`, `pause`, `next`, `previous`, `seek` (with `positionMs`). */
  @JvmStatic
  external fun nativeCommand(command: String, positionMs: Long)

  fun send(command: String, positionMs: Long = 0) {
    try {
      nativeCommand(command, positionMs)
    } catch (_: UnsatisfiedLinkError) {
      // The native library is not loaded (the process is still starting): nothing to tell yet.
    }
  }
}
