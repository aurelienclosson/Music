import { auth } from '#lib/shared/auth.svelte.ts';
import { t } from '#lib/shared/i18n.svelte.ts';
import { player } from '#lib/shared/player.svelte.ts';
import {
	importKey,
	inviteText,
	newInvite,
	open,
	parseInvite,
	RELAY,
	queueWindow,
	randomToken,
	resolveInviteKeys,
	roomAddress,
	seal,
	type Invite,
	type Member,
	type MessageBody
} from '#lib/shared/together.ts';
import { toast } from '#lib/shared/toast.svelte.ts';
import { ui } from '#lib/shared/ui.svelte.ts';

/** How often the leader tells the others where it is (seconds). */
const BEAT_EVERY = 6;
/** A member further than this from the leader (seconds) is brought back to it. */
const DRIFT = 2.5;
/** The connection is retried this many times (every few seconds) before giving up. */
const RETRIES = 8;
/** Maximum tracked peers in replay protection map. */
const MAX_TRACKED_PEERS = 64;

export type Status = 'off' | 'connecting' | 'on';
/** Why a session is not working: the relay is out of reach, the room is full, or the invitation is not valid. */
export type Problem = '' | 'server' | 'invite' | 'full';

/**
 * A listening session: the people in it hear the same track at the same point. Each member plays it on their own
 * account; only small E2E-encrypted messages (which track, play/pause, position) go through the relay.
 */
class Together {
	status = $state<Status>('off');
	problem = $state<Problem>('');
	/** The other members (this one is not in the list). */
	members = $state<Member[]>([]);
	/** The invitation of the current session, to pass around. */
	invitation = $state('');

	/** This machine in the session (rotated per session so rejoins never collide with replay protection). */
	me = randomToken(9);

	private invite: Invite | null = null;
	private socket: WebSocket | undefined;
	private key: CryptoKey | undefined;
	/** Whoever acted last leads: its clock is the one the others follow. */
	private leader = false;
	private beat: ReturnType<typeof setInterval> | undefined;
	private retry: ReturnType<typeof setTimeout> | undefined;
	private tries = 0;
	private lost = 0;
	/** The connection has worked at least once: only then is it worth retrying for long. */
	private opened = false;
	/** Monotonic session generation preventing concurrent start/join races. */
	private sessionGeneration = 0;
	/** Per-session outgoing monotonic sequence number. */
	private outSeq = 0;
	/** Serializes outgoing AES-GCM encryption so sequence numbers arrive in FIFO order. */
	private sendChain: Promise<void> = Promise.resolve();
	/** Serializes incoming AES-GCM decryption & replay checks in WebSocket arrival order. */
	private receiveChain: Promise<void> = Promise.resolve();
	/** Socket awaiting asynchronous goodbye flush before immediate close. */
	private closingSocket: { socket: WebSocket; timer: ReturnType<typeof setTimeout> } | undefined;
	/** Per-sender last accepted sequence number (replay defense). */
	private lastSeqBySender = new Map<string, number>();

	constructor() {
		if (typeof window !== 'undefined') {
			window.addEventListener('online', () => this.resumeConnection());
			document.addEventListener('visibilitychange', () => {
				if (document.visibilityState === 'visible') {
					this.resumeConnection();
				}
			});
		}
	}

	/** Reconnects or resyncs immediately after mobile network switches (Wi-Fi <-> cellular) or screen wake. */
	private resumeConnection() {
		if (!this.active || !this.invite || !this.key) return;
		const state = this.socket?.readyState;
		if (state !== WebSocket.OPEN && state !== WebSocket.CONNECTING) {
			clearTimeout(this.retry);
			this.tries = 0;
			this.status = 'connecting';
			this.open();
		} else if (state === WebSocket.OPEN) {
			if (this.leader) {
				this.heartbeat();
			}
		}
	}

	get active() {
		return this.status !== 'off';
	}

	get name() {
		return ui.displayName.trim() || auth.name || t('together.guest');
	}

	/** Starts a session on the relay. */
	async start() {
		if (this.active) return;
		this.leader = true;
		await this.connect(newInvite(RELAY));
	}

	/** Joins the session of an invitation. Returns false when the text is not an invitation. */
	async join(text: string): Promise<boolean> {
		const invite = parseInvite(text);
		if (!invite) return false;
		this.leave();
		this.leader = false;
		await this.connect(invite);
		return true;
	}

	leave() {
		this.sessionGeneration += 1;
		if (this.status === 'off') {
			this.closePendingSocket();
			return;
		}
		const socket = this.socket;
		const key = this.key;
		const room = this.invite?.room;
		const from = this.me;
		let sendingBye = false;
		if (socket && socket.readyState === WebSocket.OPEN && key && room) {
			sendingBye = true;
			const byeSeq = ++this.outSeq;
			this.sendChain = this.sendChain.then(async () => {
				if (socket.readyState !== WebSocket.OPEN) return;
				try {
					socket.send(await seal(key, room, { t: 'bye', from, seq: byeSeq }));
				} catch {
					// socket already closing
				} finally {
					if (this.closingSocket?.socket === socket) {
						this.closePendingSocket();
					} else {
						try {
							socket.close(1000);
						} catch {
							// ignore
						}
					}
				}
			});
		}
		this.close(!sendingBye);
		this.status = 'off';
		this.problem = '';
		this.members = [];
		this.invitation = '';
		this.invite = null;
		this.key = undefined;
		this.outSeq = 0;
		this.lastSeqBySender.clear();
	}

