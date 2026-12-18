package com.seaow.music

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.webkit.JavascriptInterface
import org.json.JSONObject
import java.io.File
import java.io.FileInputStream
import java.security.MessageDigest

/**
 * Exposes the `window.__SEAOW_ANDROID__` `@JavascriptInterface` bridge to the main Tauri `WebView`.
 *
 * Security invariant:
 * - 100% of `@JavascriptInterface` methods verify the caller origin via `activity.runIfTrusted`,
 *   `MainActivity.trustedMainWebView()`, or `activity.isTrustedBridgeSync()` before acting on or
 *   returning native state.
 * - All exposed method names and signatures are part of the stable Web <-> Android contract.
 */
internal class AndroidWebViewBridge(private val activity: MainActivity) {

    @JavascriptInterface
    fun refreshYoutubeCookies(requestId: String) {
        if (!requestId.matches(Regex("[0-9]{1,12}"))) return
        activity.runIfTrusted {
            activity.authFlow.refreshYoutubeCookies(requestId)
        }
    }

    @JavascriptInterface
    fun openAuth(url: String) {
        activity.runIfTrusted {
            activity.authFlow.openAuth(url)
        }
    }

    @JavascriptInterface
    fun clearCookies() {
        activity.runIfTrusted {
            activity.authFlow.clearCookies()
        }
    }

    @JavascriptInterface
    fun updateMedia(payloadJson: String) {
        activity.runIfTrusted {
            AndroidMediaDispatch.handleUpdateMedia(activity, payloadJson)
        }
    }

    @JavascriptInterface
    fun setPlaybackActive(active: Boolean) {
        activity.runIfTrusted {
            AndroidMediaDispatch.handleSetPlaybackActive(activity, active)
        }
    }

    @JavascriptInterface
    fun updateMediaCatalog(catalogJson: String) {
        if (catalogJson.length > 262_144) return
        activity.runIfTrusted {
            AndroidMediaDispatch.handleUpdateMediaCatalog(activity, catalogJson)
        }
    }

    @JavascriptInterface
    fun getAudioOutputs(): String {
        if (!activity.isTrustedBridgeSync()) return "{\"volumePercent\":70,\"outputs\":[]}"
        return activity.bluetoothRouter.buildAudioOutputsJson()
    }

    @JavascriptInterface
    fun selectAudioOutput(outputId: String): Boolean {
        if (!activity.isTrustedBridgeSync()) return false
        val safeId = outputId.trim().take(128)
        if (safeId.isEmpty()) return false
        activity.runIfTrusted {
            activity.bluetoothRouter.selectAudioOutput(safeId)
        }
        return true
    }

    @JavascriptInterface
    fun setStreamVolume(percent: Int) {
        activity.runIfTrusted {
            activity.bluetoothRouter.setStreamVolume(percent)
        }
    }

    @JavascriptInterface
    fun setFocusMode(enabled: Boolean) {
        activity.runIfTrusted {
            activity.setFocusMode(enabled)
        }
    }

    @JavascriptInterface
    fun setCarMode(enabled: Boolean) {
        activity.runIfTrusted {
            activity.setCarMode(enabled)
        }
    }

    @JavascriptInterface
    fun setCarModeAutoOffBluetooth(enabled: Boolean) {
        activity.runIfTrusted {
            activity.setCarModeAutoOffBluetooth(enabled)
        }
    }

    @JavascriptInterface
    fun setClipMode(enabled: Boolean) {
        activity.runIfTrusted {
            activity.setClipMode(enabled)
        }
    }

    @JavascriptInterface
    fun setVideoFullscreen(enabled: Boolean) {
        activity.runIfTrusted {
            activity.setVideoFullscreen(enabled)
        }
    }

    @JavascriptInterface
    fun openExternalUrl(url: String) {
        if (!AndroidSecurityPolicy.isExternalWebUrl(url)) return
        activity.runIfTrusted {
            try {
                val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                activity.startActivity(intent)
            } catch (_: Throwable) {
            }
        }
    }

