package com.seaow.music

import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.os.Build
import java.io.File
import java.io.FileInputStream
import java.security.MessageDigest

/**
 * APK cryptographic validation (ZIP magic, SHA-256 checksum, package name, monotonic versionCode,
 * and signing certificate continuity) extracted from [AndroidUpdateController] for clean modularity.
 */
internal object AndroidUpdateApkValidator {

    class Failure(val reason: String) : Exception(reason)

    @Suppress("DEPRECATION")
    fun validateApk(app: Context, file: File): PackageInfo {
        if (!file.isFile || file.length() < 1024 * 1024) throw Failure("invalid_apk")
        val magic = ByteArray(4)
        if (FileInputStream(file).use { it.read(magic) } != 4 || !magic.contentEquals(byteArrayOf(80, 75, 3, 4))) {
            throw Failure("invalid_apk")
        }
        val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            PackageManager.GET_SIGNING_CERTIFICATES
        } else {
            PackageManager.GET_SIGNATURES
        }
        val candidate = app.packageManager.getPackageArchiveInfo(file.absolutePath, flags)
            ?: throw Failure("invalid_apk")
        val installed = app.packageManager.getPackageInfo(app.packageName, flags)
        if (candidate.packageName != app.packageName) throw Failure("package_mismatch")
        val candidateVer = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            candidate.longVersionCode
        } else {
            candidate.versionCode.toLong()
        }
        val installedVer = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            installed.longVersionCode
        } else {
            installed.versionCode.toLong()
        }
        if (!AndroidUpdatePolicy.acceptsVersion(installedVer, candidateVer)) {
            throw Failure("version_downgrade")
        }
        val (curSigners, nextSigners, history) = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            Triple(
                installed.signingInfo?.apkContentsSigners?.map { it.toCharsString() }?.toSet() ?: emptySet(),
                candidate.signingInfo?.apkContentsSigners?.map { it.toCharsString() }?.toSet() ?: emptySet(),
                candidate.signingInfo?.signingCertificateHistory?.map { it.toCharsString() }?.toSet() ?: emptySet()
            )
        } else {
            val cur = installed.signatures?.map { it.toCharsString() }?.toSet() ?: emptySet()
            val nxt = candidate.signatures?.map { it.toCharsString() }?.toSet() ?: emptySet()
            Triple(cur, nxt, nxt)
        }
        if (!AndroidUpdatePolicy.acceptsSigners(curSigners, nextSigners, history)) {
            throw Failure("signature_mismatch")
        }
        return candidate
    }

    fun installedMatchesSha256(app: Context, expectedSha: String): Boolean =
        expectedSha.matches(Regex("[0-9a-f]{64}")) && runCatching {
            val installed = app.packageManager.getApplicationInfo(app.packageName, 0)
            sha256(File(installed.sourceDir)) == expectedSha
        }.getOrDefault(false)

    fun sha256(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        FileInputStream(file).use { input ->
            val buf = ByteArray(64 * 1024)
            while (true) {
                val n = input.read(buf)
                if (n < 0) break
                digest.update(buf, 0, n)
            }
        }
        return hex(digest.digest())
    }

    fun hex(bytes: ByteArray): String = bytes.joinToString("") { "%02x".format(it) }

    fun notifyUpdateUser(app: Context, channelId: String, notificationId: Int, completed: Boolean) {
        try {
            val manager = app.getSystemService(Context.NOTIFICATION_SERVICE) as android.app.NotificationManager
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                manager.createNotificationChannel(
                    android.app.NotificationChannel(channelId, "Mises à jour", android.app.NotificationManager.IMPORTANCE_DEFAULT)
                )
            }
            val open = android.content.Intent(app, MainActivity::class.java).apply {
                action = android.content.Intent.ACTION_MAIN
                addCategory(android.content.Intent.CATEGORY_LAUNCHER)
                addFlags(android.content.Intent.FLAG_ACTIVITY_CLEAR_TOP or android.content.Intent.FLAG_ACTIVITY_SINGLE_TOP)
            }
            val pending = android.app.PendingIntent.getActivity(
                app,
                notificationId,
                open,
                android.app.PendingIntent.FLAG_UPDATE_CURRENT or android.app.PendingIntent.FLAG_IMMUTABLE
            )
            val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                android.app.Notification.Builder(app, channelId)
            } else {
                @Suppress("DEPRECATION")
                android.app.Notification.Builder(app)
            }
            manager.notify(
                notificationId,
                builder.setSmallIcon(R.drawable.ic_stat_seaow)
                    .setContentTitle(if (completed) "Mise à jour installée" else "Confirmation nécessaire")
                    .setContentText(
                        if (completed) "Ouvrez Seaow Music pour continuer."
                        else "Ouvrez Seaow Music pour terminer la mise à jour."
                    )
                    .setContentIntent(pending)
                    .setAutoCancel(true)
                    .build()
            )
        } catch (_: Exception) {
        }
    }

    fun resolveDistribution(app: Context): AndroidDistributionPolicy.DistributionDecision {
        val flavor = runCatching {
            val ai = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                app.packageManager.getApplicationInfo(
                    app.packageName,
                    PackageManager.ApplicationInfoFlags.of(PackageManager.GET_META_DATA.toLong())
                )
            } else {
                @Suppress("DEPRECATION")
                app.packageManager.getApplicationInfo(app.packageName, PackageManager.GET_META_DATA)
            }
            ai.metaData?.getString(AndroidDistributionPolicy.METADATA_DISTRIBUTION)
        }.getOrNull()

        val hasInstallPerm = runCatching {
            val pkgInfo = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                app.packageManager.getPackageInfo(
                    app.packageName,
                    PackageManager.PackageInfoFlags.of(PackageManager.GET_PERMISSIONS.toLong())
                )
            } else {
                @Suppress("DEPRECATION")
                app.packageManager.getPackageInfo(app.packageName, PackageManager.GET_PERMISSIONS)
            }
            pkgInfo.requestedPermissions?.contains(android.Manifest.permission.REQUEST_INSTALL_PACKAGES) == true
        }.getOrDefault(false)

        var installing: String? = null
        var initiating: String? = null
        var updateOwner: String? = null
        runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val info = app.packageManager.getInstallSourceInfo(app.packageName)
                installing = info.installingPackageName
                initiating = info.initiatingPackageName
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                    updateOwner = info.updateOwnerPackageName
                }
            } else {
                @Suppress("DEPRECATION")
                installing = app.packageManager.getInstallerPackageName(app.packageName)
            }
        }
        return AndroidDistributionPolicy.evaluate(
            distributionFlavor = flavor,
            hasRequestInstallPermission = hasInstallPerm,
            installingPackage = installing,
            initiatingPackage = initiating,
            updateOwnerPackage = updateOwner,
            manufacturer = Build.MANUFACTURER ?: ""
        )
    }
}
