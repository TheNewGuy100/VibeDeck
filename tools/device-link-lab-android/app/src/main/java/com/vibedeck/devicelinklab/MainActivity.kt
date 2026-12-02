package com.vibedeck.devicelinklab

import android.app.Activity
import android.content.Context
import android.graphics.Typeface
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.util.Log
import android.view.ViewGroup
import android.widget.Button
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import java.io.BufferedReader
import java.io.InputStreamReader
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import kotlin.concurrent.thread

/**
 * Lab for the device link (docs/device-link.md), the Android side of tools/device-link-lab: the same service
 * (`_vibedeck-lab._tcp`), announced and searched with Android's own NsdManager, and the same one-line TCP echo.
 * It answers: does the phone find the PC (and the PC the phone), how fast, and does the connection that follows work?
 * Nothing here is the app: no account, no music, nothing is stored.
 */
class MainActivity : Activity() {
  private val serviceType = "_vibedeck-lab._tcp."
  private lateinit var nsd: NsdManager
  private lateinit var output: TextView
  private lateinit var scroll: ScrollView
  private lateinit var multicastBox: CheckBox

  private var server: ServerSocket? = null
  private var registration: NsdManager.RegistrationListener? = null
  private var discovery: NsdManager.DiscoveryListener? = null
  private var multicast: WifiManager.MulticastLock? = null
  private var ownName: String? = null
  private var startedAt = SystemClock.elapsedRealtime()

  // NsdManager resolves one service at a time: a second resolve while one is active fails with FAILURE_ALREADY_ACTIVE.
  private val lock = Any()
  private val toResolve = ArrayDeque<NsdServiceInfo>()
  private var resolving = false

  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    nsd = getSystemService(Context.NSD_SERVICE) as NsdManager

    val buttons = LinearLayout(this).apply {
      orientation = LinearLayout.HORIZONTAL
      addView(button("Host") { startHost() })
      addView(button("Find") { startFind() })
      addView(button("Stop") { stopAll() })
      addView(button("Clear") { output.text = "" })
    }
    multicastBox = CheckBox(this).apply {
      text = "Hold the multicast lock while running"
      isChecked = true
    }
    output = TextView(this).apply {
      typeface = Typeface.MONOSPACE
      textSize = 11f
      setTextIsSelectable(true)
    }
    scroll = ScrollView(this).apply { addView(output) }

