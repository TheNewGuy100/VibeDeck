package com.vibedeck.desktop

/**
 * Where the platform reports to the downloads' backend (`android_download.rs` implements
 * [nativeCommand]): the notification's pause and continue buttons (`pause`, `resume`), the system's
 * time limit for the download service (`timeout`), and whether the network is metered
 * (`metered`, with `value` 1 or 0).
 */
object DownloadBridge {
  @JvmStatic
  external fun nativeCommand(command: String, value: Long)

  // One thread, in order: the backend's handler logs and emits events to the window, which can need the
  // main thread, so a command must never be delivered from it (that is how the app stopped responding).
  private val commands = java.util.concurrent.Executors.newSingleThreadExecutor { task ->
    Thread(task, "download-bridge").apply { isDaemon = true }
  }

  fun send(command: String, value: Long = 0) {
    commands.execute {
      try {
        nativeCommand(command, value)
      } catch (_: UnsatisfiedLinkError) {
        // The native library is not loaded yet (the process is still starting): nothing to tell.
      }
    }
  }
}
