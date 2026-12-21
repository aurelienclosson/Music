package com.seaow.music.bridge

/**
 * Pure-Kotlin domain models and error boundary for the stateful `FfiSeaowRuntime` UniFFI bridge.
 *
 * Mirrors every strongly typed record and canonical JSON DTO returned by
 * `core/src/ffi/{runtime,runtime_types,runtime_taste,runtime_ws}.rs` while keeping zero Android
 * framework imports so host JVM unit tests execute deterministically without `android.jar`.
 */
enum class RuntimeErrorKind {
    SIGN_IN_REQUIRED,
    PREMIUM_REQUIRED,
    AUTH_REJECTED,
    INVALID_ARGUMENT,
    INVALID_JSON,
    NETWORK,
    CRYPTO,
    RUNTIME
}

class SeaowRuntimeException(
    val kind: RuntimeErrorKind,
    val reason: String,
    cause: Throwable? = null
) : Exception("${kind.name}: $reason", cause)

enum class RuntimeSubscriptionPlan {
    PREMIUM,
    FREE,
    UNKNOWN
}

data class RuntimeAuthSnapshot(
    val signedIn: Boolean = false,
    val accountId: String? = null,
    val fullName: String = "",
    val handle: String? = null,
    val avatarUrl: String? = null,
    val channelId: String? = null,
    val plan: RuntimeSubscriptionPlan = RuntimeSubscriptionPlan.UNKNOWN,
    val authuser: String = "0",
    val pageId: String? = null,
    val sessionEpoch: Long = 0L
)

data class RuntimeSignOutResult(
    val previousAccountId: String? = null,
    val sessionEpoch: Long = 0L,
    val purgeOfflineVault: Boolean = true,
    val haltPlayback: Boolean = true
)

data class RuntimeResolvedStream(
    val trackId: String,
    val isOffline: Boolean,
    val offlineSeaoPath: String? = null,
    val mimeType: String? = null,
    val totalBytes: Long? = null,
    val chunkSize: Int? = null,
    val url: String? = null,
    val userAgent: String? = null,
    val expiresAt: Long? = null,
    val pingUrl: String? = null
)

data class RuntimeResolvedVideoStream(
    val videoUrl: String,
    val audioUrl: String? = null,
    val userAgent: String,
    val pingUrl: String? = null
)

data class RuntimeOfflineCoverBytes(
    val bytes: ByteArray,
    val mimeType: String
) {
    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is RuntimeOfflineCoverBytes) return false
        return bytes.contentEquals(other.bytes) && mimeType == other.mimeType
    }

    override fun hashCode(): Int = 31 * bytes.contentHashCode() + mimeType.hashCode()
}

data class RuntimePlaylistChoice(
    val id: String,
    val title: String,
    val contains: Boolean
)

data class RuntimeOfflineTrack(
    val entry: FfiTrack,
    val sizeBytes: Long = 0L,
    val downloadedAt: Long = 0L,
    val hasLyrics: Boolean = false,
    val coverHash: String? = null
)

data class RuntimeOfflineCollection(
    val id: String,
    val kind: String,
    val title: String,
    val subtitle: String = "",
    val artist: String = "",
    val artistId: String? = null,
    val description: String = "",
    val cover: String? = null,
    val coverHash: String? = null,
    val trackIds: List<String> = emptyList(),
    val downloadedCount: Int = 0,
    val totalCount: Int = 0,
    val downloadedAt: Long = 0L,
    val sourceComplete: Boolean = true
)

data class RuntimeOfflineSnapshot(
    val generation: Long = 0L,
    val revision: Long = 0L,
    val tracks: List<RuntimeOfflineTrack> = emptyList(),
    val collections: List<RuntimeOfflineCollection> = emptyList(),
    val queue: List<String> = emptyList(),
    val progress: Map<String, Int> = emptyMap(),
    val totalBytes: Long = 0L,
    val unavailableTrackIds: List<String> = emptyList()
) {
    val downloadedTrackIds: Set<String> get() = tracks.mapTo(HashSet()) { it.entry.id }
    val downloadedCollectionIds: Set<String> get() = collections.mapTo(HashSet()) { it.id }
}