	/** Puts the invitation on the clipboard. */
	async copyInvite() {
		if (!this.invitation) return;
		try {
			await navigator.clipboard.writeText(this.invitation);
			toast.show(t('together.copied'));
		} catch {
			toast.show(t('together.copyFailed'));
		}
	}

	private async connect(rawInvite: Invite) {
		const gen = ++this.sessionGeneration;
		this.me = randomToken(9);
		this.problem = '';
		this.status = 'connecting';
		this.tries = 0;
		this.lost = 0;
		this.opened = false;
		this.outSeq = 0;
		this.sendChain = Promise.resolve();
		this.receiveChain = Promise.resolve();
		this.lastSeqBySender.clear();
		try {
			const resolved = await resolveInviteKeys(rawInvite);
			if (gen !== this.sessionGeneration) return;
			const key = await importKey(resolved.key);
			if (gen !== this.sessionGeneration) return;
			this.invite = resolved;
			this.invitation = inviteText(resolved);
			this.key = key;
		} catch {
			if (gen !== this.sessionGeneration) return;
			this.problem = 'invite';
			this.status = 'off';
			return;
		}
		player.sync = (kind) => void this.announce(kind);
		this.open();
	}

	private open() {
		const gen = this.sessionGeneration;
		const invite = this.invite;
		if (!invite || !invite.room) return;
		this.closePendingSocket();
		if (this.socket) {
			const prev = this.socket;
			this.socket = undefined;
			prev.onopen = null;
			prev.onmessage = null;
			prev.onclose = null;
			try {
				prev.close(1000);
			} catch {
				// ignore
			}
		}
		let socket: WebSocket;
		try {
			socket = new WebSocket(roomAddress(invite));
		} catch {
			this.fail('server');
			return;
		}
		socket.binaryType = 'arraybuffer';
		this.socket = socket;
		socket.onopen = () => {
			if (this.socket !== socket || gen !== this.sessionGeneration) return;
			const reconnected = this.opened;
			this.status = 'on';
			this.problem = '';
			this.tries = 0;
			this.opened = true;
			this.members = [];
			void this.send({ t: 'hello', from: this.me, name: this.name });
			if (reconnected && this.leader) {
				this.heartbeat();
			}
			clearInterval(this.beat);
			this.beat = setInterval(() => this.heartbeat(), BEAT_EVERY * 1000);
		};
		socket.onmessage = (e) => {
			if (this.socket === socket && gen === this.sessionGeneration && e.data instanceof ArrayBuffer) {
				const data = e.data;
				this.receiveChain = this.receiveChain
					.then(() => {
						if (this.socket !== socket || gen !== this.sessionGeneration || this.status === 'off') return;
						return this.receive(data);
					})
					.catch(() => {});
			}
		};
		socket.onclose = (e) => {
			if (this.socket !== socket || gen !== this.sessionGeneration || this.status === 'off') return;
			clearInterval(this.beat);
			if (e.code === 4003) {
				this.fail('full');
				return;
			}
			this.retryLater();
		};
	}

	private retryLater() {
		const gen = this.sessionGeneration;
		if (this.tries >= (this.opened ? RETRIES : 1)) return this.fail('server');
		this.status = 'connecting';
		this.tries += 1;
		clearTimeout(this.retry);
		this.retry = setTimeout(() => {
			if (gen !== this.sessionGeneration || this.status === 'off') return;
			this.open();
		}, 1500 * this.tries);
	}

	/** Gives up (the relay cannot be reached, or the room is full). */
	private fail(problem: Problem) {
		this.sessionGeneration += 1;
		this.close();
		this.status = 'off';
		this.problem = problem;
		this.members = [];
		this.invitation = '';
		this.invite = null;
		this.key = undefined;
		this.outSeq = 0;
		this.lastSeqBySender.clear();
	}

	private closePendingSocket() {
		if (!this.closingSocket) return;
		clearTimeout(this.closingSocket.timer);
		const old = this.closingSocket.socket;
		this.closingSocket = undefined;
		if (old.readyState !== WebSocket.CLOSED) {
			try {
				old.close(1000);
			} catch {
				// ignore
			}
		}
	}

