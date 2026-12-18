import { normalizeSolverJob, normalizeSolverResult, SOLVER_LIMITS, type SolverJob, type SolverResult } from './solverProtocol.ts';

type SolverWorker = Pick<Worker, 'postMessage' | 'terminate' | 'onmessage' | 'onerror' | 'onmessageerror'>;
interface JobWaiter {
	resolve: (result: SolverResult) => void;
	reject: (error: Error) => void;
}
interface QueuedJob {
	id: number;
	job: SolverJob;
	waiters: JobWaiter[];
	enqueuedAt: number;
	startedAt: number | null;
	timeoutMs: number;
	timer: ReturnType<typeof setTimeout> | null;
}

/** A timeout kills the disposable runtime and its active job, never the audio engine. */
export class MobileSolverWorker {
	private worker: SolverWorker | null = null;
	private bundle: Promise<string> | null = null;
	private active: QueuedJob | null = null;
	private queue: QueuedJob[] = [];
	private loadedPlayers = new Map<string, string>();
	private nextId = 0;
	private generation = 0;
	private disposed = false;
	private readonly loadTimeoutMs: number;

	constructor(
		private readonly loadBundle: () => Promise<string>,
		private readonly createWorker: () => SolverWorker = () => new Worker(new URL('./solver.worker.ts', import.meta.url), { type: 'module', name: 'music-challenge-solver' }),
		private readonly timeoutMs: number = SOLVER_LIMITS.timeoutMs
	) {
		this.loadTimeoutMs = timeoutMs === SOLVER_LIMITS.timeoutMs ? SOLVER_LIMITS.loadTimeoutMs : timeoutMs;
	}

	private pendingWaiterCount(): number {
		let count = this.active ? this.active.waiters.length : 0;
		for (const entry of this.queue) count += entry.waiters.length;
		return count;
	}

	/**
	 * Wall-clock sweep recovers from paused Android WebView timers (`WebView.onPause()`):
	 * Rust IPC can still deliver solver requests while `setTimeout` is suspended, so
	 * checking `Date.now()` guarantees a frozen worker cannot pin capacity indefinitely.
	 */
	sweepExpired(now = Date.now()): void {
		if (this.active) {
			const activeRef = this.active.startedAt ?? this.active.enqueuedAt;
			if (now - activeRef >= this.active.timeoutMs) {
				this.reset('solver timed out');
				return;
			}
		}
		if (this.queue.length === 0) return;
		const remaining: QueuedJob[] = [];
		const expired: QueuedJob[] = [];
		for (const entry of this.queue) {
			if (now - entry.enqueuedAt >= entry.timeoutMs) expired.push(entry);
			else remaining.push(entry);
		}
		if (expired.length === 0) return;
		this.queue = remaining;
		for (const entry of expired) {
			if (entry.timer !== null) {
				clearTimeout(entry.timer);
				entry.timer = null;
			}
			for (const waiter of entry.waiters) waiter.reject(new Error('solver timed out'));
		}
	}

	run(input: unknown): Promise<SolverResult> {
		const job = normalizeSolverJob(input);
		if (!job) return Promise.reject(new Error('invalid solver request'));
		if (this.disposed) return Promise.reject(new Error('solver disposed'));
		this.sweepExpired();

		// Already compiled inside the live worker: avoid re-parsing a multi-MB player script.
		if (job.op === 'load' && this.worker && this.loadedPlayers.get(job.player) === job.code) {
			this.loadedPlayers.delete(job.player);
			this.loadedPlayers.set(job.player, job.code);
			return Promise.resolve({ ok: true });
		}

		if (this.pendingWaiterCount() >= SOLVER_LIMITS.pending) {
			return Promise.reject(new Error('solver busy'));
		}

		// Coalesce concurrent identical player-script loads instead of parsing base.js N times.
		if (job.op === 'load') {
			const matching = (this.active?.job.op === 'load' && this.active.job.player === job.player && this.active.job.code === job.code)
				? this.active
				: this.queue.find((entry) => entry.job.op === 'load' && entry.job.player === job.player && entry.job.code === job.code);
			if (matching) {
				return new Promise((resolve, reject) => {
					matching.waiters.push({ resolve, reject });
				});
			}
		}

		const id = ++this.nextId;
		const jobTimeout = job.op === 'load' ? this.loadTimeoutMs : this.timeoutMs;
		return new Promise((resolve, reject) => {
			const entry: QueuedJob = {
				id,
				job,
				waiters: [{ resolve, reject }],
				enqueuedAt: Date.now(),
				startedAt: null,
				timeoutMs: jobTimeout,
				timer: null
			};
			if (job.op === 'load') {
				// Place player compilation ahead of queued solves so pending challenges succeed immediately.
				const insertAt = this.queue.findIndex((queued) => queued.job.op !== 'load');
				if (insertAt === -1) this.queue.push(entry);
				else this.queue.splice(insertAt, 0, entry);
			} else {
				this.queue.push(entry);
			}
			entry.timer = setTimeout(() => this.expireQueued(entry), entry.timeoutMs);
			this.pump();
		});
	}

