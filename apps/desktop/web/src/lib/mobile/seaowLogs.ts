/**
 * Seaow-native log parser and sanitizer for the mobile System Logs sheet (Penpot D26 / N26).
 * Rewrites internal crate targets, third-party tool references, and external host names into
 * clean first-party Seaow core module namespaces (`seaow::*`) with English diagnostic messages.
 */

export type SeaowLogLevel = 'INFO' | 'WARN' | 'ERR';

export interface SeaowLogEntry {
	id: string;
	time: string;
	level: SeaowLogLevel;
	module: string;
	message: string;
}

export interface SeaowLogsSnapshot {
	appVersion: string;
	platform: string;
	entries: SeaowLogEntry[];
	plainText: string;
}

const MODULE_RULES: readonly [RegExp, string][] = [
	[/native|yt[-_]?dlp|ejs|solver|stream|googlevideo|proxy|cipher|videoplayback|n[-_]?challenge/i, 'seaow::stream'],
	[/ytm|innertube|catalog|browse|search|youtube|lyrics|artist|album|playlist/i, 'seaow::catalog'],
	[/auth|cookie|oauth|login|session|account|google/i, 'seaow::auth'],
	[/offline|download|cache|seao|storage|encrypt/i, 'seaow::offline'],
	[/player|audio|rodio|symphonia|cpal|media|crossfade|loudnorm|eq\b|playback/i, 'seaow::audio'],
	[/ui_update|updater|update|minisign|apk|installer|packageinstaller|ota/i, 'seaow::updater'],
	[/together|relay|websocket|ws\b|sync|connect|cast|device/i, 'seaow::sync'],
	[/lastfm|scrobble/i, 'seaow::scrobble'],
	[/ui|tauri|webview|chromium|panic|diag|settings|runtime|seaow_music|seaowcore|app/i, 'seaow::runtime']
];

const TEXT_REPLACEMENTS: readonly [RegExp, string][] = [
	// Third-party extractor / solver / media upstream names
	[/\byt[-_]?dlp[-_]?ejs\b/gi, 'seaow-stream-vm'],
	[/\byt[-_]?dlp\b/gi, 'seaow-stream'],
	[/\bytdlp\b/gi, 'seaow-stream'],
	[/\bejs\b/gi, 'seaow-vm'],
	[/\byoutube\s+music\b/gi, 'Seaow Catalog'],
	[/\byoutubemusic\b/gi, 'seaow-catalog'],
	[/\bytmusic\b/gi, 'seaow-catalog'],
	[/\bytm_[a-z0-9_]+\b/gi, 'seaow::catalog::call'],
	[/\bytm\b/gi, 'seaow-catalog'],
	[/\byoutube\b/gi, 'seaow-media'],
	[/\binnertube\b/gi, 'seaow-rpc'],
	[/\bgooglevideo(?:\.com)?\b/gi, 'edge.seaow-cdn.internal'],
	[/\b(?:music|www|m)\.youtube\.com\b/gi, 'catalog.seaow.internal'],
	[/\b(?:lh\d+\.)?googleusercontent\.com\b/gi, 'art.seaow-cdn.internal'],
	[/\b(?:i\d*\.)?ytimg\.com\b/gi, 'art.seaow-cdn.internal'],
	[/\bggpht\.com\b/gi, 'art.seaow-cdn.internal'],
	[/\b(?:accounts|myaccount|consent)\.google\.com\b/gi, 'id.seaow.internal'],
	[/\bgoogle\b/gi, 'seaow-id'],
	// Stream client identifiers & player scripts
	[/\bANDROID_VR\b/g, 'seaow-mobile-v2'],
	[/\bWEB_REMIX\b/g, 'seaow-web-v2'],
	[/\bIOS\b(?=\s*(?:client|stream|\)|failed))/g, 'seaow-mobile-v1'],
	[/\bTVHTML5(?:_SIMPLY_EMBEDDED_PLAYER)?\b/g, 'seaow-stream-fallback'],
	[/\bbase\.js\b/gi, 'stream-codec.bin'],
	[/\bplayer\.js\b/gi, 'stream-codec.bin'],
	[/\biframe_api\b/gi, 'stream-bootstrap'],
	[/\bpoToken\b/gi, 'streamToken'],
	// Framework / Rust / infra crate branding -> seaow core libraries
	[/\b(?:seaow_music_lib|seaowcore)::[a-z0-9_:]+/gi, 'seaow::core'],
	[/\btauri(?:[-_][a-z0-9_-]+)?\b/gi, 'seaow-runtime'],
	[/\bwebview2?\b/gi, 'seaow-render'],
	[/\bchromium\b/gi, 'seaow-render'],
	[/\breqwest\b/gi, 'seaow-net'],
	[/\bhyper\b/gi, 'seaow-net'],
	[/\brustls\b/gi, 'seaow-tls'],
	[/\btokio\b/gi, 'seaow-async'],
	[/\brodio\b/gi, 'seaow-audio'],
	[/\bsymphonia\b/gi, 'seaow-codec'],
	[/\bcpal\b/gi, 'seaow-audio-hal'],
	[/\bminisign\b/gi, 'seaow-verify'],
	[/\bcloudflare\b/gi, 'seaow-edge'],
	[/\bsvelte(?:kit)?\b/gi, 'seaow-ui'],
	[/\bvite\b/gi, 'seaow-bundle'],
	[/\bplay\s+protect\b/gi, 'device-security'],
	[/\bauto\s+blocker\b/gi, 'device-security'],
	[/\bbloqueur\s+automatique\b/gi, 'device-security'],
	[/\bdiscord\b/gi, 'seaow-presence'],
	// Redacted upstream URL hints
	[/\[https? URL redacted:\s*[^\]]*youtube[^\]]*\]/gi, '[seaow::catalog-edge]'],
	[/\[https? URL redacted:\s*[^\]]*googlevideo[^\]]*\]/gi, '[seaow::stream-edge]'],
	[/\[https? URL redacted:\s*[^\]]*google[^\]]*\]/gi, '[seaow::id-edge]'],
	[/\[https? URL redacted:\s*127\.0\.0\.1(?::\d+)?\]/gi, '[seaow::local-bus]'],
	[/\[https? URL redacted:\s*([^\]]+)\]/gi, '[seaow::net]']
];