    @JavascriptInterface
    fun openStoreListing() {
        activity.runIfTrusted {
            val decision = AndroidUpdateController.get(activity).distributionDecision()
            val target = AndroidDistributionPolicy.storeTarget(
                decision.storeKind,
                activity.packageName,
                Build.MANUFACTURER ?: ""
            )
            val openedDeepLink = target.deepLinkUri?.let { deepUri ->
                runCatching {
                    val intent = Intent(Intent.ACTION_VIEW, Uri.parse(deepUri)).apply {
                        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    activity.startActivity(intent)
                    true
                }.getOrDefault(false)
            } ?: false
            if (!openedDeepLink && AndroidSecurityPolicy.isExternalWebUrl(target.webFallbackUri)) {
                runCatching {
                    val intent = Intent(Intent.ACTION_VIEW, Uri.parse(target.webFallbackUri)).apply {
                        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    activity.startActivity(intent)
                }
            }
        }
    }

    @JavascriptInterface
    fun getAppBuildInfo(): String {
        if (!activity.isTrustedBridgeSync()) return "{}"
        return try {
            val pkgInfo = activity.packageManager.getPackageInfo(activity.packageName, 0)
            val vName = pkgInfo.versionName ?: ""
            val vCode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                pkgInfo.longVersionCode
            } else {
                @Suppress("DEPRECATION")
                pkgInfo.versionCode.toLong()
            }
            val lastUpdate = pkgInfo.lastUpdateTime
            val apkSha = getInstalledApkSha256(lastUpdate)
            val controller = AndroidUpdateController.get(activity)
            val decision = controller.distributionDecision()
            var installingPackage: String? = null
            var initiatingPackage: String? = null
            var updateOwnerPackage: String? = null
            runCatching {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    val info = activity.packageManager.getInstallSourceInfo(activity.packageName)
                    installingPackage = info.installingPackageName
                    initiatingPackage = info.initiatingPackageName
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                        updateOwnerPackage = info.updateOwnerPackageName
                    }
                } else {
                    @Suppress("DEPRECATION")
                    installingPackage = activity.packageManager.getInstallerPackageName(activity.packageName)
                }
            }
            JSONObject().apply {
                put("versionName", vName)
                put("versionCode", vCode)
                put("lastUpdateTime", lastUpdate)
                put("apkSha256", apkSha)
                put("androidSdk", Build.VERSION.SDK_INT)
                put("androidRelease", Build.VERSION.RELEASE)
                put("deviceManufacturer", Build.MANUFACTURER)
                put("deviceModel", Build.MODEL)
                put("deviceName", activity.bluetoothRouter.resolveUserDeviceName())
                put("installingPackageName", installingPackage ?: "")
                put("initiatingPackageName", initiatingPackage ?: "")
                put("updateOwnerPackageName", updateOwnerPackage ?: "")
                put("distributionFlavor", decision.flavor)
                put("isStoreManaged", decision.isStoreManaged)
                put("allowsApkSideload", decision.allowsDirectApkSideload)
                put("storeKind", decision.storeKind)
                put("storeName", decision.storeName)
            }.toString()
        } catch (_: Throwable) {
            "{}"
        }
    }

    @JavascriptInterface
    fun downloadAndInstallUpdate(apkUrl: String, expectedSha256: String) {
        activity.runIfTrusted {
            AndroidUpdateController.get(activity).prepare(apkUrl, expectedSha256)
        }
    }

    @JavascriptInterface
    fun installPreparedUpdate() {
        activity.runIfTrusted {
            AndroidUpdateController.get(activity).installPrepared()
        }
    }

    @JavascriptInterface
    fun getUpdateState(): String {
        if (!activity.isTrustedBridgeSync()) return "{}"
        return AndroidUpdateController.get(activity).snapshot()
    }

    @JavascriptInterface
    fun getUpdateDiagnostics(): String {
        if (!activity.isTrustedBridgeSync()) return "{}"
        return AndroidUpdateController.get(activity).diagnosticSnapshot()
    }

    @JavascriptInterface
    fun retryUpdateConfirmation() {
        activity.runIfTrusted {
            AndroidUpdateController.get(activity).retryConfirmation()
        }
    }

    @JavascriptInterface
    fun cancelUpdate() {
        activity.runIfTrusted {
            AndroidUpdateController.get(activity).cancel()
        }
    }

    @JavascriptInterface
    fun dismissUpdateResult() {
        activity.runIfTrusted {
            AndroidUpdateController.get(activity).dismiss()
        }
    }

    @JavascriptInterface
    fun consumePendingDeepLink(): String {
        if (!activity.isTrustedBridgeSync()) return ""
        return activity.consumePendingDeepLinkValue()
    }

    private fun computeFileSha256(file: File): String? {
        return try {
            val digest = MessageDigest.getInstance("SHA-256")
            FileInputStream(file).use { fis ->
                val buffer = ByteArray(64 * 1024)
                var read: Int
                while (fis.read(buffer).also { read = it } != -1) {
                    digest.update(buffer, 0, read)
                }
            }
            digest.digest().joinToString("") { "%02x".format(it) }
        } catch (_: Throwable) {
            null
        }
    }

    private fun getInstalledApkSha256(lastUpdateTime: Long): String {
        return try {
            val srcPath = activity.applicationInfo?.sourceDir ?: return ""
            val apkFile = File(srcPath)
            if (!apkFile.isFile) return ""
            val cacheKey = "${lastUpdateTime}:${apkFile.length()}:${apkFile.lastModified()}"
            val prefs = activity.getSharedPreferences("seaow_update_prefs", Context.MODE_PRIVATE)
            if (prefs.getString("apk_cache_key", null) == cacheKey) {
                val cached = prefs.getString("apk_sha256", null)
                if (!cached.isNullOrBlank()) return cached
            }
            val sha = computeFileSha256(apkFile) ?: return ""
            prefs.edit()
                .putString("apk_cache_key", cacheKey)
                .putString("apk_sha256", sha)
                .apply()
            sha
        } catch (_: Throwable) {
            ""
        }
    }
}
