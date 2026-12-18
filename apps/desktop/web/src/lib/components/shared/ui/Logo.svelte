<script lang="ts">
	import { asset } from '$app/paths';
	// The Seaow Music logo (a disc with a sound wave). It is black on white; in the dark theme it is
	// inverted so the disc stays visible against the dark surfaces.
	let { class: cls = '' }: { class?: string } = $props();
</script>

<img src={asset('logo.png')} alt="Seaow Music" draggable="false" class={['dark:invert', cls]} />