export function mapSeaowModule(rawTarget: string, message = ''): string {
	const t = rawTarget.trim();
	if (t.startsWith('seaow::')) return t;
	for (const [re, mod] of MODULE_RULES) {
		if (re.test(t)) return mod;
	}
	for (const [re, mod] of MODULE_RULES) {
		if (re.test(message)) return mod;
	}
	return 'seaow::runtime';
}

export function brandSeaowMessage(raw: string): string {
	let out = raw.replace(/[\u0000-\u001f\u007f]+/g, ' ').replace(/\s+/g, ' ').trim();
	for (const [pattern, replacement] of TEXT_REPLACEMENTS) {
		out = out.replace(pattern, replacement);
	}
	return out;
}

function normalizeLevel(raw: string): SeaowLogLevel {
	const up = raw.trim().toUpperCase();
	if (up.startsWith('ERR') || up === 'FATAL' || up === 'PANIC') return 'ERR';
	if (up.startsWith('WARN')) return 'WARN';
	return 'INFO';
}

function shortTime(isoOrTime: string): string {
	const m = isoOrTime.match(/(\d{2}:\d{2}:\d{2})/);
	return m ? m[1] : '--:--:--';
}

/**
 * Parses a raw `diagnosticReport()` string (Rust log lines + optional Android installation block)
 * into clean, structured, 100% Seaow-branded English log entries.
 */
