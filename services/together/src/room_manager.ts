import crypto from 'node:crypto';
import type { WebSocket, RawData } from 'ws';
import type { RoomMember, RoomStats } from './types.js';

export const MAX_MEMBERS_PER_ROOM = 8;
export const MAX_ROOMS = 5000;
export const MAX_MESSAGE_BYTES = 64 * 1024;
export const ROOM_ID_PATTERN = /^[A-Za-z0-9_-]{16,64}$/;
const RATE_WINDOW_MS = 10_000;
const MAX_MESSAGES_PER_WINDOW = 40;
const MAX_BYTES_PER_WINDOW = 512 * 1024;

interface Room {
	name: string;
	createdAt: number;
	members: Map<WebSocket, RoomMember>;
	messagesRelayed: number;
}

export class RoomManager {
	private readonly rooms = new Map<string, Room>();
	private readonly socketRates = new WeakMap<WebSocket, { count: number; bytes: number; resetAt: number }>();
	private totalMessagesRelayed = 0;

	private checkSocketRate(socket: WebSocket, bytes: number, now: number): boolean {
		let bucket = this.socketRates.get(socket);
		if (!bucket || bucket.resetAt <= now) {
			bucket = { count: 0, bytes: 0, resetAt: now + RATE_WINDOW_MS };
			this.socketRates.set(socket, bucket);
		}
		bucket.count += 1;
		bucket.bytes += bytes;
		return bucket.count <= MAX_MESSAGES_PER_WINDOW && bucket.bytes <= MAX_BYTES_PER_WINDOW;
	}

	public get activeRoomsCount(): number {
		return this.rooms.size;
	}

	public get totalConnectionsCount(): number {
		let total = 0;
		for (const room of this.rooms.values()) {
			total += room.members.size;
		}
		return total;
	}

	public get totalRelayedCount(): number {
		return this.totalMessagesRelayed;
	}

	public joinRoom(roomName: string, socket: WebSocket): { success: boolean; reason?: string } {
		if (!ROOM_ID_PATTERN.test(roomName)) {
			return { success: false, reason: 'Invalid room identifier format.' };
		}

		let room = this.rooms.get(roomName);
		if (!room) {
			if (this.rooms.size >= MAX_ROOMS) {
				return { success: false, reason: 'Server room capacity reached.' };
			}
			room = {
				name: roomName,
				createdAt: Date.now(),
				members: new Map<WebSocket, RoomMember>(),
				messagesRelayed: 0
			};
			this.rooms.set(roomName, room);
		}

		if (room.members.size >= MAX_MEMBERS_PER_ROOM) {
			return { success: false, reason: 'This room is currently full.' };
		}

		const memberId = crypto.randomBytes(8).toString('base64url');
		const member: RoomMember = {
			id: memberId,
			socket,
			joinedAt: Date.now(),
			lastPing: Date.now()
		};

		room.members.set(socket, member);
		return { success: true };
	}

	public handleMessage(roomName: string, senderSocket: WebSocket, data: RawData, isBinary: boolean): void {
		const room = this.rooms.get(roomName);
		if (!room) return;

		const sender = room.members.get(senderSocket);
		if (!sender) return;
		sender.lastPing = Date.now();

		const size = Buffer.isBuffer(data)
			? data.length
			: Array.isArray(data)
				? data.reduce((acc, chunk) => acc + chunk.length, 0)
				: data.byteLength;
		if (size > MAX_MESSAGE_BYTES) {
			senderSocket.close(1009, 'Message payload exceeds maximum allowed size (64 KB)');
			return;
		}
		const now = Date.now();
		if (!this.checkSocketRate(senderSocket, size, now)) {
			senderSocket.close(4029, 'Message rate limit exceeded');
			return;
		}

		room.messagesRelayed++;
		this.totalMessagesRelayed++;

		for (const [socket] of room.members) {
			if (socket === senderSocket) continue;
			if (socket.readyState === socket.OPEN && socket.bufferedAmount <= MAX_MESSAGE_BYTES * 8) {
				try {
					socket.send(data, { binary: isBinary });
				} catch {
					// Client socket will be dropped on close
				}
			}
		}
	}

	public leaveRoom(roomName: string, socket: WebSocket): void {
		const room = this.rooms.get(roomName);
		if (!room) return;

		room.members.delete(socket);

		if (room.members.size === 0) {
			this.rooms.delete(roomName);
		}
	}

	public updatePing(roomName: string, socket: WebSocket): void {
		const room = this.rooms.get(roomName);
		if (!room) return;

		const member = room.members.get(socket);
		if (member) {
			member.lastPing = Date.now();
		}
	}

	public evictStaleMembers(maxSilenceMs: number): void {
		const now = Date.now();
		for (const [roomName, room] of this.rooms.entries()) {
			for (const [socket, member] of room.members.entries()) {
				if (now - member.lastPing > maxSilenceMs) {
					room.members.delete(socket);
					try {
						socket.terminate();
					} catch {
						// Ignore termination errors
					}
				}
			}
			if (room.members.size === 0) {
				this.rooms.delete(roomName);
			}
		}
	}

	public getStats(): RoomStats[] {
		const result: RoomStats[] = [];
		for (const [name, room] of this.rooms.entries()) {
			result.push({
				name,
				membersCount: room.members.size,
				createdAt: room.createdAt,
				messagesRelayed: room.messagesRelayed
			});
		}
		return result;
	}
}

