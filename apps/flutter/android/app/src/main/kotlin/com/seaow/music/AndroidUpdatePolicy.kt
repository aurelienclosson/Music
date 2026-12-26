package com.seaow.music

/** Small, Android-independent decisions shared by the updater and its JVM tests. */
internal object AndroidUpdatePolicy {
    enum class ChannelCandidateDecision { AVAILABLE, UP_TO_DATE, DOWNGRADE_REQUIRES_REINSTALL }

    fun normalizeChannel(raw: String?): String = when (raw?.trim()?.lowercase()) {
        "beta", "ptb" -> "beta"
        "nightly", "canary" -> "nightly"
        else -> "release"
    }

    fun evaluateChannelCandidate(
        installedChannel: String,
        targetChannel: String,
        currentVersionCode: Long,
        candidateVersionCode: Long,
        isNewerSameChannel: Boolean,
        installedApkSha256: String?,
        candidateSha256: String
    ): ChannelCandidateDecision {
        if (normalizeChannel(installedChannel) == normalizeChannel(targetChannel)) {
            return if (isNewerSameChannel) ChannelCandidateDecision.AVAILABLE else ChannelCandidateDecision.UP_TO_DATE
        }
        if (candidateVersionCode > 0L && currentVersionCode > 0L && candidateVersionCode < currentVersionCode) {
            return ChannelCandidateDecision.DOWNGRADE_REQUIRES_REINSTALL
        }
        if (!installedApkSha256.isNullOrBlank() && installedApkSha256.equals(candidateSha256.trim(), ignoreCase = true)) {
            return ChannelCandidateDecision.UP_TO_DATE
        }
        return ChannelCandidateDecision.AVAILABLE
    }

    fun canRecover(expectedRevision: Long?, currentRevision: Long) = expectedRevision == null || expectedRevision == currentRevision

    fun isTerminal(stage: String) = stage in setOf("completed", "error", "cancelled")

    fun canStart(stage: String) = stage.isEmpty() || stage == "idle" || stage == "available" || isTerminal(stage)

    fun canApplyCheckResult(stage: String) = canStart(stage)

    fun canCancel(stage: String, committed: Boolean) = !committed &&
        stage in setOf("preparing", "downloading", "ready", "permission", "installing")

    fun acceptsVersion(installed: Long, candidate: Long) = candidate >= installed

    fun acceptsSigners(installed: Set<String>, candidate: Set<String>, history: Set<String>): Boolean {
        if (installed.isEmpty() || candidate.isEmpty()) return false
        if (installed.size > 1 || candidate.size > 1) return installed == candidate
        // Forward certificate rotation is allowed; the platform verifies its signed lineage.
        return installed == candidate || history.containsAll(installed)
    }

    fun acceptsCallback(session: Int, callbackSession: Int, operation: String, callbackOperation: String?) =
        session >= 0 && session == callbackSession && operation.isNotEmpty() && operation == callbackOperation

    const val RESULT_GRACE_MS = 30_000L

    // Android STATUS_FAILURE_ABORTED includes session abandonment as well as declined UI.
    // It is not evidence that our own Cancel button was pressed.
    fun failureReason(status: Int) = if (status == 3) "installation_aborted" else "installation_failed"

    fun recovery(stage: String, committed: Boolean, installedMatches: Boolean, sessionExists: Boolean, apkExists: Boolean,
                 missingForMs: Long = 0, unknownResult: Boolean = false): String {
        if (stage.isEmpty() || stage == "idle" || stage == "available" || (isTerminal(stage) && !unknownResult)) return stage
        if (installedMatches) return "completed"
        if (committed) {
            if (sessionExists) return if (unknownResult) "installing" else stage
            return if (missingForMs >= RESULT_GRACE_MS) "unknown" else "awaiting_result"
        }
        if (stage in setOf("ready", "permission") && apkExists) return stage
        return "error"
    }
}

/** A stale delayed task cannot consume the timer scheduled for a newer operation. */
internal class AndroidUpdateRecoveryGate {
    private var scheduledOperation: String? = null

    fun schedule(operation: String): Boolean {
        if (scheduledOperation == operation) return false
        scheduledOperation = operation
        return true
    }

    fun consume(operation: String): Boolean {
        if (scheduledOperation != operation) return false
        scheduledOperation = null
        return true
    }

    fun reset() { scheduledOperation = null }
}

/** The last result survives UI acknowledgement without reopening the update workflow. */
internal class AndroidUpdateDiagnostics(initialResult: String = "{}") {
    var lastResult = initialResult
        private set

    fun record(stage: String, payload: String) {
        if (AndroidUpdatePolicy.isTerminal(stage)) lastResult = payload
    }

    fun snapshot(current: String) = if (current == "{}") lastResult else current
}
