<script lang="ts">
	// Seaow Design System text field. `value` is bindable.
	let {
		value = $bindable(''),
		label,
		placeholder,
		type = 'text',
		rows = 3,
		maxlength,
		supporting,
		class: cls = '',
		oninput,
		onkeydown
	}: {
		value?: string;
		label: string;
		placeholder?: string;
		type?: 'text' | 'textarea' | 'url' | 'number' | 'password';
		/** Lines of a textarea. */
		rows?: number;
		maxlength?: number;
		supporting?: string;
		class?: string;
		oninput?: (value: string) => void;
		onkeydown?: (e: KeyboardEvent) => void;
	} = $props();

	const fieldId = $props.id();

	function handleInput(e: Event) {
		value = (e.currentTarget as HTMLInputElement | HTMLTextAreaElement).value;
		oninput?.(value);
	}
</script>

<div class={['flex w-full flex-col gap-1.5', cls]}>
	{#if label}
		<label for={fieldId} class="px-1 text-label-md font-medium text-on-surface-variant">
			{label}
		</label>
	{/if}
	{#if type === 'textarea'}
		<textarea
			id={fieldId}
			{rows}
			{maxlength}
			placeholder={placeholder ?? label}
			{value}
			oninput={handleInput}
			{onkeydown}
			class="w-full resize-y rounded-2xl border border-on-surface/12 bg-surface-container-low/90 px-4 py-3 text-body-lg text-on-surface shadow-[inset_0_1px_2px_rgb(0_0_0/0.2)] transition-[border-color,box-shadow,background-color] duration-150 placeholder:text-on-surface-variant/60 hover:border-on-surface/22 focus:border-primary focus:bg-surface-container focus:ring-2 focus:ring-primary/20 focus:outline-none"
		></textarea>
	{:else}
		<input
			id={fieldId}
			{type}
			{maxlength}
			placeholder={placeholder ?? label}
			{value}
			oninput={handleInput}
			{onkeydown}
			class="h-11 w-full rounded-xl border border-on-surface/12 bg-surface-container-low/90 px-4 text-body-lg text-on-surface shadow-[inset_0_1px_2px_rgb(0_0_0/0.2)] transition-[border-color,box-shadow,background-color] duration-150 placeholder:text-on-surface-variant/60 hover:border-on-surface/22 focus:border-primary focus:bg-surface-container focus:ring-2 focus:ring-primary/20 focus:outline-none"
		/>
	{/if}
	{#if supporting}
		<p class="px-1 text-body-sm text-on-surface-variant">{supporting}</p>
	{/if}
</div>
