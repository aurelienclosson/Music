<script lang="ts" module>
	import type { ClassValue } from 'svelte/elements';

	export interface IconProps {
		/** Edge of the icon, in pixels. */
		size?: number | string;
		class?: ClassValue;
		/** Anything but `none` draws the filled glyph for an active state. */
		fill?: string;
		/** Accepted for uniform icon sizing; glyphs share a consistent stroke weight. */
		strokeWidth?: number;
		'aria-hidden'?: boolean | 'true' | 'false';
	}
</script>

<script lang="ts">
	// Seaow Music icon component.
	let { size = 24, class: className = undefined, fill = 'none', strokeWidth: _w, d, df, ...rest }: IconProps & { d: string; df: string } = $props();
</script>

<svg
	xmlns="http://www.w3.org/2000/svg"
	width={size}
	height={size}
	viewBox="40 -920 880 880"
	fill="currentColor"
	class={['inline-block flex-none', className]}
	aria-hidden="true"
	{...rest}
>
	<path d={fill !== 'none' && fill !== '' ? df : d} />
</svg>
