import { normalizeSolverJob, normalizeSolverResult, SOLVER_LIMITS, type SolverJob, type SolverResult } from './solverProtocol.ts';

// Never execute the remote player in the app's privileged realm, including as a fallback.
if (typeof window !== 'undefined' || typeof document !== 'undefined' || '__SEAOW_ANDROID__' in globalThis || '__TAURI_INTERNALS__' in globalThis) {
	throw new Error('solver requires an isolated worker');
}

// Defense-in-depth sandbox: strip network, storage, and cross-context APIs before executing remote player code.
for (const api of [
	'fetch',
	'WebSocket',
	'XMLHttpRequest',
	'importScripts',
	'indexedDB',
	'caches',
	'BroadcastChannel',
	'EventSource',
	'FileReaderSync',
	'SharedWorker'
]) {
	try {
		Object.defineProperty(globalThis, api, { value: undefined, writable: false, configurable: false });
	} catch {
		// Some runtimes already mark globals non-configurable
	}
}

const scope = self as unknown as {
	postMessage: (message: unknown) => void;
	onmessage: ((event: MessageEvent<unknown>) => void) | null;
};
const respond = scope.postMessage.bind(scope);
interface SolverFunctions { n: ((value: string) => unknown) | null; sig: ((value: string) => unknown) | null }
let solver: ((input: unknown) => unknown) | null = null;
const players = new Map<string, SolverFunctions>();

function execute(job: SolverJob): SolverResult {
	if (!solver) return { ok: false, error: 'solver initialization failed' };
	if (job.op === 'load') {
		try {
			const out = solver({ type: 'player', player: job.code, requests: [], output_preprocessed: true }) as {
				preprocessed_player?: string; functions?: SolverFunctions;
			};
			let functions = out?.functions ?? { n: null, sig: null };
			if (!functions.n && !functions.sig) {
				if (!out?.preprocessed_player) return { ok: false, error: 'player script not understood' };
				functions = { n: null, sig: null };
				new Function('_result', out.preprocessed_player).call({ location: { hostname: 'www.youtube.com', href: 'https://www.youtube.com/watch?v=yt-dlp-wins' } }, functions);
			}
			if (typeof functions.n !== 'function' && typeof functions.sig !== 'function') return { ok: false, error: 'player script not understood' };
			players.delete(job.player);
			players.set(job.player, functions);
			while (players.size > 2) players.delete(players.keys().next().value!);
			return { ok: true };
		} catch { return { ok: false, error: 'player script not understood' }; }
	}
	const functions = players.get(job.player);
	if (!functions) return { ok: false, error: 'unknown player' };
	try {
		const result: Record<'sig' | 'n', Record<string, string>> = { sig: Object.create(null), n: Object.create(null) };
		for (const kind of ['sig', 'n'] as const) {
			const fn = functions[kind];
			if (job[kind].length && typeof fn !== 'function') return { ok: false, error: `no ${kind} function` };
			for (const challenge of job[kind]) {
				const value = fn!(challenge);
				if (typeof value !== 'string' || value.length > SOLVER_LIMITS.resultLength) return { ok: false, error: 'invalid solver result' };
				result[kind][challenge] = value;
			}
		}
		return { ok: true, ...result };
	} catch { return { ok: false, error: 'challenge failed' }; }
}

scope.onmessage = ({ data }) => {
	if (!data || typeof data !== 'object') return;
	const message = data as { type?: unknown; bundle?: unknown; id?: unknown; job?: unknown };
	if (message.type === 'init') {
		if (solver || typeof message.bundle !== 'string' || !message.bundle || message.bundle.length > SOLVER_LIMITS.bundle) {
			respond({ type: 'init', ok: false });
			return;
		}
		try {
			const candidate: unknown = new Function(`${message.bundle}\nreturn typeof jsc !== 'undefined' ? jsc : globalThis.jsc;`)();
			if (typeof candidate !== 'function') throw new Error('invalid solver');
			solver = candidate as (input: unknown) => unknown;
			respond({ type: 'init', ok: true });
		} catch { respond({ type: 'init', ok: false }); }
		return;
	}
	if (message.type !== 'job' || !Number.isSafeInteger(message.id)) return;
	const job = normalizeSolverJob(message.job);
	const result = job ? normalizeSolverResult(execute(job), job) : null;
	respond({ type: 'result', id: message.id, result: result ?? { ok: false, error: 'invalid solver request' } });
};
