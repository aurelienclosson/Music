<script lang="ts">
	import { beforeNavigate, goto } from '$app/navigation';
	import { page } from '$app/state';
	import { onDestroy, untrack } from 'svelte';
	import PhosphorIcon, { type PhosphorName } from '#lib/components/mobile/ui/PhosphorIcon.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	const path = $derived(page.url.pathname);
	const drawerOpen = $derived((ui.libraryOpen || !!ui.panel) && !ui.expanded);

	const links = $derived<{ href: string; label: string; icon: PhosphorName; on: boolean }[]>([
		{
			href: '/',
			label: t('nav.home'),
			icon: 'house-fill',
			on: path === '/' && !drawerOpen && !ui.expanded
		},
		{
			href: '/search',
			label: t('mobile.nav.search'),
			icon: 'magnifying-glass-bold',
			on: (path.startsWith('/search') || path.startsWith('/explore') || path.startsWith('/browse')) && !drawerOpen && !ui.expanded
		},
		{
			href: '/library',
			label: t('nav.library'),
			icon: 'books-fill',
			on:
				(path.startsWith('/library') ||
					path.startsWith('/playlist/') ||
					path.startsWith('/artist/') ||
					path.startsWith('/album/') ||
					path.startsWith('/songs') ||
					path.startsWith('/downloads')) &&
				!drawerOpen &&
				!ui.expanded
		}
	]);

	function closeOverlays() {
		ui.expanded = false;
		ui.libraryOpen = false;
		ui.panel = null;
	}

	type NavDrag = {
		id: number;
		startX: number;
		startY: number;
		left: number;
		top: number;
		bottom: number;
		slotWidth: number;
		gripOffset: number;
		dragging: boolean;
		owner: HTMLElement;
	};

	let track: HTMLDivElement;
	let drag: NavDrag | null = null;
	let dragPosition = $state<number | null>(null);
	let settlingIndex = $state<number | null>(null);
	let suppressClickUntil = 0;
	let pendingHref: string | null = null;
	let navigationAttempt = 0;
	let lastLocation = '';
	let destroyed = false;
	const currentIndex = $derived(links.findIndex((item) => item.on));
	const visualPosition = $derived(dragPosition ?? settlingIndex ?? currentIndex);
	const visualIndex = $derived(visualPosition < 0 ? -1 : Math.round(visualPosition));
	const dragging = $derived(dragPosition !== null);

	function plainActivation(e: MouseEvent | PointerEvent) {
		return e.button === 0 && !e.ctrlKey && !e.metaKey && !e.shiftKey && !e.altKey;
	}

	function positionAt(gesture: NavDrag, clientX: number) {
		return Math.max(0, Math.min(links.length - 1,
			(clientX - gesture.gripOffset - gesture.left) / gesture.slotWidth - 0.5));
	}

	function cancelGesture() {
		const previous = drag;
		drag = null;
		dragPosition = null;
		if (!previous) return;
		if (previous.dragging) suppressClickUntil = Date.now() + 500;
		// Clear the gesture first: releasing capture also dispatches lostpointercapture.
		try {
			if (previous.owner.hasPointerCapture(previous.id)) previous.owner.releasePointerCapture(previous.id);
		} catch { /* The element or pointer may already have been detached. */ }
	}

	function onPointerDown(e: PointerEvent) {
		if (drag && e.pointerId !== drag.id) {
			suppressClickUntil = Date.now() + 500;
			cancelGesture();
			return;
		}
		if (!e.isPrimary || !plainActivation(e) || ui.expanded) return;
		cancelGesture();
		suppressClickUntil = 0;
		const bounds = track?.getBoundingClientRect();
		if (!bounds || bounds.width <= 0) return;
		const slotWidth = bounds.width / links.length;
		const index = Math.max(0, Math.min(links.length - 1, Math.floor((e.clientX - bounds.left) / slotWidth)));
		drag = {
			id: e.pointerId, startX: e.clientX, startY: e.clientY,
			left: bounds.left, top: bounds.top, bottom: bounds.bottom, slotWidth,
			gripOffset: e.clientX - (bounds.left + (index + 0.5) * slotWidth),
			dragging: false, owner: e.currentTarget as HTMLElement
		};
	}

	function onPointerMove(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.id) return;
		const dx = Math.abs(e.clientX - drag.startX);
		const dy = Math.abs(e.clientY - drag.startY);
		if (!drag.dragging) {
			if (dy >= 8 && dy > dx) { suppressClickUntil = Date.now() + 500; cancelGesture(); return; }
			if (dx < 8 || dx <= dy * 1.2) return;
			drag.dragging = true;
			try { drag.owner.setPointerCapture(drag.id); }
			catch { cancelGesture(); return; }
		}
		dragPosition = positionAt(drag, e.clientX);
		if (e.cancelable) e.preventDefault();
	}

	function onPointerUp(e: PointerEvent) {
		if (!drag || e.pointerId !== drag.id) return;
		const finished = drag;
		const index = Math.round(positionAt(finished, e.clientX));
		const inside = e.clientY >= finished.top - 24 && e.clientY <= finished.bottom + 24;
		cancelGesture();
		if (!finished.dragging) return; // A tap still activates the real link normally.
		if (e.cancelable) e.preventDefault();
		if (inside) navigateTo(index);
	}

	function onPointerCancel(e: PointerEvent) {
		if (drag?.id === e.pointerId) { suppressClickUntil = Date.now() + 500; cancelGesture(); }
	}

	function onLostPointerCapture(e: PointerEvent) {
		// Touch starts with implicit capture on the link/icon. Its release bubbles here
		// when we transfer capture to the nav; only a loss by the nav ends the drag.
		if (drag?.id === e.pointerId && e.target === drag.owner) onPointerCancel(e);
	}

	function onPointerLeave() {
		if (drag && !drag.dragging) { suppressClickUntil = Date.now() + 500; cancelGesture(); }
	}

	function onWindowPointerDown(e: PointerEvent) {
		if (drag && e.pointerId !== drag.id) { suppressClickUntil = Date.now() + 500; cancelGesture(); }
	}

	function onVisibilityChange(e: Event) {
		if ((e.currentTarget as Document).visibilityState !== 'visible') cancelGesture();
	}

	function onClickCapture(e: MouseEvent) {
		const pointerType = (e as PointerEvent).pointerType;
		const fromPointer = e.detail > 0 || pointerType === 'touch' || pointerType === 'pen';
		if (fromPointer && plainActivation(e) && Date.now() < suppressClickUntil) {
			suppressClickUntil = 0;
			e.preventDefault();
			e.stopPropagation();
		}
	}

	function onLinkClick(e: MouseEvent) {
		if (!e.defaultPrevented && plainActivation(e)) {
			navigationAttempt++;
			pendingHref = null;
			settlingIndex = null;
			closeOverlays();
		}
	}

	function navigateTo(index: number) {
		const item = links[index];
		if (!item || destroyed) return;
		const target = new URL(item.href, page.url.href).href;
		const attempt = ++navigationAttempt;
		pendingHref = target;
		settlingIndex = index;
		closeOverlays();
		// Compare the whole URL: an active section can still be on a nested route.
		if (target === page.url.href) { pendingHref = null; settlingIndex = null; return; }
		void Promise.resolve().then(() => {
			if (destroyed || attempt !== navigationAttempt || pendingHref !== target) return;
			return goto(item.href);
		}).catch(() => {
			// The current route remains selected if navigation fails or is cancelled.
		}).finally(() => {
			if (!destroyed && attempt === navigationAttempt) {
				pendingHref = null;
				settlingIndex = null;
			}
		});
	}

	beforeNavigate(({ to }) => {
		cancelGesture();
		if (to?.url.href !== pendingHref) {
			navigationAttempt++;
			pendingHref = null;
			settlingIndex = null;
		}
	});

	$effect(() => {
		const location = page.url.href;
		const blocked = ui.expanded || drawerOpen;
		untrack(() => {
			if (location !== lastLocation || blocked) {
				cancelGesture();
				navigationAttempt++;
				pendingHref = null;
				settlingIndex = null;
			}
			lastLocation = location;
		});
	});

	onDestroy(() => { destroyed = true; navigationAttempt++; cancelGesture(); });

	const itemClass = (on: boolean) => [
		'group relative z-10 flex h-full min-w-0 flex-1 flex-col items-center justify-center gap-[3px] rounded-[25px] transition-colors duration-150 cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--mob-accent-crimson)]',
		on ? 'text-[var(--mob-nav-active-ink)]' : 'text-[var(--mob-nav-idle-ink)]'
	];
