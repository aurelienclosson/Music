/** Decide which window-level shortcut owns a key, leaving native controls their own keys. */
export function videoWindowShortcut(
	event: Pick<KeyboardEvent, 'key' | 'target' | 'defaultPrevented' | 'repeat' | 'isComposing' | 'altKey' | 'ctrlKey' | 'metaKey'>,
	state: { fullscreen: boolean; mediaAvailable: boolean; qualityOpen: boolean }
): 'toggle' | 'fullscreen' | 'exit-fullscreen' | 'close-quality' | null {
	if (event.defaultPrevented || event.repeat || event.isComposing || event.altKey || event.ctrlKey || event.metaKey) return null;
	if (event.key === 'Escape') {
		if (state.qualityOpen) return 'close-quality';
		return state.fullscreen ? 'exit-fullscreen' : null;
	}
	if (!state.mediaAvailable) return null;
	const target = event.target as Element | null;
	const surface = target?.closest?.('[data-video-surface]');
	const control = target?.closest?.('button,a[href],input,textarea,select,summary,[contenteditable]:not([contenteditable="false"]),[role="button"],[role="slider"],[role="combobox"],[role="listbox"],[role="menu"],[role="menuitem"],[role="option"]');
	if (control && !surface) return null;
	if (event.key === ' ' || (surface && event.key === 'Enter')) return 'toggle';
	if (event.key.toLowerCase() === 'f') return 'fullscreen';
	return null;
}
