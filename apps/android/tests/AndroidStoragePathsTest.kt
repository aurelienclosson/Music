package com.seaow.music

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class AndroidStoragePathsTest {
    @Test fun androidScopedStorageDirectoriesNestUnderSeaowMusic() {
        val base = File("/data/user/0/com.seaow.music/files")
        val cache = File("/data/user/0/com.seaow.music/cache")
        val ext = File("/storage/emulated/0/Android/data/com.seaow.music/files")

        val root = AndroidStoragePaths.appRoot(base)
        assertEquals("Music", root.name)
        assertEquals("Seaow", root.parentFile?.name)

        val updates = AndroidStoragePaths.updatesCacheDir(cache)
        assertEquals("updates", updates.name)
        assertEquals("Music", updates.parentFile?.name)
        assertEquals("Seaow", updates.parentFile?.parentFile?.name)

        val pictures = AndroidStoragePaths.capturePicturesDir(ext)
        assertEquals("Pictures", pictures.name)
        assertEquals("Music", pictures.parentFile?.name)
        assertEquals("Seaow", pictures.parentFile?.parentFile?.name)

        val bundles = AndroidStoragePaths.uiBundlesDir(base)
        assertEquals("ui-bundles", bundles.name)
        assertEquals("Music", bundles.parentFile?.name)
        assertEquals("Seaow", bundles.parentFile?.parentFile?.name)

        val offline = AndroidStoragePaths.offlineDir(base)
        assertEquals("offline", offline.name)
        assertEquals("Music", offline.parentFile?.name)

        val logs = AndroidStoragePaths.logsDir(base)
        assertEquals("logs", logs.name)
        assertEquals("Music", logs.parentFile?.name)

        assertTrue(AndroidStoragePaths.FILE_PROVIDER_PICTURES_RELATIVE.startsWith("Seaow/Music/"))
    }
}