	private expireQueued(entry: QueuedJob): void {
		const index = this.queue.indexOf(entry);
		if (index === -1) return;
		this.queue.splice(index, 1);
		entry.timer = null;
		for (const waiter of entry.waiters) waiter.reject(new Error('solver timed out'));
	}

	private pump(): void {
		if (this.disposed || this.active || this.queue.length === 0) return;
		const entry = this.queue.shift()!;
		if (entry.timer !== null) {
			clearTimeout(entry.timer);
			entry.timer = null;
		}
		this.active = entry;
		const generation = this.generation;
		entry.timer = setTimeout(() => {
			if (this.active === entry && this.generation === generation) {
				this.reset('solver timed out');
			}
		}, entry.timeoutMs);
		void this.getWorker().then((worker) => {
			if (this.active !== entry || this.generation !== generation) return;
			entry.startedAt = Date.now();
			worker.postMessage({ type: 'job', id: entry.id, job: entry.job });
		}).catch(() => {
			if (this.active === entry && this.generation === generation) {
				this.reset('solver initialization failed');
			}
		});
	}

	private async getWorker(): Promise<SolverWorker> {
		if (this.worker) return this.worker;
		const generation = this.generation;
		if (!this.bundle) {
			const loading = Promise.resolve().then(() => this.loadBundle()).then((bundle) => {
				if (typeof bundle !== 'string' || !bundle || bundle.length > SOLVER_LIMITS.bundle) throw new Error('invalid solver bundle');
				return bundle;
			});
			this.bundle = loading;
			void loading.catch(() => { if (this.bundle === loading) this.bundle = null; });
		}
		const bundle = await this.bundle;
		if (this.disposed || generation !== this.generation) throw new Error('solver interrupted');
		if (this.worker) return this.worker;
		const worker = this.createWorker();
		this.worker = worker;
		worker.onmessage = ({ data }: MessageEvent<unknown>) => {
			if (this.worker !== worker || generation !== this.generation) return;
			if (!data || typeof data !== 'object') { this.reset('invalid solver response'); return; }
			const message = data as { type?: unknown; id?: unknown; ok?: unknown; result?: unknown };
			if (message.type === 'init') {
				if (message.ok !== true) this.reset('solver initialization failed');
				return;
			}
			if (message.type !== 'result' || !Number.isSafeInteger(message.id)) { this.reset('invalid solver response'); return; }
			const active = this.active;
			if (!active || active.id !== message.id) return;
			const result = normalizeSolverResult(message.result, active.job);
			if (!result) { this.reset('invalid solver response'); return; }
			if (active.timer !== null) {
				clearTimeout(active.timer);
				active.timer = null;
			}
			this.active = null;
			if (active.job.op === 'load' && result.ok) {
				this.loadedPlayers.delete(active.job.player);
				this.loadedPlayers.set(active.job.player, active.job.code);
				while (this.loadedPlayers.size > 2) this.loadedPlayers.delete(this.loadedPlayers.keys().next().value!);
			} else if (active.job.op === 'solve' && !result.ok && result.error === 'unknown player') {
				this.loadedPlayers.delete(active.job.player);
			}
			for (const waiter of active.waiters) waiter.resolve(result);
			this.pump();
		};
		worker.onerror = (event) => { event.preventDefault(); if (this.worker === worker) this.reset('solver worker failed'); };
		worker.onmessageerror = () => { if (this.worker === worker) this.reset('invalid solver response'); };
		worker.postMessage({ type: 'init', bundle });
		return worker;
	}

	reset(reason = 'solver interrupted'): void {
		this.generation++;
		this.bundle = null;
		this.loadedPlayers.clear();
		const worker = this.worker;
		this.worker = null;
		if (worker) {
			worker.onmessage = worker.onerror = worker.onmessageerror = null;
			worker.terminate();
		}
		const toReject: QueuedJob[] = [];
		if (this.active) {
			toReject.push(this.active);
			this.active = null;
		}
		if (this.queue.length > 0) {
			toReject.push(...this.queue.splice(0));
		}
		for (const entry of toReject) {
			if (entry.timer !== null) {
				clearTimeout(entry.timer);
				entry.timer = null;
			}
			for (const waiter of entry.waiters) waiter.reject(new Error(reason));
		}
	}

	dispose(): void {
		this.disposed = true;
		this.reset('solver disposed');
	}
}
