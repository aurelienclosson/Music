package com.seaow.music

import org.junit.Assert.*
import org.junit.Test

class AndroidUpdatePolicyTest {
    @Test fun newerVersionsAndSameVersionRebuildsAreAccepted() {
        assertTrue(AndroidUpdatePolicy.acceptsVersion(1000000, 1000001))
        assertTrue(AndroidUpdatePolicy.acceptsVersion(1000000, 1000000))
        assertFalse(AndroidUpdatePolicy.acceptsVersion(1000001, 1000000))
    }

    @Test fun forwardSigningRotationIsAllowedButDowngradeAndUnrelatedSignerAreNot() {
        assertTrue(AndroidUpdatePolicy.acceptsSigners(setOf("old"), setOf("new"), setOf("old", "new")))
        assertTrue(AndroidUpdatePolicy.acceptsSigners(setOf("same"), setOf("same"), emptySet()))
        assertFalse(AndroidUpdatePolicy.acceptsSigners(setOf("new"), setOf("old"), setOf("old")))
        assertFalse(AndroidUpdatePolicy.acceptsSigners(setOf("installed"), setOf("other"), setOf("other")))
        assertFalse(AndroidUpdatePolicy.acceptsSigners(emptySet(), setOf("other"), emptySet()))
    }

    @Test fun multipleSignersRequireTheExactSet() {
        assertTrue(AndroidUpdatePolicy.acceptsSigners(setOf("a", "b"), setOf("b", "a"), emptySet()))
        assertFalse(AndroidUpdatePolicy.acceptsSigners(setOf("a", "b"), setOf("a"), setOf("a", "b")))
        assertFalse(AndroidUpdatePolicy.acceptsSigners(setOf("a"), setOf("a", "b"), setOf("a")))
    }

    @Test fun staleOrUnrelatedSessionCallbacksAreRejected() {
        assertTrue(AndroidUpdatePolicy.acceptsCallback(5, 5, "current", "current"))
        assertFalse(AndroidUpdatePolicy.acceptsCallback(5, 4, "current", "current"))
        assertFalse(AndroidUpdatePolicy.acceptsCallback(5, 5, "current", "old"))
        assertFalse(AndroidUpdatePolicy.acceptsCallback(5, 5, "current", null))
        assertFalse(AndroidUpdatePolicy.acceptsCallback(-1, -1, "current", "current"))
    }

    @Test fun anInstallationCanBeCancelledOnlyBeforeCommit() {
        for (stage in listOf("preparing", "downloading", "ready", "permission", "installing")) {
            assertTrue(AndroidUpdatePolicy.canCancel(stage, false))
            assertFalse(AndroidUpdatePolicy.canCancel(stage, true))
        }
        for (stage in listOf("confirmation", "completed", "error", "cancelled", "")) {
            assertFalse(AndroidUpdatePolicy.canCancel(stage, false))
        }
    }

    @Test fun repeatedDownloadRequestsCannotReplaceAnActiveUpdate() {
        for (stage in listOf("preparing", "downloading", "ready", "permission", "installing", "confirmation")) {
            assertFalse(AndroidUpdatePolicy.canStart(stage))
        }
        for (stage in listOf("", "idle", "available", "completed", "error", "cancelled")) assertTrue(AndroidUpdatePolicy.canStart(stage))
        assertEquals("idle", AndroidUpdatePolicy.recovery("idle", false, false, false, false))
        assertEquals("available", AndroidUpdatePolicy.recovery("available", false, false, false, false))
    }

    @Test fun startupRecoveryCannotCancelWorkStartedAfterInitialization() {
        assertTrue(AndroidUpdatePolicy.canRecover(0, 0))
        assertFalse(AndroidUpdatePolicy.canRecover(0, 1))
        assertTrue(AndroidUpdatePolicy.canRecover(null, 1))
    }

    @Test fun installedApkDigestProvesCompletionAfterProcessReplacement() {
        assertEquals("completed", AndroidUpdatePolicy.recovery("installing", true, true, false, false))
        assertEquals("completed", AndroidUpdatePolicy.recovery("confirmation", true, true, true, true))
        assertEquals("awaiting_result", AndroidUpdatePolicy.recovery("installing", true, false, false, true))
    }

    @Test fun aPendingCommittedSessionSurvivesRestartWithoutBeingCommittedAgain() {
        assertEquals("installing", AndroidUpdatePolicy.recovery("installing", true, false, true, false))
        assertEquals("confirmation", AndroidUpdatePolicy.recovery("confirmation", true, false, true, false))
    }

    @Test fun interruptedCopyOrDownloadIsRecoverableErrorButReadyApkIsRetained() {
        assertEquals("error", AndroidUpdatePolicy.recovery("downloading", false, false, false, true))
        assertEquals("error", AndroidUpdatePolicy.recovery("installing", false, false, true, true))
        assertEquals("ready", AndroidUpdatePolicy.recovery("ready", false, false, false, true))
        assertEquals("permission", AndroidUpdatePolicy.recovery("permission", false, false, false, true))
        assertEquals("error", AndroidUpdatePolicy.recovery("ready", false, false, false, false))
    }