enum class RuntimeTasteSignalKind(val wireName: String) {
    COMPLETED("completed"),
    REPLAYED("replayed"),
    LIKED("liked"),
    MANUAL_SEARCH_PICK("manualSearchPick"),
    FAST_SKIP("fastSkip"),
    LATE_SKIP("lateSkip")
}

data class RuntimeTasteCandidate(
    val id: String,
    val title: String,
    val artist: String,
    val album: String = "",
    val durationSecs: Int = 0,
    val coverUrl: String? = null,
    val hasVideoClip: Boolean = false
)

data class RuntimeLastFmStatus(
    val connected: Boolean = false,
    val username: String? = null,
    val configured: Boolean = false,
    val pendingScrobbles: Int = 0
)

data class RuntimeConnectCredentials(
    val groupId: String,
    val deviceId: String,
    val deviceToken: String,
    val deviceName: String? = null
)

data class RuntimeConnectDevice(
    val deviceId: String,
    val deviceName: String,
    val platform: String,
    val online: Boolean,
    val outputName: String = "",
    val active: Boolean = false,
    val playbackTrackId: String? = null,
    val playbackTitle: String = "",
    val playbackArtist: String = "",
    val playbackPlaying: Boolean = false
)

data class RuntimePairCreateResult(
    val groupId: String,
    val deviceId: String,
    val deviceToken: String?,
    val code: String,
    val qrUri: String,
    val expiresAt: Long,
    val activeDeviceId: String? = null,
    val devices: List<RuntimeConnectDevice> = emptyList()
)

data class RuntimePairClaimResult(
    val groupId: String,
    val deviceId: String,
    val deviceToken: String,
    val activeDeviceId: String? = null,
    val devices: List<RuntimeConnectDevice> = emptyList()
)

data class RuntimeConnectDevicesResult(
    val activeDeviceId: String? = null,
    val devices: List<RuntimeConnectDevice> = emptyList()
)

sealed class RuntimeConnectWsEvent {
    data object Connected : RuntimeConnectWsEvent()
    data class DevicesUpdated(
        val activeDeviceId: String?,
        val devices: List<RuntimeConnectDevice>
    ) : RuntimeConnectWsEvent()
    data class RemoteCommand(
        val fromDeviceId: String,
        val command: String,
        val seekSeconds: Double? = null,
        val volumePercent: Int? = null,
        val transferTracks: List<FfiConnectTrack> = emptyList(),
        val transferIndex: Int = 0,
        val transferPosition: Double = 0.0,
        val transferPlaying: Boolean = true
    ) : RuntimeConnectWsEvent()
    data class Disconnected(val willReconnect: Boolean, val reason: String) : RuntimeConnectWsEvent()
    data class AuthRejected(val code: Int, val reason: String) : RuntimeConnectWsEvent()
    data class Error(val reason: String) : RuntimeConnectWsEvent()
}

data class RuntimeTogetherStartConfig(
    val roomId: String,
    val roomKeyBase64Url: String,
    val localSenderId: String,
    val role: String, // "leader" | "peer"
    val relayOverride: String? = null
)

data class RuntimeTogetherDerivedRoom(
    val canonicalCode: String,
    val relayServer: String,
    val roomId: String,
    val roomKeyBase64Url: String
)

sealed class RuntimeTogetherWsEvent {
    data object Connected : RuntimeTogetherWsEvent()
    data class Message(
        val from: String,
        val seq: Long,
        val type: String,
        val name: String? = null,
        val playing: Boolean? = null,
        val position: Double? = null,
        val trackId: String? = null,
        val currentTrack: FfiTrack? = null,
        val queueTracks: List<FfiTrack> = emptyList(),
        val queueIndex: Int = 0
    ) : RuntimeTogetherWsEvent()
    data class Disconnected(val willReconnect: Boolean, val reason: String) : RuntimeTogetherWsEvent()
    data class RoomUnavailable(val code: Int, val reason: String) : RuntimeTogetherWsEvent()
    data class RejectedFrame(val reason: String) : RuntimeTogetherWsEvent()
}
