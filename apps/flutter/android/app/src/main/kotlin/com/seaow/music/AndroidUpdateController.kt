package com.seaow.music

import android.app.Activity
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONObject
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.lang.ref.WeakReference
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.UUID
import java.util.concurrent.Executors

/**
 * Process-scoped Android APK updater exposing a reactive [StateFlow] of [UpdateUiState].
 *
 * Respects Samsung Galaxy Store / Google Play / Auto Blocker policies via [AndroidDistributionPolicy]:
 * store-managed builds cleanly refuse APK sideloading (`store_managed_update`) while `direct` builds
 * check `https://cdn.seaow.com/updates/android/latest.json`, verify SHA-256 + signing certificates,
 * and install via Android `PackageInstaller`.
 */
internal class AndroidUpdateController private constructor(context: Context) {
    private val app = context.applicationContext
    private val prefs = app.getSharedPreferences("seaow_update_session", Context.MODE_PRIVATE)
    private val installer = app.packageManager.packageInstaller
    private val worker = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())
    private val lock = Any()
    private var state = runCatching { JSONObject(prefs.getString("state", "{}") ?: "{}") }.getOrDefault(JSONObject())
    private val diagnostics = AndroidUpdateDiagnostics(prefs.getString("last_result", "{}") ?: "{}")
    private var operation = prefs.getString("operation", "") ?: ""
    private var expectedSha = prefs.getString("sha256", "") ?: ""
    private var sessionId = prefs.getInt("session_id", -1)
    private var committed = prefs.getBoolean("committed", false)
    private var confirmationIntent: Intent? = null
    private var externalUiLaunched = false
    private var externalUiPaused = false
    private var missingSince = prefs.getLong("missing_since", 0L)
    private val recoveryGate = AndroidUpdateRecoveryGate()
    private var revision = 0L
    private var checkingManifest = false
    private var upToDateFlag = false
    private var latestManifest: UpdateManifestInfo? = null
    private var autoInstallAfterDownload = false
    @Volatile private var foreground: WeakReference<Activity>? = null
    @Volatile private var connection: HttpURLConnection? = null

    private val _uiState = MutableStateFlow(buildUiStateLocked())
    val uiState: StateFlow<UpdateUiState> = _uiState.asStateFlow()

    companion object {
        const val ACTION_STATUS = "com.seaow.music.UPDATE_STATUS"
        private const val CHANNEL = "seaow_app_updates"
        private const val NOTIFICATION_ID = 41007
        private const val MAX_APK_BYTES = 1024L * 1024 * 1024
        private const val EXTRA_LEGACY_STATUS = "android.content.pm.extra.LEGACY_STATUS"
        private const val EXTRA_DEV_VERIFY_REASON = "android.content.pm.extra.DEVELOPER_VERIFICATION_FAILURE_REASON"
        @Volatile private var instance: AndroidUpdateController? = null

        fun get(context: Context): AndroidUpdateController = instance ?: synchronized(this) {
            instance ?: AndroidUpdateController(context).also { instance = it }
        }
    }

    init {
        val initialRevision = revision
        worker.execute { runCatching { recover(initialRevision) } }
        runCatching {
            installer.registerSessionCallback(object : PackageInstaller.SessionCallback() {
                override fun onCreated(id: Int) {}
                override fun onBadgingChanged(id: Int) {}
                override fun onActiveChanged(id: Int, active: Boolean) {}
                override fun onFinished(id: Int, success: Boolean) {
                    worker.execute { runCatching { synchronized(lock) { if (id == sessionId) recover() } } }
                }
                override fun onProgressChanged(id: Int, progress: Float) {
                    worker.execute {
                        runCatching {
                            synchronized(lock) {
                                if (id == sessionId && committed && stage() == "installing") {
                                    val pct = (90 + progress.coerceIn(0f, 1f) * 9).toInt().coerceAtLeast(state.optInt("percent", 95))
                                    if (pct != state.optInt("percent")) publish("installing", pct.coerceAtMost(99))
                                }
                            }
                        }
                    }
                }
            }, main)
        }
    }

    fun distributionDecision(): AndroidDistributionPolicy.DistributionDecision =
        AndroidUpdateApkValidator.resolveDistribution(app)

    fun checkForUpdates(currentVersionName: String, currentVersionCode: Long, requestedChannel: String? = null) {
        val decision = distributionDecision()
        val installedChannel = AndroidUpdateManifest.normalizeChannel(BuildConfig.SEAOW_CHANNEL)
        val targetChannel = AndroidUpdateManifest.normalizeChannel(requestedChannel ?: installedChannel)
        synchronized(lock) {
            if (!decision.allowsDirectApkSideload) {
                checkingManifest = false; upToDateFlag = false; latestManifest = null
                state = JSONObject().put("stage", "error").put("reason", "store_managed_update")
                emitUiStateLocked(decision)
                return
            }
            if (checkingManifest) return
            checkingManifest = true; upToDateFlag = false
            emitUiStateLocked(decision)
        }
        worker.execute {
            val res = AndroidUpdateManifest.fetchLatestManifest(targetChannel)
            val installedSha = if (targetChannel != installedChannel) {
                runCatching { sha256(File(app.packageManager.getApplicationInfo(app.packageName, 0).sourceDir)) }.getOrNull()
            } else null
            synchronized(lock) {
                checkingManifest = false
                val manifest = res.getOrNull()
                if (manifest == null) {
                    latestManifest = null; upToDateFlag = false
                    if (AndroidUpdatePolicy.canApplyCheckResult(stage())) {
                        state = JSONObject().put("stage", "error").put("reason", res.exceptionOrNull()?.message ?: "check_failed")
                    }
                } else when (AndroidUpdateManifest.evaluateCandidate(currentVersionName, currentVersionCode, installedChannel, targetChannel, installedSha, manifest)) {
                    AndroidUpdatePolicy.ChannelCandidateDecision.AVAILABLE -> {
                        latestManifest = manifest; upToDateFlag = false
                        val manifestSha = manifest.sha256.trim().lowercase()
                        if (stage() in setOf("ready", "permission") && !committed && expectedSha != manifestSha) {
                            cleanup(); expectedSha = ""; state = JSONObject().put("stage", "available"); persist()
                        } else if (AndroidUpdatePolicy.canApplyCheckResult(stage())) {
                            state = JSONObject().put("stage", "available")
                        }
                    }
                    AndroidUpdatePolicy.ChannelCandidateDecision.DOWNGRADE_REQUIRES_REINSTALL -> {
                        latestManifest = null; upToDateFlag = false
                        if (AndroidUpdatePolicy.canApplyCheckResult(stage())) {
                            state = JSONObject().put("stage", "error").put("reason", "channel_downgrade_reinstall")
                        }
                    }
                    AndroidUpdatePolicy.ChannelCandidateDecision.UP_TO_DATE -> {
                        latestManifest = null; upToDateFlag = true
                        if (AndroidUpdatePolicy.canApplyCheckResult(stage())) state = JSONObject().put("stage", "idle")
                    }
                }
                emitUiStateLocked(decision)
            }
        }
    }

    fun downloadAvailableUpdate() {
        val manifest = synchronized(lock) { latestManifest } ?: return
        val alreadyReady = synchronized(lock) {
            stage() in setOf("ready", "permission") && expectedSha == manifest.sha256.trim().lowercase()
        }
        if (alreadyReady) {
            installPrepared()
            return
        }
        synchronized(lock) { autoInstallAfterDownload = true }
        prepare(manifest.apkUrl, manifest.sha256)
    }

    fun onResume(activity: Activity) {
        foreground = WeakReference(activity)
        synchronized(lock) {
            if (externalUiPaused) {
                externalUiLaunched = false
                externalUiPaused = false
            }
        }
        worker.execute {
            var shouldInstall = false
            synchronized(lock) {
                if (stage() == "permission" && canInstall()) {
                    publish("ready", 100)
                    shouldInstall = true
                } else if (committed) {
                    recover()
                }
            }
            if (shouldInstall) installPrepared()
        }
    }

    fun onPause(activity: Activity) {
        synchronized(lock) {
            if (foreground?.get() === activity) {
                foreground = null
                if (externalUiLaunched) externalUiPaused = true
            }
        }
    }

    fun prepare(url: String, sha256: String) {
        val cleanUrl = url.trim()
        val sha = sha256.trim().lowercase()
        val decision = distributionDecision()
        val token: String
        synchronized(lock) {
            if (!AndroidUpdatePolicy.canStart(stage())) return
            if (!decision.allowsDirectApkSideload) {
                state = JSONObject()
                finish("error", "store_managed_update")
                return
            }
            if (committed && runCatching { installer.getSessionInfo(sessionId) != null }.getOrDefault(true)) {
                recover()
                return
            }
            cleanup()
            operation = UUID.randomUUID().toString()
            token = operation
            state = JSONObject()
            expectedSha = sha
            state.put("sha256", sha)
            if (!AndroidSecurityPolicy.isPinnedAndroidUpdateUrl(cleanUrl, requireApk = true)) {
                finish("error", "invalid_url")
                return
            }
            if (!sha.matches(Regex("[0-9a-f]{64}"))) {
                finish("error", "invalid_checksum")
                return
            }
            publish("preparing", 0)
        }
        worker.execute {
            try {
                download(token, cleanUrl, sha)
            } catch (_: Cancelled) {
            } catch (error: Exception) {
                synchronized(lock) {
                    if (operation == token) finish("error", (error as? UpdateFailure)?.reason ?: "download_failed")
                }
            } finally {
                apk(token, true).delete()
                synchronized(lock) { if (operation != token) apk(token).delete() }
            }
        }
    }

    fun installPrepared() {
        val decision = distributionDecision()
        val token: String
        synchronized(lock) {
            if (stage() !in setOf("ready", "permission") || committed) return
            if (!decision.allowsDirectApkSideload) {
                finish("error", "store_managed_update")
                return
            }
            token = operation
            if (!canInstall()) {
                publish("permission", 100)
                openPermission(token)
                return
            }
            publish("installing", 0)
        }
        worker.execute {
            try {
                install(token)
            } catch (_: Cancelled) {
            } catch (error: Exception) {
                synchronized(lock) {
                    if (operation == token) {
                        val info = if (committed) runCatching { installer.getSessionInfo(sessionId) }.getOrNull() else null
                        if (info != null && !isSystemCommitted(info)) committed = false
                        if (committed) {
                            publish("installing", state.optInt("percent", 95), "installation_result_pending")
                            recover()
                            scheduleRecovery()
                        } else finish("error", (error as? UpdateFailure)?.reason ?: "installer_failed")
                    }
                }
            }
        }
    }

    fun retryConfirmation() {
        synchronized(lock) {
            when (stage()) {
                "permission" -> if (canInstall()) publish("ready", 100) else openPermission(operation)
                "confirmation" -> showConfirmation(operation)
            }
        }
    }

    fun cancel() {
        synchronized(lock) {
            if (!AndroidUpdatePolicy.canCancel(stage(), committed)) return
            val oldToken = operation
            operation = UUID.randomUUID().toString()
            connection?.disconnect()
            connection = null
            cleanup(oldToken)
            finish("cancelled")
        }
    }

    fun dismiss() {
        synchronized(lock) {
            if (!AndroidUpdatePolicy.isTerminal(stage())) return
            cleanup()
            state = JSONObject()
            revision++
            operation = ""
            expectedSha = ""
            persist()
            emitUiStateLocked()
        }
    }

    fun receive(intent: Intent, finished: () -> Unit) {
        worker.execute {
            try {
                if (intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) recover()
                else if (intent.action == ACTION_STATUS) handleStatus(intent)
            } finally {
                finished()
            }
        }
    }

    private fun stage() = state.optString("stage", "")

    private fun buildUiStateLocked(
        decision: AndroidDistributionPolicy.DistributionDecision = distributionDecision()
    ): UpdateUiState = UpdateUiState(
        stage = state.optString("stage", "idle").ifBlank { "idle" },
        percent = state.optInt("percent", 0).coerceIn(0, 100),
        gotBytes = state.optLong("got", 0L),
        totalBytes = state.optLong("total", 0L),
        reason = state.optString("reason", "").takeIf { it.isNotBlank() },
        canCancel = state.optBoolean("canCancel", false),
        checking = checkingManifest,
        upToDate = upToDateFlag,
        availableUpdate = latestManifest,
        distributionFlavor = decision.flavor,
        isStoreManaged = decision.isStoreManaged,
        storeDisplayName = decision.storeName
    )

    private fun emitUiStateLocked(
        decision: AndroidDistributionPolicy.DistributionDecision = distributionDecision()
    ) {
        _uiState.value = buildUiStateLocked(decision)
    }

    private fun publish(next: String, percent: Int = state.optInt("percent", 0), reason: String? = null) {
        revision++
        state.put("type", "stage").put("stage", next)
            .put("got", state.optLong("got", 0)).put("total", state.optLong("total", 0))
            .put("percent", percent.coerceIn(0, 100))
            .put("canCancel", AndroidUpdatePolicy.canCancel(next, committed))
        if (reason == null) state.remove("reason") else state.put("reason", reason)
        diagnostics.record(next, state.toString())
        persist()
        emitUiStateLocked()
    }

    private fun persist(required: Boolean = false) {
        val edit = prefs.edit().putString("state", state.toString())
            .putString("last_result", diagnostics.lastResult)
            .putString("operation", operation).putString("sha256", expectedSha)
            .putInt("session_id", sessionId).putBoolean("committed", committed)
            .putLong("missing_since", missingSince)
        if (required) {
            if (!edit.commit()) throw UpdateFailure("state_save_failed")
        } else {
            edit.apply()
        }
    }

    private fun checkCurrent(token: String) {
        synchronized(lock) {
            if (token != operation || AndroidUpdatePolicy.isTerminal(stage())) throw Cancelled()
        }
    }

    private fun apk(token: String = operation, partial: Boolean = false): File {
        val safe = token.takeIf { it.matches(Regex("[a-f0-9-]{36}")) } ?: "invalid"
        return File(AndroidStoragePaths.updatesCacheDir(app.cacheDir), "$safe.apk${if (partial) ".part" else ""}")
    }

    private fun download(token: String, url: String, sha: String) {
        checkCurrent(token)
        val part = apk(token, true)
        if (part.parentFile?.mkdirs() != true && part.parentFile?.isDirectory != true) throw UpdateFailure("storage_unavailable")
        val sep = if (url.contains('?')) '&' else '?'
        var nextUrl = "$url${sep}sha=${sha.take(16)}&t=${System.currentTimeMillis()}"
        var active: HttpURLConnection? = null
        try {
            for (redirect in 0..5) {
                checkCurrent(token)
                if (!AndroidSecurityPolicy.isPinnedAndroidUpdateUrl(nextUrl, requireApk = false)) throw UpdateFailure("invalid_redirect")
                val next = (URL(nextUrl).openConnection() as HttpURLConnection).apply {
                    instanceFollowRedirects = false
                    useCaches = false
                    connectTimeout = 15000
                    readTimeout = 30000
                    setRequestProperty("User-Agent", "SeaowMusic-Android-Updater/2.0")
                    setRequestProperty("Accept-Encoding", "identity")
                    setRequestProperty("Cache-Control", "no-cache, no-store")
                }
                synchronized(lock) { checkCurrent(token); connection = next }
                active = next
                val status = next.responseCode
                if (status in setOf(301, 302, 303, 307, 308)) {
                    val location = next.getHeaderField("Location") ?: throw UpdateFailure("invalid_redirect")
                    nextUrl = URL(URL(nextUrl), location).toString()
                    next.disconnect()
                    active = null
                    continue
                }
                if (status != 200) throw UpdateFailure("http_error")
                break
            }
            val source = active ?: throw UpdateFailure("too_many_redirects")
            val size = source.contentLengthLong
            if (size > MAX_APK_BYTES) throw UpdateFailure("invalid_size")
            synchronized(lock) { checkCurrent(token); state.put("total", size.coerceAtLeast(0)); publish("downloading", 0) }
            val digest = MessageDigest.getInstance("SHA-256")
            var got = 0L
            var lastPercent = -1
            var lastProgressTime = 0L
            source.inputStream.use { input ->
                FileOutputStream(part).use { output ->
                    val buffer = ByteArray(64 * 1024)
                    while (true) {
                        checkCurrent(token)
                        val count = input.read(buffer)
                        if (count < 0) break
                        got += count
                        if (got > MAX_APK_BYTES || (size > 0 && got > size)) throw UpdateFailure("invalid_size")
                        output.write(buffer, 0, count)
                        digest.update(buffer, 0, count)
                        val pct = if (size > 0) (got * 100 / size).toInt().coerceAtMost(99) else 0
                        val now = System.currentTimeMillis()
                        if (pct != lastPercent || now - lastProgressTime > 500) {
                            synchronized(lock) { checkCurrent(token); state.put("got", got); publish("downloading", pct) }
                            lastPercent = pct
                            lastProgressTime = now
                        }
                    }
                    output.fd.sync()
                }
            }
            if (size > 0 && got != size) throw UpdateFailure("incomplete_download")
            if (hex(digest.digest()) != sha) throw UpdateFailure("checksum_mismatch")
            val info = validateApk(part)
            val shouldAutoInstall = synchronized(lock) {
                checkCurrent(token)
                if (!part.renameTo(apk(token))) throw UpdateFailure("storage_unavailable")
                state.put("got", got).put("total", got).put("versionName", info.versionName ?: "")
                publish("ready", 100)
                val auto = autoInstallAfterDownload
                autoInstallAfterDownload = false
                auto
            }
            if (shouldAutoInstall) {
                installPrepared()
            }
        } finally {
            active?.disconnect()
            synchronized(lock) { if (operation == token) connection = null }
        }
    }

    private fun install(token: String) {
        checkCurrent(token)
        val file = apk(token)
        if (sha256(file) != expectedSha) throw UpdateFailure("checksum_mismatch")
        validateApk(file)
        if (installedMatches()) {
            synchronized(lock) { checkCurrent(token); finish("completed") }
            return
        }
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            setAppPackageName(app.packageName)
            setSize(file.length())
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
            }
        }
        val id = synchronized(lock) {
            checkCurrent(token)
            installer.createSession(params).also { sessionId = it; persist(required = true) }
        }
        installer.openSession(id).use { session ->
            session.openWrite("base.apk", 0, file.length()).use { output ->
                FileInputStream(file).use { input ->
                    val buffer = ByteArray(64 * 1024)
                    var copied = 0L
                    var last = -1
                    while (true) {
                        checkCurrent(token)
                        val count = input.read(buffer)
                        if (count < 0) break
                        output.write(buffer, 0, count)
                        copied += count
                        val pct = (copied * 90 / file.length()).toInt()
                        if (pct != last) synchronized(lock) {
                            checkCurrent(token)
                            session.setStagingProgress(copied.toFloat() / file.length())
                            publish("installing", pct)
                            last = pct
                        }
                    }
                    session.fsync(output)
                }
            }
            val callback = Intent(app, AndroidUpdateReceiver::class.java).apply {
                action = ACTION_STATUS
                data = Uri.parse("seaow-update://status/$token")
                putExtra(PackageInstaller.EXTRA_SESSION_ID, id)
            }
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0)
            val result = PendingIntent.getBroadcast(app, id, callback, flags)
            synchronized(lock) {
                checkCurrent(token)
                committed = true
                publish("installing", 95)
                persist(required = true)
            }
            session.commit(result.intentSender)
        }
    }

    private fun validateApk(file: File): PackageInfo = try {
        AndroidUpdateApkValidator.validateApk(app, file)
    } catch (err: AndroidUpdateApkValidator.Failure) {
        throw UpdateFailure(err.reason)
    }

    private fun handleStatus(intent: Intent) {
        synchronized(lock) {
            if (!AndroidUpdatePolicy.acceptsCallback(sessionId, intent.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1), operation, intent.data?.lastPathSegment)) return
            val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
            state.put("installerStatus", status).put("installerSessionId", sessionId)
            val msg = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)
            if (msg == null) state.remove("message") else state.put("message", msg.take(4096))
            if (intent.hasExtra(EXTRA_LEGACY_STATUS)) state.put("installerLegacyStatus", intent.getIntExtra(EXTRA_LEGACY_STATUS, 0))
            else state.remove("installerLegacyStatus")
            if (intent.hasExtra(EXTRA_DEV_VERIFY_REASON)) state.put("developerVerificationReason", intent.getIntExtra(EXTRA_DEV_VERIFY_REASON, 0))
            else state.remove("developerVerificationReason")
            missingSince = 0L
            when (status) {
                PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                    @Suppress("DEPRECATION")
                    val conf = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                        intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                    } else {
                        intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
                    }
                    if (conf == null) { finish("error", "confirmation_missing"); return }
                    confirmationIntent = conf
                    publish("confirmation", 95)
                    persist(required = true)
                    showConfirmation(operation)
                }
                PackageInstaller.STATUS_SUCCESS -> {
                    if (installedMatches()) finish("completed")
                    else { publish("installing", 99); scheduleRecovery() }
                }
                else -> finish("error", AndroidUpdatePolicy.failureReason(status))
            }
        }
    }

    private fun recover(expectedRevision: Long? = null) {
        synchronized(lock) {
            if (!AndroidUpdatePolicy.canRecover(expectedRevision, revision)) return
            val unknownResult = stage() == "error" && state.optString("reason") == "installation_result_unknown"
            if (stage().isEmpty() || (AndroidUpdatePolicy.isTerminal(stage()) && !unknownResult)) return
            val info = if (sessionId >= 0) runCatching { installer.getSessionInfo(sessionId) }.getOrNull() else null
            if (committed && info != null && !isSystemCommitted(info)) committed = false
            val now = System.currentTimeMillis()
            if (committed && info == null) {
                if (missingSince == 0L || missingSince > now) missingSince = now
            } else missingSince = 0L
            when (val recovered = AndroidUpdatePolicy.recovery(stage(), committed, installedMatches(), info != null, apk().isFile,
                if (missingSince > 0) now - missingSince else 0, unknownResult)) {
                "completed" -> finish("completed")
                "error" -> finish("error", "update_interrupted")
                "awaiting_result" -> { publish("installing", state.optInt("percent", 95), "installation_result_pending"); scheduleRecovery() }
                "unknown" -> { publish("error", state.optInt("percent", 95), "installation_result_unknown"); persist(required = true) }
                else -> if (stage() == "permission" && canInstall()) publish("ready", 100) else publish(recovered)
            }
        }
    }

    private fun canInstall() = Build.VERSION.SDK_INT < Build.VERSION_CODES.O || app.packageManager.canRequestPackageInstalls()

    private fun isSystemCommitted(info: PackageInstaller.SessionInfo) = when {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q -> info.isCommitted
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.O -> info.isSealed
        else -> committed && stage() == "confirmation"
    }

    private fun scheduleRecovery() {
        val token = operation
        if (!recoveryGate.schedule(token)) return
        main.postDelayed({
            worker.execute {
                synchronized(lock) {
                    if (recoveryGate.consume(token) && operation == token && committed) recover()
                }
            }
        }, 2000L)
    }

    private fun openPermission(token: String) {
        main.post {
            synchronized(lock) {
                if (operation != token || stage() != "permission" || externalUiLaunched) return@post
                val activity = foreground?.get() ?: return@post
                try {
                    externalUiLaunched = true
                    activity.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${app.packageName}")))
                } catch (_: Exception) {
                    finish("error", "permission_unavailable")
                }
            }
        }
    }

    private fun showConfirmation(token: String) {
        main.post {
            synchronized(lock) {
                if (operation != token || stage() != "confirmation" || externalUiLaunched) return@post
                val activity = foreground?.get()
                if (activity == null || activity.isFinishing || activity.isDestroyed) { notifyUser(false); return@post }
                try {
                    val intent = confirmationIntent ?: throw UpdateFailure("confirmation_missing")
                    externalUiLaunched = true
                    activity.startActivity(intent)
                } catch (_: Exception) {
                    finish("error", "confirmation_unavailable")
                }
            }
        }
    }

    private fun finish(next: String, reason: String? = null) {
        cleanup()
        expectedSha = ""
        publish(next, if (next == "completed") 100 else state.optInt("percent", 0), reason)
        persist(required = true)
        if (next == "completed") notifyUser(true)
    }

    private fun cleanup(token: String = operation) {
        if (sessionId >= 0 && !committed) runCatching { installer.abandonSession(sessionId) }
        sessionId = -1; committed = false; confirmationIntent = null
        externalUiLaunched = false; externalUiPaused = false; missingSince = 0L
        recoveryGate.reset()
        apk(token).delete(); apk(token, true).delete()
        (app.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager)?.cancel(NOTIFICATION_ID)
    }

    private fun installedMatches(): Boolean = AndroidUpdateApkValidator.installedMatchesSha256(app, expectedSha)
    private fun sha256(file: File): String = AndroidUpdateApkValidator.sha256(file)
    private fun hex(bytes: ByteArray): String = AndroidUpdateApkValidator.hex(bytes)

    private fun notifyUser(completed: Boolean) {
        if (foreground?.get() != null && completed) return
        AndroidUpdateApkValidator.notifyUpdateUser(app, CHANNEL, NOTIFICATION_ID, completed)
    }

    private class Cancelled : Exception()
    private class UpdateFailure(val reason: String) : Exception(reason)
}
