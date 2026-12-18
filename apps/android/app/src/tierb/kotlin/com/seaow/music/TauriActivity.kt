package com.seaow.music

import android.webkit.WebView
import androidx.appcompat.app.AppCompatActivity

/**
 * Standalone Tier B host base activity keeping [MainActivity] source-compatible when compiled
 * directly by the native `apps/android/` Gradle project outside Tauri's generated `gen/android/`.
 */
open class TauriActivity : AppCompatActivity() {
    open fun onWebViewCreate(webView: WebView) {}
}
