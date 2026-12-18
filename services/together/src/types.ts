import type { WebSocket } from 'ws';

export interface RoomMember {
	id: string;
	socket: WebSocket;
	joinedAt: number;
	lastPing: number;
}

export interface RoomStats {
	name: string;
	membersCount: number;
	createdAt: number;
	messagesRelayed: number;
}

export interface ServerMetrics {
	status: 'healthy';
	uptimeSeconds: number;
	activeRooms: number;
	totalConnections: number;
	messagesRelayedTotal: number;
	memoryUsageMb: number;
}
