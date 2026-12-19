<script lang="ts" module>
	import type { Lyrics } from '#lib/shared/api.ts';

	// Lyrics do not change for a given track: ask the service once per session (bounded LRU).
	const LYRICS_CACHE_MAX = 50;
	const cache = new Map<string, Lyrics>();

	export function clearLyricsCache() {
		cache.clear();
	}

	function rememberLyrics(id: string, value: Lyrics) {
		cache.delete(id);
		cache.set(id, value);
		while (cache.size > LYRICS_CACHE_MAX) {
			const oldest = cache.keys().next().value;
			if (oldest === undefined) break;
			cache.delete(oldest);
		}
	}

	/** A line turns active slightly before its timestamp, so the eye is never behind the voice. */
	const LEAD_MS = 120;
	/** After the user scrolls by hand, the view stops following the song for a moment. */
	const MANUAL_SCROLL_PAUSE_MS = 3500;

	interface KaraokeWord {
		text: string;
		startMs: number;
		endMs: number;
	}

	interface ParsedLine {
		text: string;
		startMs: number;
		endMs: number;
		words: KaraokeWord[];
		instrumental: boolean;
	}

	function buildParsedLines(lines: Lyrics['lines']): ParsedLine[] {
		return lines.map((line, i) => {
			const rawText = (line.text ?? '').trim();
			const instrumental = !rawText || rawText === '♪' || rawText === '♫' || rawText === '...';
			const startMs = line.startMs ?? 0;
			const nextStart = lines[i + 1]?.startMs;
			const fallbackSpan = Math.max(1500, Math.min(6500, rawText.length * 82));
			const naturalEnd =
				line.endMs && line.endMs > startMs
					? line.endMs
					: nextStart && nextStart > startMs
						? Math.min(nextStart - 80, startMs + Math.max(fallbackSpan, (nextStart - startMs) * 0.88))
						: startMs + fallbackSpan;
			const endMs = Math.max(startMs + 320, naturalEnd);
			const totalMs = endMs - startMs;

			const tokens = (instrumental ? ['♪'] : rawText.split(/\s+/)).filter(Boolean);
			const weights = tokens.map((w) => {
				const base = Math.max(1, [...w].length);
				const pauseBonus = /[.,!?;:—…]$/.test(w) ? 2.0 : 0.45;
				return base + pauseBonus;
			});
			const totalWeight = weights.reduce((a, b) => a + b, 0) || 1;

			let cursor = startMs;
			const words: KaraokeWord[] = tokens.map((w, idx) => {
				const share = (weights[idx] / totalWeight) * totalMs;
				const wStart = cursor;
				const wEnd = idx === tokens.length - 1 ? endMs : cursor + share;
				cursor = wEnd;
				return {
					text: w,
					startMs: wStart,
					endMs: Math.max(wStart + 60, wEnd)
				};
			});

			return {
				text: rawText,
				startMs,
				endMs,
				words,
				instrumental
			};
		});
	}

	/**
	 * Binary search for the active lyric line index.
	 * Returns the index of the latest line whose startMs <= nowMs, or -1 if none.
	 * O(log N) comparisons instead of O(N) linear search on high-frequency ticks.
	 */
	function findActiveLineIndex(lines: Lyrics['lines'], nowMs: number): number {
		const len = lines.length;
		if (len === 0) return -1;
		if (nowMs < (lines[0].startMs ?? 0)) return -1;
		if (nowMs >= (lines[len - 1].startMs ?? 0)) return len - 1;

		let low = 0;
		let high = len - 1;
		let result = -1;

		while (low <= high) {
			const mid = (low + high) >> 1;
			const startMs = lines[mid].startMs ?? 0;
			if (startMs <= nowMs) {
				result = mid;
				low = mid + 1;
			} else {
				high = mid - 1;
			}
		}
		return result;
	}
</script>

