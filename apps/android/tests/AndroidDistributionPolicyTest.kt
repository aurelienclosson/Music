package com.seaow.music

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AndroidDistributionPolicyTest {
    @Test fun storeFlavorAlwaysDisablesDirectSideloadingAndRoutesToStore() {
        val samsungStore = AndroidDistributionPolicy.evaluate(
            distributionFlavor = "store",
            hasRequestInstallPermission = false,
            installingPackage = "com.sec.android.app.samsungapps",
            manufacturer = "samsung"
        )
        assertEquals("store", samsungStore.flavor)
        assertEquals("galaxy_store", samsungStore.storeKind)
        assertEquals("Samsung Galaxy Store", samsungStore.storeName)
        assertTrue(samsungStore.isStoreManaged)
        assertFalse(samsungStore.allowsDirectApkSideload)

        val playStore = AndroidDistributionPolicy.evaluate(
            distributionFlavor = "store",
            hasRequestInstallPermission = true, // even if misconfigured, store flavor forbids sideload
            installingPackage = "com.android.vending",
            manufacturer = "Google"
        )
        assertEquals("google_play", playStore.storeKind)
        assertTrue(playStore.isStoreManaged)
        assertFalse(playStore.allowsDirectApkSideload)
    }

    @Test fun directFlavorInstalledFromGalaxyStoreOrPlayIsTreatedAsStoreManaged() {
        val fromGalaxy = AndroidDistributionPolicy.evaluate(
            distributionFlavor = "direct",
            hasRequestInstallPermission = true,
            installingPackage = "com.sec.android.app.samsungapps",
            manufacturer = "samsung"
        )
        assertTrue(fromGalaxy.isStoreManaged)
        assertFalse(fromGalaxy.allowsDirectApkSideload)
        assertEquals("galaxy_store", fromGalaxy.storeKind)

        val fromUpdateOwner = AndroidDistributionPolicy.evaluate(
            distributionFlavor = "direct",
            hasRequestInstallPermission = true,
            installingPackage = null,
            initiatingPackage = null,
            updateOwnerPackage = "com.android.vending",
            manufacturer = "samsung"
        )
        assertTrue(fromUpdateOwner.isStoreManaged)
        assertFalse(fromUpdateOwner.allowsDirectApkSideload)
        assertEquals("google_play", fromUpdateOwner.storeKind)
    }

    @Test fun directFlavorSideloadRequiresExplicitFlavorPermissionAndNoManagedStore() {
        val directAllowed = AndroidDistributionPolicy.evaluate(
            distributionFlavor = "direct",
            hasRequestInstallPermission = true,
            installingPackage = "com.google.android.packageinstaller",
            manufacturer = "samsung"
        )
        assertFalse(directAllowed.isStoreManaged)
        assertTrue(directAllowed.allowsDirectApkSideload)
        assertEquals("direct", directAllowed.storeKind)

        val directMissingPerm = AndroidDistributionPolicy.evaluate(
            distributionFlavor = "direct",
            hasRequestInstallPermission = false,
            installingPackage = null,
            manufacturer = "samsung"
        )
        assertFalse(directMissingPerm.allowsDirectApkSideload)

        val defaultFlavor = AndroidDistributionPolicy.evaluate(
            distributionFlavor = null,
            hasRequestInstallPermission = true,
            installingPackage = "com.google.android.packageinstaller",
            manufacturer = "samsung"
        )
        assertEquals("direct", defaultFlavor.flavor)
        assertFalse(defaultFlavor.isStoreManaged)
        assertTrue(defaultFlavor.allowsDirectApkSideload)
    }

    @Test fun storeTargetBuildsExactGalaxyStoreAndGooglePlayDeepLinks() {
        val galaxy = AndroidDistributionPolicy.storeTarget("galaxy_store", "com.seaow.music", "samsung")
        assertEquals("samsungapps://ProductDetail/com.seaow.music", galaxy.deepLinkUri)
        assertEquals("https://galaxystore.samsung.com/detail/com.seaow.music", galaxy.webFallbackUri)

        val play = AndroidDistributionPolicy.storeTarget("google_play", "com.seaow.music", "Google")
        assertEquals("market://details?id=com.seaow.music", play.deepLinkUri)
        assertEquals("https://play.google.com/store/apps/details?id=com.seaow.music", play.webFallbackUri)
    }
}
