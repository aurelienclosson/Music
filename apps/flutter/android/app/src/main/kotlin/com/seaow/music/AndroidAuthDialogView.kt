package com.seaow.music

import android.annotation.SuppressLint
import android.app.Activity
import android.app.Dialog
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Handler
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.webkit.WebSettings
import android.webkit.WebView
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

/**
 * Native fullscreen Google Sign-In / Account Switch dialog chrome for Seaow Music Mobile.
 *
 * Owns only the Android view hierarchy, localized chrome copy, transition veil failsafe timer,
 * system-bar / IME window inset handling, and deterministic `Dialog` + `WebView` teardown.
 */
@SuppressLint("SetJavaScriptEnabled")
internal class AndroidAuthDialogView(
    private val activity: Activity,
    private val isSwitchFlow: Boolean,
    private val darkTheme: Boolean = true,
    initialCopy: AndroidAuthPolicy.AuthDialogCopy,
    private val handler: Handler
) {
    private val bgColor = Color.parseColor(if (darkTheme) "#161210" else "#FFF8F4")
    private val headerBgColor = Color.parseColor(if (darkTheme) "#1D1815" else "#F5EAE2")
    private val chipBgColor = Color.parseColor(if (darkTheme) "#2C2521" else "#EFE0D5")
    private val chipBorderColor = Color.parseColor(if (darkTheme) "#4E423B" else "#D6C3B7")
    private val textPrimaryColor = Color.parseColor(if (darkTheme) "#F4EAE2" else "#211A16")
    private val textSecondaryColor = Color.parseColor(if (darkTheme) "#CEBEB3" else "#645348")
    private val primaryColor = Color.parseColor(if (darkTheme) "#F2B880" else "#784922")
    private val onPrimaryColor = Color.parseColor(if (darkTheme) "#3A1D06" else "#FFF8F4")
    private val veilBgColor = Color.parseColor(if (darkTheme) "#F2161210" else "#F2FFF8F4")

    val dialog = Dialog(activity, android.R.style.Theme_DeviceDefault_NoActionBar_Fullscreen)
    private var copy = initialCopy
    var veilVisible: Boolean = false
        private set

    private val rootLayout = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        layoutParams = ViewGroup.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT
        )
        setBackgroundColor(bgColor)
    }

    private val headerBar = LinearLayout(activity).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        layoutParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT
        )
        setPadding(dp(14), dp(12), dp(14), dp(10))
        setBackgroundColor(headerBgColor)
    }

    val closeBtn = TextView(activity).apply {
        text = copy.close
        setTextColor(textPrimaryColor)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
        gravity = Gravity.CENTER
        minHeight = dp(40)
        setPadding(dp(14), dp(8), dp(14), dp(8))
        background = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dp(20).toFloat()
            setColor(chipBgColor)
            setStroke(dp(1), chipBorderColor)
        }
    }

    private val titleView = TextView(activity).apply {
        text = if (isSwitchFlow) copy.switchTitle else copy.loginTitle
        setTextColor(textPrimaryColor)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 15.5f)
        typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
        gravity = Gravity.CENTER
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
        layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply {
            marginStart = dp(10)
            marginEnd = dp(10)
        }
    }

    val doneBtn = TextView(activity).apply {
        text = copy.continueButton
        setTextColor(onPrimaryColor)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
        typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
        gravity = Gravity.CENTER
        minHeight = dp(40)
        setPadding(dp(14), dp(8), dp(14), dp(8))
        visibility = View.INVISIBLE
        background = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dp(20).toFloat()
            setColor(primaryColor)
        }
    }

    val progressBar = ProgressBar(activity, null, android.R.attr.progressBarStyleHorizontal).apply {
        layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(3))
        max = 100
        progress = 15
        progressTintList = ColorStateList.valueOf(primaryColor)
        progressBackgroundTintList = ColorStateList.valueOf(chipBgColor)
    }

    val authWebView = WebView(activity).apply {
        layoutParams = FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT
        )
        setBackgroundColor(bgColor)
        overScrollMode = View.OVER_SCROLL_NEVER
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = true
        @Suppress("DEPRECATION")
        settings.databaseEnabled = true
        settings.useWideViewPort = true
        settings.loadWithOverviewMode = true
        settings.setSupportZoom(false)
        settings.builtInZoomControls = false
        settings.displayZoomControls = false
        settings.setSupportMultipleWindows(false)
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        settings.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        settings.userAgentString = settings.userAgentString.replace("; wv", "")
    }

    private val finalizingTitleView = TextView(activity).apply {
        text = copy.finalizingMessage
        setTextColor(textPrimaryColor)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
        typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
        gravity = Gravity.CENTER
        layoutParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT,
            ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = dp(18) }
    }

    private val finalizingSubView = TextView(activity).apply {
        text = copy.finalizingSubtitle
        setTextColor(textSecondaryColor)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
        gravity = Gravity.CENTER
        layoutParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT,
            ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = dp(6) }
    }

    private val finalizingOverlay = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        gravity = Gravity.CENTER
        layoutParams = FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT
        )
        setBackgroundColor(veilBgColor)
        setPadding(dp(28), dp(28), dp(28), dp(28))
        visibility = View.GONE
        isClickable = true
        isFocusable = true

        addView(ProgressBar(activity).apply {
            indeterminateTintList = ColorStateList.valueOf(primaryColor)
            layoutParams = LinearLayout.LayoutParams(dp(42), dp(42))
        })
        addView(finalizingTitleView)
        addView(finalizingSubView)
    }

    private val hideVeilTimeout = Runnable {
        veilVisible = false
        finalizingOverlay.visibility = View.GONE
    }

    init {
        headerBar.addView(closeBtn)
        headerBar.addView(titleView)
        headerBar.addView(doneBtn)

        val contentContainer = FrameLayout(activity).apply {
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                0,
                1f
            )
            setBackgroundColor(bgColor)
            addView(authWebView)
            addView(finalizingOverlay)
        }

        rootLayout.addView(headerBar)
        rootLayout.addView(progressBar)
        rootLayout.addView(contentContainer)

        ViewCompat.setOnApplyWindowInsetsListener(rootLayout) { _, insets ->
            val system = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
            )
            val ime = insets.getInsets(WindowInsetsCompat.Type.ime())
            val bottomPad = maxOf(system.bottom, ime.bottom)
            headerBar.setPadding(
                dp(14) + system.left,
                dp(10) + system.top,
                dp(14) + system.right,
                dp(10)
            )
            rootLayout.setPadding(0, 0, 0, bottomPad)
            insets
        }

        dialog.setContentView(rootLayout)
        dialog.window?.let { win ->
            WindowCompat.setDecorFitsSystemWindows(win, false)
            @Suppress("DEPRECATION")
            win.statusBarColor = Color.TRANSPARENT
            @Suppress("DEPRECATION")
            win.navigationBarColor = bgColor
            @Suppress("DEPRECATION")
            win.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
            WindowCompat.getInsetsController(win, rootLayout).apply {
                isAppearanceLightStatusBars = !darkTheme
                isAppearanceLightNavigationBars = !darkTheme
            }
        }
    }

    fun applyLocalizedCopy(localeTag: String?) {
        val resolved = AndroidAuthPolicy.authDialogCopy(localeTag)
        copy = resolved
        closeBtn.text = resolved.close
        titleView.text = if (isSwitchFlow) resolved.switchTitle else resolved.loginTitle
        doneBtn.text = resolved.continueButton
        finalizingTitleView.text = resolved.finalizingMessage
        finalizingSubView.text = resolved.finalizingSubtitle
    }

    fun showFinalizingVeil(isStaleAttempt: () -> Boolean) {
        if (isStaleAttempt() || veilVisible) return
        veilVisible = true
        finalizingOverlay.visibility = View.VISIBLE
        handler.removeCallbacks(hideVeilTimeout)
        // Failsafe: if YouTube asks for channel selection or consent, reveal the page again.
        handler.postDelayed(hideVeilTimeout, 7000)
    }

    fun hideFinalizingVeil() {
        handler.removeCallbacks(hideVeilTimeout)
        if (veilVisible) {
            veilVisible = false
            finalizingOverlay.visibility = View.GONE
        }
    }

    fun show(canNavigateBack: () -> Boolean, onCancel: () -> Unit) {
        dialog.setOnKeyListener { _, keyCode, event ->
            if (keyCode == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP) {
                if (canNavigateBack()) {
                    authWebView.goBack()
                    return@setOnKeyListener true
                }
            }
            false
        }
        dialog.setOnCancelListener {
            onCancel()
        }
        dialog.show()
        ViewCompat.requestApplyInsets(rootLayout)
    }

    fun safeDestroy() {
        try {
            authWebView.stopLoading()
        } catch (_: Throwable) {
        }
        try {
            (authWebView.parent as? ViewGroup)?.removeView(authWebView)
        } catch (_: Throwable) {
        }
        try {
            if (dialog.isShowing) dialog.dismiss()
        } catch (_: Throwable) {
        }
        try {
            authWebView.destroy()
        } catch (_: Throwable) {
        }
    }

    private fun dp(value: Int): Int {
        return TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            value.toFloat(),
            activity.resources.displayMetrics
        ).toInt()
    }
}