<script lang="ts">
	import { onDestroy } from 'svelte';
	import { api, isAbort } from '#lib/shared/api.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { player } from '#lib/shared/player.svelte.ts';
	import { isAndroid } from '#lib/shared/settings.ts';

	let { large = false, mobile = false }: { large?: boolean; mobile?: boolean } = $props();

	const id = $derived(player.current?.id);
	let data = $state<Lyrics | null>(null);
	let dataFor: string | null = null;
	let loading = $state(false);
	let failed = $state(false);
	let retry = $state(0);

	let box = $state<HTMLDivElement>();
	let lineEls = $state<(HTMLElement | null)[]>([]);

	let isUserScrolling = $state(false);
	let isProgrammaticScroll = false;
	let hasScrolledInitially = false;
	let lastActive = -1;

	let resumeTimer: ReturnType<typeof setTimeout> | undefined;
	let programmaticScrollTimer: ReturnType<typeof setTimeout> | undefined;
	let scrollRaf: number | undefined;

	let lastAuthEpoch = -1;
	$effect(() => {
		const ep = auth.epoch;
		if (lastAuthEpoch !== -1 && ep !== lastAuthEpoch) {
			clearLyricsCache();
		}
		lastAuthEpoch = ep;
	});

	$effect(() => {
		const cur = id;
		retry;
		failed = false;
		hasScrolledInitially = false;
		lastActive = -1;
		isUserScrolling = false;
		clearTimeout(resumeTimer);
		if (isAndroid) {
			clearTimeout(programmaticScrollTimer);
			if (scrollRaf !== undefined) cancelAnimationFrame(scrollRaf);
			isProgrammaticScroll = false;
		}
		lineEls = [];

		if (!cur) {
			data = null;
			dataFor = null;
			loading = false;
			return;
		}
		const hit = cache.get(cur);
		if (hit) {
			// Refresh LRU position
			cache.delete(cur);
			cache.set(cur, hit);
			data = hit;
			dataFor = cur;
			loading = false;
			return;
		}
		if (dataFor !== cur) {
			data = null;
			dataFor = cur;
		}
		loading = true;
		const ctl = new AbortController();
		void loadLyrics(cur, ctl);
		return () => ctl.abort();
	});

	async function loadLyrics(trackId: string, ctl: AbortController) {
		try {
			const lyrics = await api.lyrics(trackId, ctl.signal);
			if (ctl.signal.aborted || trackId !== id) return;
			rememberLyrics(trackId, lyrics);
			data = lyrics;
			dataFor = trackId;
			failed = false;
			loading = false;
		} catch (error) {
			if (isAbort(error) || ctl.signal.aborted || trackId !== id) return;
			// Distinguish a temporary failure from a track that has no lyrics.
			failed = true;
			loading = false;
		}
	}

	function retryLyrics() {
		if (!id || loading) return;
		cache.delete(id);
		api.invalidate(`lyrics:${id}`);
		retry += 1;
	}

	function resumeFollowing() {
		clearTimeout(resumeTimer);
		isUserScrolling = false;
		scrollToActive(true);
	}

	const timed = $derived(Boolean(data?.synced && data.lines.length > 0 && data.lines.some((l) => l.startMs != null)));
	const parsedLines = $derived(data && timed ? buildParsedLines(data.lines) : []);

	// High-frequency (60/120fps) interpolated clock between 250ms engine position ticks for silky-smooth letter-by-letter karaoke sweep.
	let smoothNowMs = $state(0);
	let anchorElapsedMs = 0;
	let anchorPerfMs = 0;
	let karaokeRaf: number | undefined;

	$effect(() => {
		const elapsedMs = player.elapsed * 1000;
		anchorElapsedMs = elapsedMs;
		anchorPerfMs = typeof performance !== 'undefined' ? performance.now() : 0;
		smoothNowMs = elapsedMs + LEAD_MS;
	});

	$effect(() => {
		const running = timed && player.playing && !player.loading && !player.buffering;
		if (!running || typeof window === 'undefined') return;

		let alive = true;
		const tick = (now: number) => {
			if (!alive || document.visibilityState !== 'visible') {
				karaokeRaf = undefined;
				return;
			}
			const delta = Math.min(420, Math.max(0, now - anchorPerfMs));
			smoothNowMs = anchorElapsedMs + delta + LEAD_MS;
			karaokeRaf = requestAnimationFrame(tick);
		};
		const startLoop = () => {
			if (!alive || document.visibilityState !== 'visible' || karaokeRaf !== undefined) return;
			karaokeRaf = requestAnimationFrame(tick);
		};
		const onVisibility = () => {
			if (document.visibilityState === 'visible') {
				startLoop();
			} else if (karaokeRaf !== undefined) {
				cancelAnimationFrame(karaokeRaf);
				karaokeRaf = undefined;
			}
		};
		document.addEventListener('visibilitychange', onVisibility);
		startLoop();
		return () => {
			alive = false;
			document.removeEventListener('visibilitychange', onVisibility);
			if (karaokeRaf !== undefined) {
				cancelAnimationFrame(karaokeRaf);
				karaokeRaf = undefined;
			}
		};
	});

	/** Index of the line being sung: computed via O(log N) binary search. */
	const active = $derived.by(() => {
		if (!timed || !data || data.lines.length === 0) return -1;
		return findActiveLineIndex(data.lines, smoothNowMs);
	});
	// Lyrics remain readable when the listener is browsing or waiting for the first vocal line.
	const reading = $derived(!(isAndroid || mobile) && (!player.playing || player.loading || player.buffering || active < 0 || isUserScrolling));

	function scrollToActive(smooth = true, targetIndex = active) {
		if (!box || targetIndex < 0 || isUserScrolling) return;
		const el = lineEls[targetIndex];
		if (!el) return;

		if (scrollRaf !== undefined) {
			cancelAnimationFrame(scrollRaf);
		}
		scrollRaf = requestAnimationFrame(() => {
			if (!box || !el || isUserScrolling) return;

			const boxRect = box.getBoundingClientRect();
			const elRect = el.getBoundingClientRect();
			if (boxRect.height === 0) return;

			// Target scrollTop that centers the active line in the visible box
			const currentScrollTop = box.scrollTop;
			const targetTop = currentScrollTop + (elRect.top - boxRect.top) - (boxRect.height / 2) + (elRect.height / 2);
			const maxScroll = Math.max(0, box.scrollHeight - boxRect.height);
			const clampedTop = Math.max(0, Math.min(targetTop, maxScroll));

			// Ignore micro-differences to avoid jitter
			if (Math.abs(currentScrollTop - clampedTop) < 1.5) return;

			isProgrammaticScroll = true;
			clearTimeout(programmaticScrollTimer);
			programmaticScrollTimer = setTimeout(() => {
				isProgrammaticScroll = false;
			}, smooth ? 600 : 50);

			box.scrollTo({
				top: clampedTop,
				behavior: smooth ? 'smooth' : 'auto'
			});
		});
	}

	function noteUserScroll() {
		// Cancel programmatic scroll guard and pause auto-scroll
		isProgrammaticScroll = false;
		clearTimeout(programmaticScrollTimer);
		isUserScrolling = true;
		clearTimeout(resumeTimer);
		resumeTimer = setTimeout(() => {
			isUserScrolling = false;
			scrollToActive(true);
		}, MANUAL_SCROLL_PAUSE_MS);
	}

	function handlePointerDown(e: PointerEvent) {
		// Clicking directly on a lyric button is a seek action, not a manual scroll away
		if ((e.target as HTMLElement)?.closest('button[data-line]')) {
			return;
		}
		noteUserScroll();
	}

	function handleScroll() {
		if (isProgrammaticScroll) return;
		// User initiated scroll (e.g. scrollbar dragging or trackpad)
		noteUserScroll();
	}

	function handleScrollEnd() {
		if (isProgrammaticScroll) {
			isProgrammaticScroll = false;
			clearTimeout(programmaticScrollTimer);
		}
	}

	function handleKeyDown(e: KeyboardEvent) {
		if (['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End', ' '].includes(e.key)) {
			noteUserScroll();
		}
	}

	function handleLineClick(index: number, startMs?: number | null) {
		// Line click seeks and immediately resumes auto-scroll centered on the target line
		clearTimeout(resumeTimer);
		isUserScrolling = false;
		if (startMs != null) {
			player.seek(startMs / 1000);
		}
		scrollToActive(true, index);
	}

	// Synchronize scroll on active line changes
	$effect(() => {
		const current = active;
		if (current < 0 || !box) return;

		if (current !== lastActive) {
			lastActive = current;
			if (!hasScrolledInitially) {
				hasScrolledInitially = true;
				scrollToActive(false, current);
			} else {
				scrollToActive(true, current);
			}
		}
	});

	// Re-center active line on box size changes (e.g. window resize or panel expansion)
	$effect(() => {
		if (!box) return;
		const observer = new ResizeObserver(() => {
			if (active >= 0 && !isUserScrolling) {
				scrollToActive(false);
			}
		});
		observer.observe(box);
		return () => observer.disconnect();
	});

	// Attach passive user-interaction listeners to scroll container
	$effect(() => {
		const el = box;
		if (!el) return;
		el.addEventListener('wheel', noteUserScroll, { passive: true });
		el.addEventListener('touchstart', noteUserScroll, { passive: true });
		el.addEventListener('touchmove', noteUserScroll, { passive: true });
		el.addEventListener('pointerdown', handlePointerDown, { passive: true });
		el.addEventListener('scroll', handleScroll, { passive: true });
		el.addEventListener('scrollend', handleScrollEnd, { passive: true });
		el.addEventListener('keydown', handleKeyDown);

		return () => {
			el.removeEventListener('wheel', noteUserScroll);
			el.removeEventListener('touchstart', noteUserScroll);
			el.removeEventListener('touchmove', noteUserScroll);
			el.removeEventListener('pointerdown', handlePointerDown);
			el.removeEventListener('scroll', handleScroll);
			el.removeEventListener('scrollend', handleScrollEnd);
			el.removeEventListener('keydown', handleKeyDown);
		};
	});

	onDestroy(() => {
		clearTimeout(resumeTimer);
		clearTimeout(programmaticScrollTimer);
		if (scrollRaf !== undefined) {
			cancelAnimationFrame(scrollRaf);
		}
		if (karaokeRaf !== undefined) {
			cancelAnimationFrame(karaokeRaf);
		}
	});

	const text = $derived(
		mobile && large
			? 'text-[23px] leading-[1.28] font-bold tracking-[-0.02em]'
			: large
				? 'text-[25px] leading-[1.34] font-extrabold tracking-[-0.025em]'
				: 'text-[16px] leading-[1.4] font-bold tracking-[-0.015em]'
	);
