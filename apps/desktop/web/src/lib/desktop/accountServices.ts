import { i18n } from '#lib/shared/i18n.svelte.ts';
import { openExternal } from '#lib/shared/open.ts';
import { inTauri, isAndroid } from '#lib/shared/settings.ts';

export type AccountService = 'transfer' | 'profile';

/** Open the transfer provider directly; account access and consent stay in the user's browser. */
export async function openAccountService(action: AccountService): Promise<void> {
	if (action === 'transfer') {
		await openExternal('https://www.tunemymusic.com/transfer?mode=youtubemusic');
		return;
	}
	if (action !== 'profile') throw new Error('account_service_unknown_action');
	if (inTauri && !isAndroid) {
		const { invoke } = await import('@tauri-apps/api/core');
		await invoke('account_service_open', { action, lang: i18n.locale });
		return;
	}
	await openExternal(`https://music.youtube.com/?hl=${i18n.locale}`);
}
