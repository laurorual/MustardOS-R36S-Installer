// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.laurorual.MustardOSR36SInstaller

import android.graphics.Color
import android.os.Bundle
import android.view.View
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    // the page is always dark: light icons in the system's bars
    val dark = SystemBarStyle.dark(Color.TRANSPARENT)
    enableEdgeToEdge(dark, dark)
    super.onCreate(savedInstanceState)
    // the page stays clear of the bars, the camera hole and the keyboard:
    // older WebViews don't tell it where those are
    val content = findViewById<View>(android.R.id.content)
    content.setBackgroundColor(Color.rgb(0x1b, 0x1a, 0x17))
    ViewCompat.setOnApplyWindowInsetsListener(content) { v, all ->
      val i = all.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime())
      v.setPadding(i.left, i.top, i.right, i.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }
}