</script>

<div
	bind:this={box}
	class={[
		'absolute inset-0 overflow-y-auto pt-2 pb-6',
		mobile ? 'px-5 mobile-lyrics overscroll-contain' : isAndroid ? 'px-3 mobile-lyrics overscroll-contain' : 'px-3 desktop-lyrics',
		reading && 'reading-lyrics'
	]}
	role="region"
	aria-label={t('player.lyrics')}
	aria-busy={loading}
>
	{#if data?.lines.length && (failed || loading)}
		<div class="mx-3 mb-3 flex items-center justify-between gap-3 rounded-xl border border-on-surface/10 bg-surface-container/70 px-3 py-2">
			<p role="status" class="text-body-sm text-on-surface-variant">{failed ? t('lyrics.loadError') : `${t('common.loading')}…`}</p>
			{#if failed}<button type="button" class="state shrink-0 rounded-full px-3 py-2 text-label-md text-primary focus-visible:ring-2 focus-visible:ring-primary" onclick={retryLyrics}>{t('common.retry')}</button>{/if}
		</div>
	{/if}
	{#if loading && !data}
		<p class="px-3 pt-2 text-body-md text-on-surface-variant">{t('common.loading')}…</p>
	{:else if failed && !data?.lines.length}
		<div class="flex h-full min-h-32 flex-col items-center justify-center gap-4 px-4 text-center">
			<p role="status" class="text-body-md text-on-surface-variant">{t('lyrics.loadError')}</p>
			<button type="button" class="state min-h-11 rounded-full bg-primary px-5 text-label-lg text-on-primary focus-visible:ring-2 focus-visible:ring-primary" onclick={retryLyrics}>{t('common.retry')}</button>
		</div>
	{:else if !data || data.lines.length === 0}
		{#if id}
			<p class="px-3 pt-2 text-body-md text-on-surface-variant">{t('lyrics.none')}</p>
		{/if}
	{:else if timed}
		<div class={[mobile && large ? 'space-y-4 px-1 py-[32vh]' : 'space-y-4 px-3 py-[35vh]', 'font-semibold tracking-tight', text]}>
			{#each parsedLines as line, i (i)}
				{@const isActive = i === active}
				{@const isPast = i < active}
				{@const dist = active >= 0 ? Math.abs(i - active) : 0}
				<button
					type="button"
					bind:this={lineEls[i]}
					data-line={i}
					onclick={() => handleLineClick(i, data?.lines[i]?.startMs)}
					class={[
						'karaoke-line block w-full origin-left text-left rounded-2xl px-3 py-1.5 transition-[transform,opacity,color,filter,background-color] duration-450 ease-[cubic-bezier(0.22,1,0.36,1)] hover:bg-on-surface/[0.04] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50 cursor-pointer',
						mobile && large
							? isActive
								? 'scale-100 opacity-100 text-[28px] leading-[1.22] text-[var(--mob-ink-primary)]'
								: dist <= 1
									? 'scale-[0.97] text-[24px] leading-[1.28] text-[var(--mob-ink-primary)]/62'
									: dist === 2
										? 'scale-[0.96] text-[23px] leading-[1.28] text-[var(--mob-ink-primary)]/46'
										: 'scale-[0.95] text-[22px] leading-[1.28] text-[var(--mob-ink-primary)]/34'
							: isActive
								? 'scale-100 opacity-100 text-on-surface border-l-[3px] border-primary pl-4 rounded-l-none drop-shadow-xs'
								: reading
									? 'scale-[0.98] text-on-surface/82 hover:text-on-surface'
								: isPast
									? isAndroid ? 'scale-[0.96] text-on-surface/58' : 'scale-[0.96] text-on-surface/56 hover:text-on-surface/90'
									: isAndroid ? 'scale-[0.96] text-on-surface/54' : 'scale-[0.96] text-on-surface/62 hover:text-on-surface/90',
						!(isAndroid || mobile) && !isActive && !reading && dist >= 3 && 'blur-[0.6px]'
					]}
					aria-current={isActive ? 'true' : undefined}
					aria-label={(isAndroid || mobile) ? line.text || '♪' : undefined}
				>
					{#if isActive}
						{#if line.instrumental}
							{@const instPct = Math.max(0, Math.min(100, ((smoothNowMs - line.startMs) / Math.max(200, line.endMs - line.startMs)) * 100))}
							<span class="inline-flex items-center gap-2.5 py-1">
								{#each [0, 1, 2] as dot (dot)}
									{@const dotFill = Math.max(0, Math.min(1, (instPct - dot * 28) / 34))}
									<span
										class="inline-block size-2.5 rounded-full transition-transform duration-150"
										style="background-color: color-mix(in srgb, var(--fg) {Math.round(28 + dotFill * 72)}%, transparent); transform: scale({0.85 + dotFill * 0.35}); box-shadow: {dotFill > 0.3 ? '0 0 12px color-mix(in srgb, var(--accent) 55%, transparent)' : 'none'};"
									></span>
								{/each}
							</span>
						{:else}
							<span class="inline leading-[1.38]">
								{#each line.words as word, wIdx (wIdx)}
									{@const rawPct = ((smoothNowMs - word.startMs) / Math.max(50, word.endMs - word.startMs)) * 100}
									{@const fillPct = Math.max(0, Math.min(100, rawPct))}
									{@const singing = rawPct > 0 && rawPct < 100}
									{@const done = rawPct >= 100}
									<span
										class={[
											'karaoke-word',
											singing && 'is-singing',
											done && 'is-done'
										]}
										style="--fill: {fillPct.toFixed(1)}%; --lift: {singing ? -2.2 : done ? -0.8 : 0}px;"
									>{word.text}</span>{#if wIdx < line.words.length - 1}{' '}{/if}
								{/each}
							</span>
						{/if}
					{:else}
						<span class="inline leading-[1.38]">{line.text || '♪'}</span>
					{/if}
				</button>
			{/each}
		</div>
	{:else}
		<div class={['py-2 text-on-surface/92', mobile && large ? 'space-y-3.5 px-2 text-[22px] font-bold leading-[1.35] tracking-[-0.015em] text-[var(--mob-ink-primary)]' : 'px-3 text-body-lg text-on-surface/88']}>
			{#each data.lines as line, i (i)}
				<p class={line.text ? '' : 'h-4'}>{line.text}</p>
			{/each}
		</div>
	{/if}
	{#if data && data.lines.length > 0 && (data.source || (!(isAndroid || mobile) && timed))}
		<p class="px-4 pt-6 text-[11px] font-medium text-on-surface/72">
			{data.source || t('desktop.lyrics.syncedFooter')}
		</p>
	{/if}
</div>
	{#if (isAndroid || mobile) && timed && isUserScrolling && active >= 0}
		<button
			type="button"
			class={[
				'state absolute bottom-3 right-3 z-10 min-h-11 rounded-full px-4 shadow-lg',
				mobile
					? 'mob-glass-pill-active text-[13px] font-semibold text-[var(--mob-ink-primary)]'
					: 'border border-outline-variant bg-surface-container-highest text-label-md text-on-surface'
			]}
			onclick={resumeFollowing}
		>{t('lyrics.resume')}</button>
	{/if}

<style>
	.desktop-lyrics { --karaoke-rest-opacity: 72%; }
	.desktop-lyrics.reading-lyrics { --karaoke-rest-opacity: 85%; }
	.mobile-lyrics .karaoke-line { overflow-wrap: anywhere; }
	@media (prefers-reduced-motion: reduce) {
		.mobile-lyrics .karaoke-line, .mobile-lyrics .karaoke-word { transition: none; transform: none; }
	}
	.karaoke-word {
		display: inline-block;
		color: transparent;
		background-image: linear-gradient(
			90deg,
			var(--fg) 0%,
			var(--fg) calc(var(--fill, 0%) - 9%),
			color-mix(in srgb, var(--fg) var(--karaoke-rest-opacity, 28%), transparent) calc(var(--fill, 0%) + 9%),
			color-mix(in srgb, var(--fg) var(--karaoke-rest-opacity, 28%), transparent) 100%
		);
		-webkit-background-clip: text;
		background-clip: text;
		transform: translate3d(0, var(--lift, 0px), 0);
		transition:
			transform 180ms cubic-bezier(0.22, 1, 0.36, 1),
			filter 220ms ease-out;
		will-change: transform, background-image;
	}

	.karaoke-word.is-singing {
		filter: drop-shadow(0 2px 12px color-mix(in srgb, var(--accent) 42%, transparent));
	}

	.karaoke-word.is-done {
		filter: drop-shadow(0 1px 6px color-mix(in srgb, var(--fg) 18%, transparent));
	}
</style>
