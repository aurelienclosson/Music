/**
 * Domain types and postponement delay table for the Android native APK updater (`lib/mobile/updater.svelte.ts`).
 * Extracted to keep the reactive updater state machine compact (`<= 680` lines) while preserving zero runtime overhead.
 */

export type MobilePostponeDelay = '1h' | '4h' | '8h' | '24h' | 'never';
export type MobileUpdateStatus = 'idle' | 'checking' | 'none' | 'available' | 'installing' | 'failed';
export type MobileUpdateStage =
	| 'preparing'
	| 'downloading'
	| 'ready'
	| 'permission'
	| 'installing'
	| 'confirmation'
	| 'completed'
	| 'cancelled'
	| 'error';

export interface AndroidUpdatePayload {
	type: string;
	stage?: string;
	got?: number;
	total?: number;
	percent?: number;
	canCancel?: boolean;
	reason?: string;
	message?: string;
	installerStatus?: number;
	installerLegacyStatus?: number;
	versionName?: string;
	sha256?: string;
}

export interface MobileUpdateInfo {
	version: string;
	notes?: string | null;
	downloadUrl: string;
	sha256?: string | null;
	pubDate?: string | null;
	size?: number | null;
}

export interface AndroidBuildInfo {
	versionName?: string;
	versionCode?: number;
	lastUpdateTime?: number;
	apkSha256?: string;
	distributionFlavor?: string;
	isStoreManaged?: boolean;
	allowsApkSideload?: boolean;
	storeKind?: string;
	storeName?: string;
}

export interface MobilePostponeConfig {
	buildKey: string;
	until: number;
	autoInstall: boolean;
	delay: MobilePostponeDelay;
}