    @Test fun dismissedAndTerminalResultsAreNotResurrected() {
        assertEquals("", AndroidUpdatePolicy.recovery("", false, true, true, true))
        assertEquals("cancelled", AndroidUpdatePolicy.recovery("cancelled", false, true, true, true))
        assertEquals("completed", AndroidUpdatePolicy.recovery("completed", false, false, false, false))
    }

    @Test fun aTemporarilyMissingSessionWaitsForItsActualResult() {
        assertEquals("awaiting_result", AndroidUpdatePolicy.recovery("confirmation", true, false, false, true, 0))
        assertEquals("awaiting_result", AndroidUpdatePolicy.recovery("installing", true, false, false, true, 29_999))
        assertEquals("installing", AndroidUpdatePolicy.recovery("installing", true, false, true, true, 29_999))
    }

    @Test fun noCallbackWithinGraceProducesUnknownInsteadOfCancellationOrInfiniteWaiting() {
        assertEquals("unknown", AndroidUpdatePolicy.recovery("confirmation", true, false, false, true, 30_000))
        assertEquals("unknown", AndroidUpdatePolicy.recovery("error", true, false, false, true, 90_000, true))
        assertTrue(AndroidUpdatePolicy.canStart("error"))
    }

    @Test fun lateResultCanResolveUnknownWithoutAcceptingAnUnrelatedCallback() {
        assertTrue(AndroidUpdatePolicy.acceptsCallback(5, 5, "retained", "retained"))
        assertFalse(AndroidUpdatePolicy.acceptsCallback(5, 4, "retained", "old"))
        assertEquals("completed", AndroidUpdatePolicy.recovery("error", true, true, false, true, 31_000, true))
        assertEquals("installing", AndroidUpdatePolicy.recovery("error", true, false, true, true, 31_000, true))
    }

    @Test fun anAndroidAbortIsAnInstallationErrorNotProofOfUserCancellation() {
        assertEquals("installation_aborted", AndroidUpdatePolicy.failureReason(3))
        assertEquals("installation_failed", AndroidUpdatePolicy.failureReason(2))
        assertEquals("installation_failed", AndroidUpdatePolicy.failureReason(4))
    }

    @Test fun aStaleTimerCannotSuppressRecoveryForTheNextAttempt() {
        val gate = AndroidUpdateRecoveryGate()
        assertTrue(gate.schedule("attempt-a"))
        assertFalse(gate.schedule("attempt-a"))
        gate.reset()
        assertTrue(gate.schedule("attempt-b"))
        assertFalse(gate.consume("attempt-a"))
        assertTrue(gate.consume("attempt-b"))
        assertTrue(gate.schedule("attempt-b"))
    }

    @Test fun dismissingTheWorkflowPreservesTheLastTerminalDiagnostic() {
        val diagnostics = AndroidUpdateDiagnostics()
        val failure = "{\"stage\":\"error\",\"installerStatus\":3,\"installerLegacyStatus\":-115,\"message\":\"INSTALL_FAILED_ABORTED\"}"
        diagnostics.record("error", failure)
        assertEquals(failure, diagnostics.snapshot("{}"))
        val restored = AndroidUpdateDiagnostics(diagnostics.lastResult)
        assertEquals(failure, restored.snapshot("{}"))
        restored.record("ready", "{\"stage\":\"ready\"}")
        assertEquals(failure, restored.lastResult)
        assertEquals("{\"stage\":\"ready\"}", restored.snapshot("{\"stage\":\"ready\"}"))
        restored.record("completed", "{\"stage\":\"completed\"}")
        assertEquals("{\"stage\":\"completed\"}", restored.snapshot("{}"))
    }

    @Test fun channelCandidateEvaluationHandlesForwardSwitchEqualCodeAndDowngrade() {
        assertEquals("release", AndroidUpdatePolicy.normalizeChannel(null))
        assertEquals("beta", AndroidUpdatePolicy.normalizeChannel("BETA"))
        assertEquals("nightly", AndroidUpdatePolicy.normalizeChannel("canary"))

        assertEquals(
            AndroidUpdatePolicy.ChannelCandidateDecision.AVAILABLE,
            AndroidUpdatePolicy.evaluateChannelCandidate("release", "release", 2041000L, 2041100L, true, null, "a".repeat(64))
        )
        assertEquals(
            AndroidUpdatePolicy.ChannelCandidateDecision.UP_TO_DATE,
            AndroidUpdatePolicy.evaluateChannelCandidate("release", "release", 2041000L, 2041000L, false, null, "a".repeat(64))
        )
        assertEquals(
            AndroidUpdatePolicy.ChannelCandidateDecision.AVAILABLE,
            AndroidUpdatePolicy.evaluateChannelCandidate("release", "beta", 2041000L, 2041000L, false, "b".repeat(64), "a".repeat(64))
        )
        assertEquals(
            AndroidUpdatePolicy.ChannelCandidateDecision.UP_TO_DATE,
            AndroidUpdatePolicy.evaluateChannelCandidate("release", "beta", 2041000L, 2041000L, false, "a".repeat(64), "a".repeat(64))
        )
        assertEquals(
            AndroidUpdatePolicy.ChannelCandidateDecision.DOWNGRADE_REQUIRES_REINSTALL,
            AndroidUpdatePolicy.evaluateChannelCandidate("nightly", "release", 2050000L, 2041000L, false, "b".repeat(64), "a".repeat(64))
        )
    }
}
