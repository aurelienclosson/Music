package com.seaow.music

import java.io.File

/**
 * Canonical Seaow/Music directory hierarchy under Android Scoped Storage.
 * Every app-managed cache, capture, offline, log, and OTA UI directory lives
 * inside `<base>/Seaow/Music/...` so future Seaow mobile apps share one
 * clean parent directory without touching legacy or unmanaged paths.
 */
internal object AndroidStoragePaths {
    const val VENDOR_DIR = "Seaow"
    const val APP_DIR = "Music"
    const val FILE_PROVIDER_PICTURES_RELATIVE = "Seaow/Music/Pictures/"

    fun appRoot(baseDir: File): File = File(File(baseDir, VENDOR_DIR), APP_DIR)

    fun updatesCacheDir(cacheDir: File): File = File(appRoot(cacheDir), "updates")

    fun capturePicturesDir(externalFilesDir: File): File = File(appRoot(externalFilesDir), "Pictures")

    fun uiBundlesDir(filesDir: File): File = File(appRoot(filesDir), "ui-bundles")

    fun offlineDir(filesDir: File): File = File(appRoot(filesDir), "offline")

    fun logsDir(filesDir: File): File = File(appRoot(filesDir), "logs")
}