	private close(immediate = true) {
		clearInterval(this.beat);
		clearTimeout(this.retry);
		this.receiveChain = Promise.resolve();
		player.sync = null;
		this.closePendingSocket();
		const socket = this.socket;
		this.socket = undefined;
		if (socket) {
			socket.onopen = null;
			socket.onmessage = null;
			socket.onclose = null;
			if (immediate) {
				try {
					socket.close(1000);
				} catch {
					// ignore
				}
			} else {
				// Bounded fallback so an in-flight goodbye can finish without wedging a fast rejoin.
				const timer = setTimeout(() => {
					if (this.closingSocket?.socket === socket) {
						this.closePendingSocket();
					} else {
						try {
							socket.close(1000);
						} catch {
							// ignore
						}
					}
				}, 300);
				this.closingSocket = { socket, timer };
			}
		}
	}

	private send(body: MessageBody): Promise<void> {
		const gen = this.sessionGeneration;
		const socket = this.socket;
		const room = this.invite?.room;
		const key = this.key;
		if (!socket || socket.readyState !== WebSocket.OPEN || !key || !room) return Promise.resolve();
		const task = this.sendChain.then(async () => {
			if (gen !== this.sessionGeneration || this.socket !== socket || socket.readyState !== WebSocket.OPEN || this.status === 'off') {
				return;
			}
			const seq = ++this.outSeq;
			try {
				socket.send(await seal(key, room, { ...body, seq }));
			} catch {
				// the connection dropped on the way: the reconnection takes over
			}
		});
		this.sendChain = task.catch(() => {});
		return task;
	}

	/** The user changed something: the others get it, and this one's clock becomes the reference. */
	private async announce(kind: 'queue' | 'transport' | 'seek') {
		if (this.status !== 'on') return;
		this.leader = true;
		if (kind === 'queue') return this.sendQueue();
		if (kind === 'transport') return this.send({ t: 'transport', from: this.me, playing: player.playing, position: player.elapsed });
		return this.send({ t: 'seek', from: this.me, position: player.elapsed });
	}

	private async sendQueue() {
		if (!player.current) return;
		const { tracks, index } = queueWindow(player.queue, player.index);
		await this.send({ t: 'queue', from: this.me, tracks, index, playing: player.playing, position: player.elapsed });
	}

	private heartbeat() {
		const cur = player.current;
		if (!this.leader || !cur) return;
		void this.send({ t: 'beat', from: this.me, id: cur.id, playing: player.playing, position: player.elapsed });
	}

	private addMember(from: string, name: string) {
		const others = this.members.filter((m) => m.id !== from);
		this.members = [...others, { id: from, name }];
	}

	private acceptSeq(from: string, seq: number): boolean {
		const prev = this.lastSeqBySender.get(from);
		if (prev !== undefined && seq <= prev) return false;
		if (prev === undefined && this.lastSeqBySender.size >= MAX_TRACKED_PEERS) {
			const oldest = this.lastSeqBySender.keys().next().value;
			if (oldest !== undefined) this.lastSeqBySender.delete(oldest);
		}
		this.lastSeqBySender.set(from, seq);
		return true;
	}

	private async receive(data: ArrayBuffer) {
		const gen = this.sessionGeneration;
		const room = this.invite?.room;
		if (!this.key || !room) return;
		const message = await open(this.key, room, data);
		if (gen !== this.sessionGeneration || this.status === 'off') return;
		if (!message || message.from === this.me) return;
		if (!this.acceptSeq(message.from, message.seq)) return;
		switch (message.t) {
			case 'hello':
				this.addMember(message.from, message.name);
				toast.show(t('together.joined', { name: message.name }));
				await this.send({ t: 'here', from: this.me, name: this.name });
				if (gen !== this.sessionGeneration) return;
				// The newcomer starts where the session is.
				if (this.leader) await this.sendQueue();
				break;
			case 'here':
				this.addMember(message.from, message.name);
				break;
			case 'bye': {
				const gone = this.members.find((m) => m.id === message.from);
				this.members = this.members.filter((m) => m.id !== message.from);
				this.lastSeqBySender.delete(message.from);
				if (gone) toast.show(t('together.left', { name: gone.name }));
				break;
			}
			case 'need':
				if (this.leader) await this.sendQueue();
				break;
			case 'queue':
				this.leader = false;
				this.lost = 0;
				player.applyRemoteQueue(message.tracks, message.index, message.playing, message.position);
				break;
			case 'transport':
				this.leader = false;
				player.applyRemoteTransport(message.playing, message.position);
				break;
			case 'seek':
				this.leader = false;
				player.applyRemoteSeek(message.position);
				break;
			case 'beat':
				this.follow(message.id, message.playing, message.position);
				break;
		}
	}

	/** The leader's clock: this one follows it when it drifts, and asks for the queue when it has another track. */
	private follow(id: string, playing: boolean, position: number) {
		if (this.leader) return;
		if (player.current?.id !== id) {
			// Tracks end a moment apart from one machine to the next: only a lasting difference is a real one.
			this.lost += 1;
			if (this.lost >= 2) {
				this.lost = 0;
				void this.send({ t: 'need', from: this.me });
			}
			return;
		}
		this.lost = 0;
		if (playing !== player.playing) player.applyRemoteTransport(playing, position);
		else if (Math.abs(player.elapsed - position) > DRIFT) player.applyRemoteSeek(position);
	}
}

export const together = new Together();
