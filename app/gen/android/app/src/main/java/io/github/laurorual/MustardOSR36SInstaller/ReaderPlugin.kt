// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.laurorual.MustardOSR36SInstaller

import android.app.Activity
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.hardware.usb.UsbConstants
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbManager
import android.os.ParcelFileDescriptor
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
class OpenArgs {
  lateinit var id: String
}

@InvokeArg
class InstallArgs {
  lateinit var path: String
}

@InvokeArg
class BusyArgs {
  var on: Boolean = false
}

/** The card readers on the phone's USB port. Rust does the rest. */
@TauriPlugin
class ReaderPlugin(private val activity: Activity) : Plugin(activity) {
  private val usb = activity.getSystemService(Context.USB_SERVICE) as UsbManager
  /** Asked once each time a reader is plugged in: Android gives it a new name. */
  private val asked = mutableSetOf<String>()
  private val stay = object : OnBackPressedCallback(false) {
    override fun handleOnBackPressed() {}
  }

  init {
    activity.runOnUiThread { (activity as ComponentActivity).onBackPressedDispatcher.addCallback(stay) }
  }

  private fun isReader(d: UsbDevice) = (0 until d.interfaceCount).map { d.getInterface(it) }.any {
    it.interfaceClass == UsbConstants.USB_CLASS_MASS_STORAGE && it.interfaceSubclass == 6 && it.interfaceProtocol == 0x50
  }

  @Command
  fun readers(invoke: Invoke) {
    val found = usb.deviceList.values.filter(::isReader)
    val (allowed, others) = found.partition(usb::hasPermission)
    asked.retainAll(others.map { it.deviceName }.toSet())
    others.firstOrNull { it.deviceName !in asked }?.let {
      asked.add(it.deviceName)
      val answer = Intent("reader-permission").setPackage(activity.packageName)
      usb.requestPermission(it, PendingIntent.getBroadcast(activity, 0, answer, PendingIntent.FLAG_IMMUTABLE))
    }
    invoke.resolve(JSObject().put("ids", JSArray(allowed.map { it.deviceName })))
  }

  /** The open reader, as a file descriptor that now belongs to Rust. */
  @Command
  fun open(invoke: Invoke) {
    val id = invoke.parseArgs(OpenArgs::class.java).id
    val device = usb.deviceList[id]
    val connection = if (device != null && usb.hasPermission(device)) usb.openDevice(device) else null
    if (connection == null) return invoke.reject("the reader can't be opened")
    val fd = ParcelFileDescriptor.fromFd(connection.fileDescriptor).detachFd()
    connection.close()
    invoke.resolve(JSObject().put("fd", fd))
  }

  /** This app's update: Android shows its own question, and does the rest. */
  @Command
  fun install(invoke: Invoke) {
    val apk = File(invoke.parseArgs(InstallArgs::class.java).path)
    val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", apk)
    val ask = Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive")
    activity.startActivity(ask.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
    invoke.resolve()
  }

  /** While the card is written: the screen stays on and "back" does nothing. */
  @Command
  fun busy(invoke: Invoke) {
    val on = invoke.parseArgs(BusyArgs::class.java).on
    activity.runOnUiThread {
      stay.isEnabled = on
      val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
      if (on) activity.window.addFlags(flag) else activity.window.clearFlags(flag)
      invoke.resolve()
    }
  }
}
