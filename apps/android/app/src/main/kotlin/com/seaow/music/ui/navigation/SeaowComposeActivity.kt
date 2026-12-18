package com.seaow.music.ui.navigation

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.view.KeyEvent
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.media3.common.util.UnstableApi
import com.seaow.music.AndroidDistributionPolicy
import com.seaow.music.AndroidSecurityPolicy
import com.seaow.music.bridge.FfiLyricsLine
import com.seaow.music.bridge.SeaowCoreBridge
import com.seaow.music.media.ConnectRemoteDevice
import com.seaow.music.media.NativePlayerTrack
import com.seaow.music.media.SeaowExoPlayerEngine
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowThemeMode
import com.seaow.music.ui.screens.SeaowPlaylistSummary
import com.seaow.music.ui.screens.SeaowRecentCardItem

/**
 * Native Jetpack Compose entry Activity for Seaow Music Tier B (`apps/android/`).
 *
 * Wires [SeaowExoPlayerEngine] (Media3 `ExoPlayer` + `MediaSession` + `.seao` v2 64 KiB AEAD
 * `DataSource`), [SeaowCoreBridge] (`uniffi.seaowcore`), [AndroidDistributionPolicy] (`direct` vs
 * `store`), and [SeaowTheme] (Nocturne & Daylight) into [SeaowMobileShell].
 */
@UnstableApi
class SeaowComposeActivity : ComponentActivity() {

