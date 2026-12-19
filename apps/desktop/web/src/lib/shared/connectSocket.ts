/**
 * Authenticated WebSocket transport, heartbeat/drift-sync scheduler, and exponential-backoff
 * reconnection controller for Seaow Connect (`wss://api.seaow.com/v1/connect/ws`).
 */

import { sanitizeDeviceName, SEAOW_API_ORIGIN, type ConnectCommand, type LinkedDevice } from './connectProtocol.ts';

export const WS_PING_INTERVAL_MS = 25_000;
const ACTIVE_DRIFT_SYNC_INTERVAL_MS = 15_000;

export interface ConnectSocketMessage {
	type?: string;
	activeDeviceId?: string | null;
	devices?: LinkedDevice[];
	serverTime?: number;
	command?: string;
	payload?: Record<string, unknown>;
}

export interface ConnectSocketCallbacks {
	getCredentials(): { groupId: string; deviceId: string; deviceToken: string; deviceName?: string };
	onConnectedChange(connected: boolean): void;
	onWelcome(msg: ConnectSocketMessage): void;
	onDevicesUpdated(msg: ConnectSocketMessage): void;
	onCommand(command: string, payload: Record<string, unknown>): void;
	onAuthRejected(): void;
	onDisconnected(): void;
	onDriftSyncTick(): void;
}

export class ConnectSocketClient {
	private ws: WebSocket | null = null;
	private wsGroupId = '';
	private sentDeviceName = '';
	private pingTimer: ReturnType<typeof setInterval> | null = null;
	private driftSyncTimer: ReturnType<typeof setInterval> | null = null;
	private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
	private reconnectDelayMs = 4000;

	constructor(private readonly callbacks: ConnectSocketCallbacks) {}

	isOpenForGroup(groupId: string): boolean {
		return Boolean(this.ws && this.ws.readyState < WebSocket.CLOSING && this.wsGroupId === groupId);
	}

	isOpen(): boolean {
		return Boolean(this.ws && this.ws.readyState === WebSocket.OPEN);
	}

	ensureAlive(): boolean {
		const { groupId, deviceToken } = this.callbacks.getCredentials();
		if (!groupId || !deviceToken) return false;
		if (!this.ws || this.ws.readyState >= WebSocket.CLOSING) {
			this.reconnectDelayMs = 4000;
			this.connect();
			return true;
		}
		return false;
	}

	sendJson(payload: unknown): boolean {
		if (!this.ws || this.ws.readyState !== WebSocket.OPEN) return false;
		try {
			this.ws.send(JSON.stringify(payload));
			return true;
		} catch {
			return false;
		}
	}

	sendCommand(targetDeviceId: string, command: ConnectCommand, payload: Record<string, unknown> = {}): boolean {
		if (!this.isOpen()) {
			this.ensureAlive();
			return false;
		}
		return this.sendJson({ type: 'command', targetDeviceId, command, payload });
	}

	connect(): void {
		const { groupId, deviceId, deviceToken } = this.callbacks.getCredentials();
		if (typeof WebSocket === 'undefined' || !groupId || !deviceToken) return;
		this.disconnect();
		try {
			const wsUrl = `${SEAOW_API_ORIGIN.replace(/^https:/, 'wss:')}/v1/connect/ws?groupId=${encodeURIComponent(groupId)}&deviceId=${encodeURIComponent(deviceId)}`;
			const ws = new WebSocket(wsUrl);
			this.ws = ws;
			this.wsGroupId = groupId;
			ws.onopen = () => {
				if (this.ws !== ws) return;
				const latest = this.callbacks.getCredentials();
				const cleanName = sanitizeDeviceName(latest.deviceName);
				this.sentDeviceName = cleanName;
				ws.send(
					JSON.stringify(
						cleanName
							? { type: 'auth', token: latest.deviceToken || deviceToken, deviceName: cleanName }
							: { type: 'auth', token: deviceToken }
					)
				);
				this.startHeartbeat(ws);
			};
			ws.onmessage = (ev) => {
				try {
					const msg = JSON.parse(String(ev.data)) as ConnectSocketMessage;
					if (msg.type === 'welcome') {
						this.reconnectDelayMs = 4000;
						this.callbacks.onConnectedChange(true);
						this.callbacks.onWelcome(msg);
					} else if (msg.type === 'devices_updated' && Array.isArray(msg.devices)) {
						this.callbacks.onDevicesUpdated(msg);
					} else if (msg.type === 'command' && msg.command) {
						this.callbacks.onCommand(msg.command, msg.payload ?? {});
					}
				} catch {}
			};
			ws.onclose = (ev) => {
				if (this.ws !== ws) return;
				this.stopHeartbeat();
				this.ws = null;
				this.wsGroupId = '';
				this.sentDeviceName = '';
				this.callbacks.onConnectedChange(false);
				if (ev.code === 4001 || ev.code === 4003) {
					this.callbacks.onAuthRejected();
					return;
				}
				this.callbacks.onDisconnected();
				const creds = this.callbacks.getCredentials();
				if (creds.groupId && creds.deviceToken) {
					const delay = this.reconnectDelayMs;
					this.reconnectDelayMs = Math.min(30_000, this.reconnectDelayMs * 2);
					this.reconnectTimer = setTimeout(() => this.connect(), delay);
				}
			};
			ws.onerror = () => {
				this.callbacks.onConnectedChange(false);
			};
		} catch {}
	}

	disconnect(): void {
		this.stopHeartbeat();
		if (this.reconnectTimer !== null) {
			clearTimeout(this.reconnectTimer);
			this.reconnectTimer = null;
		}
		if (this.ws) {
			try {
				this.ws.close();
			} catch {}
			this.ws = null;
		}
		this.wsGroupId = '';
		this.sentDeviceName = '';
		this.callbacks.onConnectedChange(false);
	}

	syncDeviceName(deviceName: string): void {
		const cleanName = sanitizeDeviceName(deviceName);
		if (!cleanName || cleanName === this.sentDeviceName) return;
		if (this.ws && this.ws.readyState === WebSocket.OPEN) {
			const { deviceToken } = this.callbacks.getCredentials();
			if (deviceToken && this.sendJson({ type: 'auth', token: deviceToken, deviceName: cleanName })) {
				this.sentDeviceName = cleanName;
			}
		}
	}

	private startHeartbeat(ws: WebSocket): void {
		this.stopHeartbeat();
		this.pingTimer = setInterval(() => {
			if (this.ws !== ws || ws.readyState !== WebSocket.OPEN) {
				this.stopHeartbeat();
				return;
			}
			try {
				ws.send(JSON.stringify({ type: 'ping' }));
			} catch {
				this.stopHeartbeat();
			}
		}, WS_PING_INTERVAL_MS);
		this.driftSyncTimer = setInterval(() => {
			if (this.ws !== ws || ws.readyState !== WebSocket.OPEN) {
				this.stopHeartbeat();
				return;
			}
			this.callbacks.onDriftSyncTick();
		}, ACTIVE_DRIFT_SYNC_INTERVAL_MS);
	}

	private stopHeartbeat(): void {
		if (this.pingTimer !== null) {
			clearInterval(this.pingTimer);
			this.pingTimer = null;
		}
		if (this.driftSyncTimer !== null) {
			clearInterval(this.driftSyncTimer);
			this.driftSyncTimer = null;
		}
	}
}
