package com.asarua.hw_share

import android.os.Bundle
import android.view.View
import androidx.activity.enableEdgeToEdge
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)

    // Some Android WebViews report zero CSS safe-area insets even under the navigation bar.
    val content = requireNotNull(findViewById<View>(android.R.id.content))
    val edges = WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val safe = insets.getInsets(edges)
      view.setPadding(safe.left, safe.top, safe.right, safe.bottom)

      // Avoid double padding in newer WebViews and keep forwarding keyboard updates.
      WindowInsetsCompat.Builder(insets).setInsets(edges, Insets.NONE).build()
    }
    ViewCompat.requestApplyInsets(content)
  }
}