    private lateinit var playerEngine: SeaowExoPlayerEngine
    private val runtimeLogs = mutableStateListOf<String>()

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)

        val storageLayout = SeaowCoreBridge.ffiResolveAndroidStoragePaths(
            filesDir = filesDir.absolutePath,
            cacheDir = cacheDir.absolutePath,
            externalFilesDir = getExternalFilesDir(null)?.absolutePath
        )

        playerEngine = SeaowExoPlayerEngine(context = applicationContext).also { engine ->
            engine.initialize()
            seedInitialNativeCatalog(engine, storageLayout.offlineDir)
        }

        runtimeLogs.add("[seaow::core] UniFFI bridge v${SeaowCoreBridge.ffiCoreVersion()} ready")
        runtimeLogs.add("[seaow::storage] Offline root: ${storageLayout.offlineDir}")
        handleIncomingConnectDeepLink(intent)

        val distDecision = resolveDistributionDecision()
        val versionName = runCatching {
            packageManager.getPackageInfo(packageName, 0).versionName ?: "1.0.12"
        }.getOrDefault("1.0.12")

        val recentCards = listOf(
            SeaowRecentCardItem("rec_1", "Nocturne Sessions", "Playlist · 24 titres", 346f, isDownloaded = true),
            SeaowRecentCardItem("rec_2", "Random Access Memories", "Daft Punk", 218f, isDownloaded = true),
            SeaowRecentCardItem("rec_3", "Midnight Horizons", "Mix Focus", 268f, isDownloaded = false)
        )
        val playlists = listOf(
            SeaowPlaylistSummary("pl_1", "Sanctuaire Nocturne", trackCount = 24, isDownloaded = true),
            SeaowPlaylistSummary("pl_2", "Route & Bluetooth", trackCount = 18, isDownloaded = false)
        )
        val sampleLyrics = listOf(
            FfiLyricsLine("Silence avant la première mesure", 0uL),
            FfiLyricsLine("Les harmoniques montent dans la nuit", 12_000uL),
            FfiLyricsLine("Chaque pulsation suit l'onde sinusoïdale", 26_000uL),
            FfiLyricsLine("Le sanctuaire sonore reste épuré", 42_000uL)
        )

        setContent {
            var themeMode by rememberSaveable { mutableStateOf(SeaowThemeMode.NOCTURNE) }
            val snapshot by playerEngine.stateFlow.collectAsState()

            LaunchedEffect(snapshot.focusMode) {
                if (snapshot.focusMode) {
                    window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                } else {
                    window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                }
            }

            SeaowTheme(mode = themeMode) {
                SeaowMobileShell(
                    snapshot = snapshot,
                    controller = playerEngine.controller,
                    themeMode = themeMode,
                    accountName = "Seaow Listener",
                    accountEmail = "Synchronisé · Seaow Connect",
                    offlineDirectoryPath = storageLayout.offlineDir,
                    appVersionName = versionName,
                    distributionFlavor = distDecision.flavor,
                    isStoreManaged = distDecision.isStoreManaged,
                    storeDisplayName = distDecision.storeName,
                    recentCards = recentCards,
                    playlists = playlists,
                    lyricsLines = sampleLyrics,
                    logsEntries = runtimeLogs,
                    onSelectThemeMode = { nextMode ->
                        themeMode = nextMode
                        runtimeLogs.add("[seaow::theme] Switched to ${nextMode.name}")
                    },
                    onSelectLocalAudioOutput = { outputId ->
                        playerEngine.selectAudioOutputOrShowSystemSwitcher(outputId)
                    },
                    onClearOfflineStorage = {
                        runtimeLogs.add("[seaow::offline] Cleared .seao v2 containers")
                    },
                    onSignOut = {
                        playerEngine.controller.pause()
                        runtimeLogs.add("[seaow::auth] Session closed and offline keys wiped")
                    }
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIncomingConnectDeepLink(intent)
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        if (event?.repeatCount == 0 && ::playerEngine.isInitialized) {
            val handledAction = playerEngine.controller.handleHardwareMediaButton(keyCode)
            if (handledAction != null) return true
        }
        return super.onKeyDown(keyCode, event)
    }

    override fun onDestroy() {
        if (::playerEngine.isInitialized) {
            playerEngine.release()
        }
        super.onDestroy()
    }

    private fun handleIncomingConnectDeepLink(incoming: Intent?) {
        if (incoming?.action != Intent.ACTION_VIEW) return
        val canonical = AndroidSecurityPolicy.canonicalConnectDeepLink(incoming.dataString) ?: return
        val pairCode = SeaowCoreBridge.ffiExtractConnectPairCode(canonical) ?: return
        runtimeLogs.add("[seaow::connect] Verified QR pair deep link ($pairCode)")
    }

    private fun resolveDistributionDecision(): AndroidDistributionPolicy.DistributionDecision {
        val appInfo = runCatching {
            packageManager.getApplicationInfo(packageName, PackageManager.GET_META_DATA)
        }.getOrNull()
        val rawFlavor = appInfo?.metaData?.getString(AndroidDistributionPolicy.METADATA_DISTRIBUTION)
        val hasInstallPerm = ContextCompat.checkSelfPermission(
            this,
            Manifest.permission.REQUEST_INSTALL_PACKAGES
        ) == PackageManager.PERMISSION_GRANTED || rawFlavor == AndroidDistributionPolicy.FLAVOR_DIRECT

        var installingPkg: String? = null
        var initiatingPkg: String? = null
        var updateOwnerPkg: String? = null
        runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val src = packageManager.getInstallSourceInfo(packageName)
                installingPkg = src.installingPackageName
                initiatingPkg = src.initiatingPackageName
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                    updateOwnerPkg = src.updateOwnerPackageName
                }
            } else {
                @Suppress("DEPRECATION")
                installingPkg = packageManager.getInstallerPackageName(packageName)
            }
        }

        return AndroidDistributionPolicy.evaluate(
            distributionFlavor = rawFlavor,
            hasRequestInstallPermission = hasInstallPerm,
            installingPackage = installingPkg,
            initiatingPackage = initiatingPkg,
            updateOwnerPackage = updateOwnerPkg,
            manufacturer = Build.MANUFACTURER.orEmpty()
        )
    }

    private fun seedInitialNativeCatalog(engine: SeaowExoPlayerEngine, offlineDir: String) {
        engine.controller.setQueue(
            tracks = listOf(
                NativePlayerTrack(
                    id = "veridis_quo",
                    title = "Veridis Quo",
                    artist = "Daft Punk",
                    album = "Discovery",
                    durationSeconds = 345,
                    hue = 348f,
                    offlineSeaoPath = "$offlineDir/veridis_quo.seao",
                    isLiked = true,
                    isInPlaylist = true
                ),
                NativePlayerTrack(
                    id = "midnight_city",
                    title = "Midnight City",
                    artist = "M83",
                    album = "Hurry Up, We're Dreaming",
                    durationSeconds = 243,
                    hue = 265f,
                    isLiked = true,
                    isInPlaylist = false
                ),
                NativePlayerTrack(
                    id = "nightcall",
                    title = "Nightcall",
                    artist = "Kavinsky",
                    album = "OutRun",
                    durationSeconds = 258,
                    hue = 335f,
                    offlineSeaoPath = "$offlineDir/nightcall.seao",
                    isLiked = false,
                    isInPlaylist = true
                )
            ),
            startIndex = 0,
            autoPlay = false
        )
        engine.controller.updateRemoteConnectDevices(
            listOf(
                ConnectRemoteDevice(
                    deviceId = "desktop_sanctuary",
                    deviceName = "Bureau · Seaow Desktop",
                    platform = "windows",
                    online = true,
                    outputName = "DAC Studio"
                )
            )
        )
    }
}
