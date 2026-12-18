/** Await native event-listener acknowledgements before an Android document reload. */
import { listen as nativeListen, once as nativeOnce, type EventCallback, type EventName,
	type Options, type UnlistenFn } from '@tauri-apps/api/event';
import { inTauri, isAndroid } from '#lib/shared/settings.ts';

export { emit, emitTo, TauriEvent } from '@tauri-apps/api/event';
export type { Event, EventTarget, EventCallback, EventName, Options, UnlistenFn } from '@tauri-apps/api/event';

const ANDROID = inTauri && isAndroid;
const DRAIN_DEADLINE_MS = 15_000;
const cleanupError = () => new Error('ui_reload_listener_cleanup');

interface Registration {
	epoch: number;
	active: boolean;
	ready: Promise<void>;
	nativeUnlisten?: UnlistenFn;
	cleanup?: Promise<void>;
}

interface Registry {
	epoch: number;
	stopping: boolean;
	failed: boolean;
	registrations: Set<Registration>;
	drain?: Promise<void>;
}

// Desktop forwards calls directly and never creates a registry or reload hooks.
let registry: Registry | undefined;
function androidRegistry(): Registry {
	return registry ??= { epoch: 0, stopping: false, failed: false, registrations: new Set() };
}

function cleanup(owner: Registry, registration: Registration): Promise<void> {
	registration.active = false;
	if (registration.cleanup) return registration.cleanup;
	// Assign the promise before invoking native code, including reentrant mocks.
	registration.cleanup = registration.ready.then(async () => {
		if (!registration.nativeUnlisten) throw cleanupError();
		// Tauri's declaration says void; its implementation returns an async
		// native unlisten acknowledgement. Promise.resolve retains that wait.
		await Promise.resolve(registration.nativeUnlisten());
		owner.registrations.delete(registration);
	}).catch(() => {
		owner.failed = true;
		throw cleanupError();
	});
	// Existing fire-and-forget unlisten callers remain safe. A later drain still
	// receives this same rejecting promise and must abort the activation.
	void registration.cleanup.catch(() => undefined);
	return registration.cleanup;
}

export function listen<T>(event: EventName, handler: EventCallback<T>, options?: Options): Promise<UnlistenFn> {
	if (!ANDROID) return nativeListen(event, handler, options);
	const owner = androidRegistry();
	if (owner.stopping) return Promise.reject(new Error('ui_reload_listener_stopping'));
	let resolveReady!: () => void;
	let rejectReady!: (error: Error) => void;
	const ready = new Promise<void>((resolve, reject) => { resolveReady = resolve; rejectReady = reject; });
	const registration: Registration = { epoch: owner.epoch, active: true, ready };
	owner.registrations.add(registration);
	const unlisten: UnlistenFn = () => cleanup(owner, registration);
	const publicRegistration = ready.then(async () => {
		if (owner.stopping || !registration.active || registration.epoch !== owner.epoch) {
			await cleanup(owner, registration);
		}
		return unlisten;
	});
	void publicRegistration.catch(() => undefined);
	const fail = () => {
		registration.active = false;
		owner.failed = true;
		owner.registrations.delete(registration);
		rejectReady(new Error('ui_reload_listener_registration'));
	};
	try {
		Promise.resolve(nativeListen<T>(event, value => {
			if (registration.active && !owner.stopping && registration.epoch === owner.epoch) handler(value);
		}, options)).then(nativeUnlisten => {
			if (typeof nativeUnlisten !== 'function') { fail(); return; }
			registration.nativeUnlisten = nativeUnlisten;
			resolveReady();
		}, fail);
	} catch { fail(); }
	return publicRegistration;
}

/** The once API also participates in the Android registry, including early events. */
export function once<T>(event: EventName, handler: EventCallback<T>, options?: Options): Promise<UnlistenFn> {
	if (!ANDROID) return nativeOnce(event, handler, options);
	let unlisten: UnlistenFn | undefined;
	let fired = false;
	const registration = listen<T>(event, value => {
		if (fired) return;
		fired = true;
		try { handler(value); } finally { unlisten?.(); }
	}, options);
	return registration.then(stop => {
		unlisten = stop;
		if (fired) stop();
		return stop;
	});
}

/** Terminal for this document. On failure, keep the old document and require relaunch. */
export function drainAndroidEventListeners(): Promise<void> {
	if (!ANDROID) return Promise.resolve();
	const owner = androidRegistry();
	if (owner.drain) return owner.drain;
	owner.stopping = true;
	owner.epoch++;
	const pending = [...owner.registrations].map(registration => cleanup(owner, registration));
	const drained = Promise.allSettled(pending).then(results => {
		if (owner.failed || results.some(result => result.status === 'rejected') || owner.registrations.size > 0) {
			throw cleanupError();
		}
	});
	owner.drain = new Promise<void>((resolve, reject) => {
		// A timeout rejects closed: cleanup continues, callbacks remain inert,
		// registrations remain tracked, and activation is never authorized.
		const deadline = setTimeout(() => reject(new Error('ui_reload_listener_timeout')), DRAIN_DEADLINE_MS);
		drained.then(() => { clearTimeout(deadline); resolve(); }, () => { clearTimeout(deadline); reject(cleanupError()); });
	});
	return owner.drain;
}
