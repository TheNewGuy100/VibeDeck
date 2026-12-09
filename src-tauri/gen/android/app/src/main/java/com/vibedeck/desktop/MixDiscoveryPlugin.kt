package com.vibedeck.desktop

import android.app.Activity
import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Handler
import android.os.Looper
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.util.ArrayDeque

@InvokeArg
class FindHostArgs {
  var key: String = ""
  var timeoutMs: Long = 3000
}

private const val SERVICE_TYPE = "_vibedeck-link._tcp."

/**
 * Finds the host of a Mix Room on the local network by its announcement (mDNS, through NsdManager). The host is
 * known by its key, which the announcement carries; whatever else announces the same service type is ignored.
 */
@TauriPlugin
class MixDiscoveryPlugin(private val activity: Activity) : Plugin(activity) {
  @Command
  fun find(invoke: Invoke) {
    val args = invoke.parseArgs(FindHostArgs::class.java)
    val manager = activity.applicationContext.getSystemService(Context.NSD_SERVICE) as? NsdManager
    if (manager == null || args.key.isEmpty()) {
      invoke.reject("unsupported")
      return
    }
    // Everything happens on the main thread, one resolve at a time: NsdManager refuses overlapping ones.
    val main = Handler(Looper.getMainLooper())
    val waiting = ArrayDeque<NsdServiceInfo>()
    var finished = false
    var resolving = false
    var discovery: NsdManager.DiscoveryListener? = null

    fun finish(found: NsdServiceInfo?) {
      if (finished) return
      finished = true
      try {
        discovery?.let { manager.stopServiceDiscovery(it) }
      } catch (_: Exception) {
      }
      val result = JSObject()
      result.put("found", found != null)
      val addresses = JSArray()
      found?.host?.hostAddress?.let { addresses.put(it) }
      result.put("addresses", addresses)
      result.put("port", found?.port ?: 0)
      invoke.resolve(result)
    }

    fun pump() {
      if (finished || resolving) return
      val next = waiting.poll() ?: return
      resolving = true
      @Suppress("DEPRECATION")
      manager.resolveService(next, object : NsdManager.ResolveListener {
        override fun onResolveFailed(info: NsdServiceInfo, errorCode: Int) {
          main.post { resolving = false; pump() }
        }

        override fun onServiceResolved(info: NsdServiceInfo) {
          main.post {
            resolving = false
            val key = info.attributes["k"]?.let { String(it, Charsets.UTF_8) }
            if (key == args.key) finish(info) else pump()
          }
        }
      })
    }

    discovery = object : NsdManager.DiscoveryListener {
      override fun onDiscoveryStarted(serviceType: String) {}
      override fun onServiceFound(info: NsdServiceInfo) {
        main.post { waiting.add(info); pump() }
      }
      override fun onServiceLost(info: NsdServiceInfo) {}
      override fun onDiscoveryStopped(serviceType: String) {}
      override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
        main.post { finish(null) }
      }
      override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {}
    }
    main.postDelayed({ finish(null) }, args.timeoutMs.coerceIn(500, 10_000))
    try {
      manager.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, discovery)
    } catch (_: Exception) {
      main.post { finish(null) }
    }
  }
}
