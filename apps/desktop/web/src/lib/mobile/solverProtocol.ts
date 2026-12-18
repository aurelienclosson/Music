// Only challenge data crosses the Worker boundary; never native handles, cookies or URLs.
export const SOLVER_LIMITS = {
	bundle: 2_000_000, playerCode: 8_000_000, challenges: 16,
	challengeLength: 16_384, resultLength: 32_768, pending: 32, timeoutMs: 8_000, loadTimeoutMs: 11_000
} as const;

export type SolverJob =
	| { op: 'load'; player: string; code: string }
	| { op: 'solve'; player: string; sig: string[]; n: string[] };
export type SolverResult =
	| { ok: true; sig?: Record<string, string>; n?: Record<string, string> }
	| { ok: false; error: string };

const ERRORS = new Set([
	'unknown player', 'no sig function', 'no n function', 'solver initialization failed',
	'player script not understood', 'challenge failed', 'invalid solver request', 'invalid solver result'
]);
function record(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && !Array.isArray(value);
}
function challenges(value: unknown): string[] | null {
	if (value === undefined) return [];
	if (!Array.isArray(value) || value.length > SOLVER_LIMITS.challenges ||
		!value.every((item) => typeof item === 'string' && item.length <= SOLVER_LIMITS.challengeLength)) return null;
	return [...value];
}
export function normalizeSolverJob(value: unknown): SolverJob | null {
	if (!record(value) || typeof value.player !== 'string' || !/^[\w.-]{1,128}$/.test(value.player)) return null;
	if (value.op === 'load' && typeof value.code === 'string' && value.code.length > 0 && value.code.length <= SOLVER_LIMITS.playerCode) {
		return { op: 'load', player: value.player, code: value.code };
	}
	if (value.op === 'solve') {
		const sig = challenges(value.sig), n = challenges(value.n);
		if (sig && n) return { op: 'solve', player: value.player, sig, n };
	}
	return null;
}
function resultMap(value: unknown, inputs: string[]): Record<string, string> | null {
	if (!record(value)) return null;
	const keys = new Set(inputs);
	if (Object.keys(value).length !== keys.size) return null;
	const result: Record<string, string> = Object.create(null);
	for (const key of keys) {
		if (!Object.hasOwn(value, key) || typeof value[key] !== 'string' || value[key].length > SOLVER_LIMITS.resultLength) return null;
		result[key] = value[key];
	}
	return result;
}
/** A compromised player may forge Worker messages. Accept only expected string maps. */
export function normalizeSolverResult(value: unknown, job: SolverJob): SolverResult | null {
	if (!record(value)) return null;
	if (value.ok === false) return { ok: false, error: typeof value.error === 'string' && ERRORS.has(value.error) ? value.error : 'challenge failed' };
	if (value.ok !== true) return null;
	if (job.op === 'load') return { ok: true };
	const sig = resultMap(value.sig, job.sig), n = resultMap(value.n, job.n);
	return sig && n ? { ok: true, sig, n } : null;
}
