/**
 * Seaow Connect credential persistence and REST API client helpers (`https://api.seaow.com`).
 * Handles pairing code creation/claiming, linked device listing/unlinking, and 401 credential reset signals.
 */

import {
	SEAOW_API_ORIGIN,
	type ConnectPlatform,
	type LinkedDevice,
	type StoredConnectCreds
} from './connectProtocol.ts';

const STORAGE_KEY = 'seaow:connect:v1';

export interface PairCreateResponse {
	groupId?: string;
	deviceToken?: string;
	code?: string;
	qrUri?: string;
	expiresAt?: number;
	activeDeviceId?: string | null;
	devices?: LinkedDevice[];
	serverTime?: number;
	error?: string;
}

export interface PairClaimResponse {
	groupId?: string;
	deviceToken?: string;
	activeDeviceId?: string | null;
	devices?: LinkedDevice[];
	serverTime?: number;
	error?: string;
}

export interface GroupDevicesResponse {
	activeDeviceId?: string | null;
	devices?: LinkedDevice[];
	serverTime?: number;
}

export function loadStoredConnectCreds(): Partial<StoredConnectCreds> | null {
	try {
		const raw = localStorage.getItem(STORAGE_KEY);
		if (!raw) return null;
		return JSON.parse(raw) as Partial<StoredConnectCreds>;
	} catch {
		return null;
	}
}

export function saveStoredConnectCreds(payload: StoredConnectCreds): void {
	try {
		localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
	} catch {}
}

export async function postPairCreate(params: {
	deviceId: string;
	deviceName: string;
	platform: ConnectPlatform;
	groupId?: string;
	deviceToken?: string;
}): Promise<{ status: number; ok: boolean; data: PairCreateResponse }> {
	const hadGroupCreds = Boolean(params.groupId && params.deviceToken);
	const res = await fetch(`${SEAOW_API_ORIGIN}/v1/connect/pair/create`, {
		method: 'POST',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({
			deviceId: params.deviceId,
			deviceName: params.deviceName,
			platform: params.platform,
			...(hadGroupCreds ? { groupId: params.groupId, deviceToken: params.deviceToken } : {})
		})
	});
	const data = (await res.json().catch(() => ({}))) as PairCreateResponse;
	return { status: res.status, ok: res.ok, data };
}

export async function postPairClaim(params: {
	code: string;
	deviceId: string;
	deviceName: string;
	platform: ConnectPlatform;
}): Promise<{ status: number; ok: boolean; data: PairClaimResponse }> {
	const res = await fetch(`${SEAOW_API_ORIGIN}/v1/connect/pair/claim`, {
		method: 'POST',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify(params)
	});
	const data = (await res.json().catch(() => ({}))) as PairClaimResponse;
	return { status: res.status, ok: res.ok, data };
}

export async function fetchGroupDevices(params: {
	groupId: string;
	deviceId: string;
	deviceToken: string;
}): Promise<{ status: number; ok: boolean; data?: GroupDevicesResponse }> {
	const res = await fetch(`${SEAOW_API_ORIGIN}/v1/connect/devices?groupId=${encodeURIComponent(params.groupId)}`, {
		headers: {
			authorization: `Bearer ${params.deviceToken}`,
			'x-seaow-device-id': params.deviceId
		}
	});
	if (res.status === 401 || !res.ok) return { status: res.status, ok: res.ok };
	const data = (await res.json()) as GroupDevicesResponse;
	return { status: res.status, ok: true, data };
}

export async function deleteGroupDevice(params: {
	groupId: string;
	targetDeviceId: string;
	deviceId: string;
	deviceToken: string;
}): Promise<{ status: number; ok: boolean; data?: GroupDevicesResponse }> {
	const res = await fetch(
		`${SEAOW_API_ORIGIN}/v1/connect/devices/${encodeURIComponent(params.targetDeviceId)}?groupId=${encodeURIComponent(params.groupId)}`,
		{
			method: 'DELETE',
			headers: {
				authorization: `Bearer ${params.deviceToken}`,
				'x-seaow-device-id': params.deviceId
			}
		}
	);
	if (res.status === 401 || !res.ok) return { status: res.status, ok: res.ok };
	const data = (await res.json()) as GroupDevicesResponse;
	return { status: res.status, ok: true, data };
}
