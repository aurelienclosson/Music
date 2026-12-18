<script lang="ts">
	import { onMount } from 'svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { auth } from '#lib/shared/auth.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';
	import SearchField from '#lib/components/shared/ui/SearchField.svelte';

	// The top row of the home page: the greeting, which gives way to the search field while the pointer is
	// over the page (the area between the rail and the library, the player excepted) and while the field
	// is in use. The home page has no other search field.
	let hour = $state(new Date().getHours());
	const greeting = $derived(hour >= 5 && hour < 12 ? t('home.morning') : hour >= 12 && hour < 18 ? t('home.afternoon') : t('home.evening'));
	onMount(() => {
		const updateHour = () => (hour = new Date().getHours());
		const timer = window.setInterval(updateHour, 60_000);
		document.addEventListener('visibilitychange', updateHour);
		return () => {
			window.clearInterval(timer);
			document.removeEventListener('visibilitychange', updateHour);
		};
	});

	// The name the user chose in the settings, else the signed-in account's name.
	const who = $derived(ui.displayName.trim() || (auth.signedIn ? auth.name : ''));

	let active = $state(false);
	const showSearch = $derived(ui.overPage || active);
</script>

<div class="@container relative flex h-12 w-full max-w-2xl items-center">
	<h1
		class={[
			'pointer-events-none absolute inset-y-0 inset-x-0 flex items-center truncate px-1 text-headline-md md:text-headline-lg font-bold tracking-tight text-on-surface transition-[opacity,transform] duration-300 ease-[cubic-bezier(0.22,1,0.36,1)]',
			showSearch ? '-translate-y-1.5 opacity-0' : 'translate-y-0 opacity-100'
		]}
	>
		<span class="truncate">{who ? `${greeting}, ${who}` : greeting}</span>
	</h1>
	<div class={['flex h-full w-full items-center transition-[opacity,transform] duration-300 ease-[cubic-bezier(0.22,1,0.36,1)] focus-within:pointer-events-auto focus-within:translate-y-0 focus-within:opacity-100', showSearch ? 'opacity-100' : 'pointer-events-none translate-y-1.5 opacity-0']}>
		<!-- Hover, keyboard focus or Ctrl+K reveals the same search field. -->
		<SearchField bind:active class="w-full" />
	</div>
</div>