</script>

<svelte:window onpointerdown={onWindowPointerDown} onresize={cancelGesture} onblur={cancelGesture} />
<svelte:document onvisibilitychange={onVisibilityChange} />

<!-- Floating Translucent 3-Tab Pill Navigation for Mobile (Accueil · Recherche · Bibliothèque) -->
<div
	inert={ui.expanded || undefined}
	class="seaow-mobile-flex relative w-full shrink-0 justify-center px-4 pt-1 pb-[max(0.5rem,env(safe-area-inset-bottom,0px))] select-none"
>
	<nav
		aria-label={t('sidebar.label')}
		onpointerdown={onPointerDown}
		onpointermove={onPointerMove}
		onpointerup={onPointerUp}
		onpointercancel={onPointerCancel}
		onlostpointercapture={onLostPointerCapture}
		onpointerleave={onPointerLeave}
		onclickcapture={onClickCapture}
		data-dragging={dragging}
		class="mobile-nav relative flex h-[58px] w-full max-w-[318px] items-center justify-between overflow-hidden rounded-[29px] border border-[var(--mob-nav-capsule-rim)] bg-[var(--mob-nav-capsule-bg)] p-1 backdrop-blur-md [box-shadow:0_10px_24px_-6px_var(--mob-shadow-soft)]"
	>
		<div class="pointer-events-none absolute inset-0 rounded-[29px] bg-on-surface/[0.05] transition-opacity duration-150" style:opacity={dragging ? 1 : 0} aria-hidden="true"></div>
		<div bind:this={track} class="pointer-events-none absolute inset-1" aria-hidden="true">
			<div
				class="nav-thumb absolute inset-y-0 left-0 rounded-[25px] bg-[var(--mob-nav-active-pill)]"
				style:width="{100 / links.length}%"
				style:opacity={visualPosition < 0 ? 0 : 1}
				style:transform="translate3d({Math.max(0, visualPosition) * 100}%, 0, 0)"
			></div>
		</div>
		{#each links as item, index (item.href)}
			<a
				href={item.href}
				data-sveltekit-preload-data="hover"
				onclick={onLinkClick}
				title={item.label}
				aria-label={item.label}
				aria-current={item.on ? 'page' : undefined}
				class={itemClass(visualIndex === index)}
			>
				<PhosphorIcon name={item.icon} size={20} />
				<span class={['max-w-full truncate px-1 text-[10px] leading-[1.2]', visualIndex === index ? 'font-semibold' : 'font-medium']}>
					{item.label}
				</span>
			</a>
		{/each}
	</nav>
</div>

<style>
	.mobile-nav { touch-action: pan-y; }
	.nav-thumb { transition: transform 280ms cubic-bezier(0.22, 1, 0.36, 1), opacity 150ms ease; }
	.mobile-nav[data-dragging='true'] .nav-thumb { transition: none; }
	@media (prefers-reduced-motion: reduce) {
		.nav-thumb { transition: none; }
	}
</style>
