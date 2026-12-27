// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.laurorual.MustardOSR36SInstaller

import android.app.Activity
import android.app.PendingIntent
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.hardware.usb.UsbConstants
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbManager
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.ParcelFileDescriptor
import android.provider.MediaStore
import android.util.Log
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.annotation.RequiresApi
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.io.FileNotFoundException

@InvokeArg
class OpenArgs {
  lateinit var id: String
}

@InvokeArg
class InstallArgs {
  lateinit var path: String
}

@InvokeArg
class ReportArgs {
  lateinit var name: String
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
  /** The log in Downloads, while an operation writes it. */
  private var log: String? = null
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

  /** The operation's log, empty. In Downloads; before Android 10 that needs a
   *  permission, so there it is in the app's own folder. */
  @Command
  fun report(invoke: Invoke) {
    val name = invoke.parseArgs(ReportArgs::class.java).name
    val answer = JSObject().put("system", "Android ${Build.VERSION.RELEASE}, ${Build.MANUFACTURER} ${Build.MODEL}")
    try {
      val (file, place) = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) inDownloads(name) else inOwnFolder(name)
      answer.put("fd", file.detachFd()).put("place", place)
    } catch (e: Exception) {
      Log.w("reader", "no log", e)
    }
    invoke.resolve(answer)
  }

  private fun inOwnFolder(name: String): Pair<ParcelFileDescriptor, String> {
    val file = File(activity.getExternalFilesDir(null) ?: activity.filesDir, name)
    val mode = ParcelFileDescriptor.MODE_WRITE_ONLY or ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_TRUNCATE
    return Pair(ParcelFileDescriptor.open(file, mode), file.path)
  }

  /** Android shows an app only its own files there, and this is the only one. */
  @RequiresApi(Build.VERSION_CODES.Q)
  private fun inDownloads(name: String): Pair<ParcelFileDescriptor, String> {
    val store = activity.contentResolver
    val all = MediaStore.Downloads.EXTERNAL_CONTENT_URI
    fun empty(uri: Uri) = store.openFileDescriptor(uri, "wt") ?: throw FileNotFoundException(name)
    val old = store.query(all, arrayOf(MediaStore.Downloads._ID), "${MediaStore.Downloads.OWNER_PACKAGE_NAME} = ?", arrayOf(activity.packageName), null)
      ?.use { if (it.moveToFirst()) Uri.withAppendedPath(all, it.getString(0)) else null }
    var uri = old
    var file = try { old?.let(::empty) } catch (e: Exception) { store.delete(old!!, null, null); null }
    if (file == null) {
      val values = ContentValues()
      values.put(MediaStore.Downloads.DISPLAY_NAME, name)
      values.put(MediaStore.Downloads.MIME_TYPE, "text/plain")
      uri = store.insert(all, values) ?: throw FileNotFoundException(name)
      file = empty(uri)
    }
    // the name may have got a number: another copy of this app left its own
    val place = store.query(uri!!, arrayOf(MediaStore.Downloads.RELATIVE_PATH, MediaStore.Downloads.DISPLAY_NAME, MediaStore.Downloads.DATA), null, null, null)
      ?.use { if (it.moveToFirst()) { log = it.getString(2); it.getString(0) + it.getString(1) } else null }
    return Pair(file, place ?: name)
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

  /** While the card is written: the screen stays on and "back" does nothing.
   *  At the end Android reads the log's size again: other apps would get only
   *  its first lines. */
  @Command
  fun busy(invoke: Invoke) {
    val on = invoke.parseArgs(BusyArgs::class.java).on
    if (!on) log?.let { MediaScannerConnection.scanFile(activity, arrayOf(it), arrayOf("text/plain"), null) }
    activity.runOnUiThread {
      stay.isEnabled = on
      val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
      if (on) activity.window.addFlags(flag) else activity.window.clearFlags(flag)
      invoke.resolve()
    }
  }
}
