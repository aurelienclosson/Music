package com.seaow.music

import java.util.Locale

/**
 * Distribution & update policy for Seaow Music Mobile (Android).
 *
 * Never bypasses Android or Samsung Knox Auto Blocker security.
 * Because unofficial direct YouTube Music clients are rejected by Google Play and Samsung Galaxy Store,
 * Seaow Music ships primarily as a direct signed APK (`direct`, default) combined with signed Minisign +
 * SHA-256 in-app OTA UI updates (`ui_update`) that apply without reinstalling the APK or triggering Auto Blocker.
 *
 * - Direct builds (`direct`, default) include `REQUEST_INSTALL_PACKAGES` / `UPDATE_PACKAGES_WITHOUT_USER_ACTION`
 *   for rare native binary updates (`native-required`) while prioritizing `ui_update` for all UI/JS/CSS releases.
 * - Opt-in store builds (`store`) omit sideload permissions and route native updates to the managing store.
 * - Dynamic install-source detection still recognizes any managing store and refuses sideloading cleanly.
 */
internal object AndroidDistributionPolicy {
    const val METADATA_DISTRIBUTION = "com.seaow.music.DISTRIBUTION"
    const val FLAVOR_STORE = "store"
    const val FLAVOR_DIRECT = "direct"

    const val GALAXY_STORE_PACKAGE = "com.sec.android.app.samsungapps"
    const val GOOGLE_PLAY_PACKAGE = "com.android.vending"

    private val managedStorePackages = setOf(
        GALAXY_STORE_PACKAGE,
        GOOGLE_PLAY_PACKAGE,
        "com.amazon.venezia",
        "com.huawei.appmarket",
        "com.xiaomi.mipicks",
        "com.oppo.market",
        "com.heytap.market",
        "com.vivo.appstore",
        "com.sec.android.preloadinstaller"
    )

    data class StoreTarget(
        val storeKind: String,
        val storeName: String,
        val deepLinkUri: String?,
        val webFallbackUri: String
    )

    data class DistributionDecision(
        val flavor: String,
        val storeKind: String,
        val storeName: String,
        val isStoreManaged: Boolean,
        val allowsDirectApkSideload: Boolean
    )

    fun normalizeFlavor(raw: String?): String =
        if (raw?.trim()?.lowercase(Locale.ROOT) == FLAVOR_STORE) FLAVOR_STORE else FLAVOR_DIRECT

    fun detectStoreKind(
        installingPackage: String?,
        initiatingPackage: String? = null,
        updateOwnerPackage: String? = null
    ): String {
        val candidates = listOf(updateOwnerPackage, installingPackage, initiatingPackage)
            .mapNotNull { it?.trim()?.lowercase(Locale.ROOT)?.takeIf(String::isNotEmpty) }
        for (pkg in candidates) {
            when (pkg) {
                GALAXY_STORE_PACKAGE -> return "galaxy_store"
                GOOGLE_PLAY_PACKAGE -> return "google_play"
                in managedStorePackages -> return "other_store"
            }
        }
        return "direct"
    }

    fun evaluate(
        distributionFlavor: String?,
        hasRequestInstallPermission: Boolean,
        installingPackage: String?,
        initiatingPackage: String? = null,
        updateOwnerPackage: String? = null,
        manufacturer: String = ""
    ): DistributionDecision {
        val flavor = normalizeFlavor(distributionFlavor)
        val detectedKind = detectStoreKind(installingPackage, initiatingPackage, updateOwnerPackage)
        val isSamsung = manufacturer.trim().lowercase(Locale.ROOT).contains("samsung")
        val effectiveStoreKind = when {
            detectedKind != "direct" -> detectedKind
            flavor == FLAVOR_STORE && isSamsung -> "galaxy_store"
            flavor == FLAVOR_STORE -> "google_play"
            else -> "direct"
        }
        val storeManaged = flavor == FLAVOR_STORE || detectedKind != "direct"
        val allowsSideload = flavor == FLAVOR_DIRECT && hasRequestInstallPermission && !storeManaged
        val storeName = when (effectiveStoreKind) {
            "galaxy_store" -> "Samsung Galaxy Store"
            "google_play" -> "Google Play"
            "other_store" -> "Store"
            else -> ""
        }
        return DistributionDecision(
            flavor = flavor,
            storeKind = effectiveStoreKind,
            storeName = storeName,
            isStoreManaged = storeManaged,
            allowsDirectApkSideload = allowsSideload
        )
    }

    fun storeTarget(storeKind: String, packageId: String, manufacturer: String = ""): StoreTarget {
        val safePackage = if (packageId.matches(Regex("[A-Za-z0-9._]{3,128}"))) packageId else "com.seaow.music"
        val isSamsung = manufacturer.trim().lowercase(Locale.ROOT).contains("samsung")
        return when (storeKind) {
            "galaxy_store" -> StoreTarget(
                storeKind = "galaxy_store",
                storeName = "Samsung Galaxy Store",
                deepLinkUri = "samsungapps://ProductDetail/$safePackage",
                webFallbackUri = "https://galaxystore.samsung.com/detail/$safePackage"
            )
            "google_play" -> StoreTarget(
                storeKind = "google_play",
                storeName = "Google Play",
                deepLinkUri = "market://details?id=$safePackage",
                webFallbackUri = "https://play.google.com/store/apps/details?id=$safePackage"
            )
            else -> if (isSamsung) {
                StoreTarget(
                    storeKind = "galaxy_store",
                    storeName = "Samsung Galaxy Store",
                    deepLinkUri = "samsungapps://ProductDetail/$safePackage",
                    webFallbackUri = "https://galaxystore.samsung.com/detail/$safePackage"
                )
            } else {
                StoreTarget(
                    storeKind = "google_play",
                    storeName = "Google Play",
                    deepLinkUri = "market://details?id=$safePackage",
                    webFallbackUri = "https://play.google.com/store/apps/details?id=$safePackage"
                )
            }
        }
    }
}