    setContentView(LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      setPadding(24, 24, 24, 24)
      addView(buttons)
      addView(multicastBox)
      addView(scroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
    })
    say("Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}), ${Build.MODEL}")
  }

  override fun onDestroy() {
    stopAll()
    super.onDestroy()
  }

  private fun button(label: String, action: () -> Unit) =
    Button(this).apply { text = label; setOnClickListener { action() } }

  /** One line on screen and in Logcat (tag DeviceLinkLab), with the time since the last Host or Find. */
  private fun say(text: String) {
    val line = "[%6d ms] %s".format(SystemClock.elapsedRealtime() - startedAt, text)
    Log.i("DeviceLinkLab", line)
    runOnUiThread {
      output.append(line + "\n")
      scroll.post { scroll.fullScroll(ScrollView.FOCUS_DOWN) }
    }
  }

  private fun holdMulticast() {
    if (!multicastBox.isChecked || multicast?.isHeld == true) return
    val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
    multicast = wifi.createMulticastLock("device-link-lab").apply { setReferenceCounted(false); acquire() }
    say("multicast lock held")
  }

  private fun startHost() {
    if (server != null) return say("already hosting")
    startedAt = SystemClock.elapsedRealtime()
    holdMulticast()
    val socket = ServerSocket(0)
    server = socket
    thread(name = "lab-accept") {
      while (!socket.isClosed) {
        val client = try { socket.accept() } catch (_: Exception) { break }
        thread(name = "lab-answer") { answer(client) }
      }
    }
    val id = "%08x".format(System.nanoTime().toInt())
    val info = NsdServiceInfo().apply {
      serviceName = "lab-android-$id"
      serviceType = this@MainActivity.serviceType
      port = socket.localPort
      setAttribute("v", "1")
      setAttribute("id", id)
    }
    registration = object : NsdManager.RegistrationListener {
      override fun onServiceRegistered(registered: NsdServiceInfo) {
        ownName = registered.serviceName
        say("advertising ${registered.serviceName} on port ${socket.localPort}")
      }
      override fun onRegistrationFailed(failed: NsdServiceInfo, code: Int) = say("advertising failed, error $code")
      override fun onServiceUnregistered(gone: NsdServiceInfo) = say("advertising stopped")
      override fun onUnregistrationFailed(failed: NsdServiceInfo, code: Int) = say("stopping the advertising failed, error $code")
    }
    nsd.registerService(info, NsdManager.PROTOCOL_DNS_SD, registration)
  }

  private fun answer(client: Socket) {
    client.use {
      it.soTimeout = 5000
      val line = BufferedReader(InputStreamReader(it.getInputStream())).readLine() ?: return
      it.getOutputStream().write("pong $line\n".toByteArray())
      say("answered ${it.inetAddress.hostAddress}: $line")
    }
  }

  private fun startFind() {
    if (discovery != null) return say("already searching")
    startedAt = SystemClock.elapsedRealtime()
    holdMulticast()
    discovery = object : NsdManager.DiscoveryListener {
      override fun onDiscoveryStarted(type: String) = say("searching $type")
      override fun onServiceFound(found: NsdServiceInfo) {
        val mine = found.serviceName == ownName
        say("found ${found.serviceName}${if (mine) " (this phone)" else ""}")
        if (!mine) enqueue(found)
      }
      override fun onServiceLost(lost: NsdServiceInfo) = say("gone  ${lost.serviceName}")
      override fun onDiscoveryStopped(type: String) = say("search stopped")
      override fun onStartDiscoveryFailed(type: String, code: Int) {
        discovery = null
        say("search failed to start, error $code")
      }
      override fun onStopDiscoveryFailed(type: String, code: Int) = say("stopping the search failed, error $code")
    }
    nsd.discoverServices(serviceType, NsdManager.PROTOCOL_DNS_SD, discovery)
  }

  private fun enqueue(found: NsdServiceInfo) {
    synchronized(lock) { toResolve.addLast(found) }
    resolveNext()
  }

  @Suppress("DEPRECATION")
  private fun resolveNext() {
    val next = synchronized(lock) {
      if (resolving) return
      val head = toResolve.removeFirstOrNull() ?: return
      resolving = true
      head
    }
    nsd.resolveService(next, object : NsdManager.ResolveListener {
      override fun onResolveFailed(failed: NsdServiceInfo, code: Int) {
        say("could not resolve ${failed.serviceName}, error $code")
        resolved()
      }
      override fun onServiceResolved(info: NsdServiceInfo) {
        report(info)
        resolved()
      }
    })
  }

  private fun resolved() {
    synchronized(lock) { resolving = false }
    resolveNext()
  }

  @Suppress("DEPRECATION")
  private fun report(info: NsdServiceInfo) {
    val addresses: List<InetAddress> =
      if (Build.VERSION.SDK_INT >= 34) info.hostAddresses else listOfNotNull(info.host)
    say("resolved ${info.serviceName} port ${info.port} addresses ${addresses.map { it.hostAddress }}")
    addresses.sortedBy { it.hostAddress?.contains(':') == true }.forEach { address ->
      thread(name = "lab-ping") { ping(address, info.port) }
    }
  }

  /** One line out and back. */
  private fun ping(address: InetAddress, port: Int) {
    val begin = SystemClock.elapsedRealtime()
    try {
      Socket().use {
        it.connect(InetSocketAddress(address, port), 1500)
        it.soTimeout = 1500
        it.getOutputStream().write("ping\n".toByteArray())
        val line = BufferedReader(InputStreamReader(it.getInputStream())).readLine()
        if (line?.startsWith("pong") == true) say("  ${address.hostAddress}: answered in ${SystemClock.elapsedRealtime() - begin} ms")
        else say("  ${address.hostAddress}: unexpected answer $line")
      }
    } catch (error: Exception) {
      say("  ${address.hostAddress}: ${error.javaClass.simpleName} ${error.message ?: ""}")
    }
  }

  private fun stopAll() {
    registration?.let { runCatching { nsd.unregisterService(it) } }
    registration = null
    discovery?.let { runCatching { nsd.stopServiceDiscovery(it) } }
    discovery = null
    runCatching { server?.close() }
    server = null
    ownName = null
    synchronized(lock) { toResolve.clear(); resolving = false }
    multicast?.let { if (it.isHeld) { it.release(); say("multicast lock released") } }
    multicast = null
  }
}