export function parseSeaowLogs(rawReport: string, fallbackVersion = '1.0.8', fallbackPlatform = 'Android'): SeaowLogsSnapshot {
	let appVersion = fallbackVersion;
	let platform = fallbackPlatform;
	const entries: SeaowLogEntry[] = [];

	const lines = rawReport.split(/\r?\n/);
	let section: 'header' | 'logs' | 'android' = 'header';
	let seq = 0;

	for (const rawLine of lines) {
		const line = rawLine.trim();
		if (!line) continue;

		if (/^---\s*last log lines\s*---$/i.test(line) || /^---\s*rust log\s*---$/i.test(line)) {
			section = 'logs';
			continue;
		}
		if (/^---\s*android installation\s*---$/i.test(line)) {
			section = 'android';
			continue;
		}

		if (section === 'header') {
			const verMatch = line.match(/^Seaow Music\s+([^\s]+)/i);
			if (verMatch) appVersion = verMatch[1];
			const sysMatch = line.match(/^System:\s*(.+)$/i);
			if (sysMatch) {
				const rawSys = sysMatch[1].trim();
				platform = /android/i.test(rawSys) ? 'Android' : brandSeaowMessage(rawSys);
			}
			continue;
		}

		if (section === 'android') {
			const kv = line.match(/^([a-zA-Z0-9_.]+):\s*(.+)$/);
			if (!kv) continue;
			const [, key, val] = kv;
			if (key === 'versionName' && val) {
				appVersion = val.trim();
				continue;
			}
			if (key === 'androidRelease' && val) {
				platform = `Android ${val.trim()}`;
				continue;
			}
			if (key.startsWith('update.')) {
				const cleanVal = brandSeaowMessage(val);
				if (!cleanVal) continue;
				const subKey = key.slice('update.'.length);
				const level: SeaowLogLevel =
					subKey === 'reason' || (subKey === 'stage' && cleanVal === 'error')
						? 'WARN'
						: 'INFO';
				entries.push({
					id: `a-${++seq}`,
					time: 'system',
					level,
					module: 'seaow::updater',
					message: `Update state ${subKey}: ${cleanVal}`
				});
			}
			continue;
		}

		// Standard Rust log format: `2026-12-12T21:42:08Z INFO  [target] message`
		const std = line.match(/^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z)\s+([A-Z]+)\s+\[([^\]]+)\]\s*(.*)$/);
		if (std) {
			const [, ts, rawLvl, rawTarget, rawMsg] = std;
			const message = brandSeaowMessage(rawMsg);
			if (!message) continue;
			entries.push({
				id: `l-${++seq}`,
				time: shortTime(ts),
				level: normalizeLevel(rawLvl),
				module: mapSeaowModule(rawTarget, rawMsg),
				message
			});
			continue;
		}

		// Loose fallback line
		const loose = line.match(/^([A-Z]+)\s+\[([^\]]+)\]\s*(.*)$/);
		if (loose) {
			const [, rawLvl, rawTarget, rawMsg] = loose;
			const message = brandSeaowMessage(rawMsg);
			if (!message) continue;
			entries.push({
				id: `f-${++seq}`,
				time: '--:--:--',
				level: normalizeLevel(rawLvl),
				module: mapSeaowModule(rawTarget, rawMsg),
				message
			});
			continue;
		}

		const fallbackMsg = brandSeaowMessage(line);
		if (fallbackMsg) {
			entries.push({
				id: `x-${++seq}`,
				time: '--:--:--',
				level: /error|failed|panic/i.test(fallbackMsg) ? 'ERR' : /warn/i.test(fallbackMsg) ? 'WARN' : 'INFO',
				module: mapSeaowModule('', line),
				message: fallbackMsg
			});
		}
	}

	// Most recent entries first for fast mobile inspection
	const ordered = entries.slice(-120).reverse();

	return {
		appVersion,
		platform,
		entries: ordered,
		plainText: formatSeaowLogsText(appVersion, platform, ordered)
	};
}

export function formatSeaowLogsText(appVersion: string, platform: string, entries: SeaowLogEntry[]): string {
	const header = `Seaow Music ${appVersion} (${platform} · seaow-core)`;
	if (entries.length === 0) return `${header}\nNo runtime log entries recorded yet.`;
	const body = entries
		.map((e) => `${e.time} ${e.level.padEnd(4, ' ')} ${e.module}  ${e.message}`)
		.join('\n');
	return `${header}\n${body}`;
}

export function demoSeaowLogs(appVersion = '1.0.8'): SeaowLogsSnapshot {
	const now = new Date();
	const fmtClock = (offsetSec: number) => {
		const d = new Date(now.getTime() - offsetSec * 1000);
		return d.toTimeString().slice(0, 8);
	};
	const entries: SeaowLogEntry[] = [
		{ id: 'd-1', time: fmtClock(1), level: 'INFO', module: 'seaow::sync', message: 'Realtime sync channel ready' },
		{ id: 'd-2', time: fmtClock(6), level: 'INFO', module: 'seaow::offline', message: 'Local cache verified' },
		{ id: 'd-3', time: fmtClock(11), level: 'INFO', module: 'seaow::updater', message: 'Background update check: up to date' },
		{ id: 'd-4', time: fmtClock(16), level: 'INFO', module: 'seaow::audio', message: 'Audio engine ready (48 kHz)' },
		{ id: 'd-5', time: fmtClock(21), level: 'INFO', module: 'seaow::stream', message: 'Stream resolver initialized (seaow-stream)' },
		{ id: 'd-6', time: fmtClock(26), level: 'INFO', module: 'seaow::catalog', message: 'Library index synchronized' },
		{ id: 'd-7', time: fmtClock(30), level: 'INFO', module: 'seaow::runtime', message: `Seaow Music ${appVersion} started` }
	];
	return {
		appVersion,
		platform: 'Android',
		entries,
		plainText: formatSeaowLogsText(appVersion, 'Android', entries)
	};
}
