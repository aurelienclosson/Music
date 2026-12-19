<!--
  Desktop v3 architectural Left Sidebar shell (Penpot N01 v3 / D01 v3 / N03 v3).
  Renders flush full-height atmospheric chrome on Desktop (`>= 768px` & `>= 500px`),
  and an elevated rounded drawer when opened on narrow browser viewports (`compact = true`).
-->
<script lang="ts">
	import LibraryPanel from './LibraryPanel.svelte';
	import { t } from '#lib/shared/i18n.svelte.ts';
	import { ui } from '#lib/shared/ui.svelte.ts';

	let { compact = false }: { compact?: boolean } = $props();
</script>

<svelte:window
	onkeydown={(e) => {
		if (compact && e.key === 'Escape' && ui.libraryOpen) {
			ui.libraryOpen = false;
		}
	}}
/>

<aside
	aria-label={t('sidebar.label')}
	class={[
		'flex h-full min-h-0 min-w-0 flex-col overflow-hidden',
		compact
			? 'rounded-r-[22px] border-r border-outline-variant/80 bg-[var(--seaow-v3-sidebar-bg)] [box-shadow:var(--seaow-shadow-dialog)]'
			: 'border-r border-[var(--seaow-v3-sidebar-border)] bg-[var(--seaow-v3-sidebar-bg)]'
	]}
>
	<LibraryPanel drawer={compact} />
</aside>
