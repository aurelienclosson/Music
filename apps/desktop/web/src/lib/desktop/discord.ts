// The Discord card as the user shapes it, and the preview of it. This is the TypeScript half of
// apps/desktop/shell/src/desktop/presence.rs: same field names, same values, same rules for what each line shows
// and where each link points. The preview must not lie about what other people will see, so a
// rule changed there is changed here too.

import { coverSrc } from '#lib/shared/catalog.ts';
import type { Track } from '#lib/shared/mock.ts';

export type StatusLine = 'app' | 'line1' | 'line2';
export type Line1 = 'title' | 'artist' | 'album';
export type Line2 = 'artist' | 'artistAlbum' | 'album' | 'title' | 'off';
export type Line3 = 'album' | 'artist' | 'title' | 'off';
export type ButtonKind = 'listen' | 'album' | 'artist' | 'off';
export type Slot = Line1 | Line2 | Line3;

export interface DiscordCard {
	/** What Discord shows under the user's name in the member list: the app ("Listening to Seaow Music"), or the text of line 1 or 2. The top of the profile card always says "Listening to Seaow Music". */
	statusLine: StatusLine;
	line1: Line1;
	line2: Line2;
	line3: Line3;
	cover: boolean;
	/** The artwork opens the song on YouTube Music. */
	linkCover: boolean;
	timestamps: boolean;
	showPaused: boolean;
	hideDetails: boolean;
	button1: ButtonKind;
	button2: ButtonKind;
}

export const cardDefaults: DiscordCard = {
	statusLine: 'line1',
	line1: 'title',
	line2: 'artist',
	line3: 'album',
	cover: true,
	linkCover: true,
	timestamps: true,
	showPaused: false,
	hideDetails: false,
	button1: 'listen',
	button2: 'off'
};

export const statusLines: StatusLine[] = ['app', 'line1', 'line2'];
export const line1Options: Line1[] = ['title', 'artist', 'album'];
export const line2Options: Line2[] = ['artist', 'artistAlbum', 'album', 'title', 'off'];
export const line3Options: Line3[] = ['album', 'artist', 'title', 'off'];
export const buttonOptions: ButtonKind[] = ['listen', 'album', 'artist', 'off'];

/** The status and the lines are not a choice: the status and the first line are the title, then the artist, then the album. */
const fixedLines = { statusLine: 'line1', line1: 'title', line2: 'artist', line3: 'album' } as const;

/** The saved card, with anything missing or unknown replaced by the default, and the fixed lines enforced. */
export function readCard(saved: Partial<DiscordCard> | null | undefined): DiscordCard {
	const card = { ...cardDefaults, ...saved, ...fixedLines };
	const ok =
		statusLines.includes(card.statusLine) &&
		line1Options.includes(card.line1) &&
		line2Options.includes(card.line2) &&
		line3Options.includes(card.line3) &&
		buttonOptions.includes(card.button1) &&
		buttonOptions.includes(card.button2);
	return ok ? card : { ...cardDefaults };
}

/** What the card needs to know about a track. */
export interface CardTrack {
	id?: string;
	title: string;
	artist: string;
	album?: string;
	artistId?: string;
	albumId?: string;
	cover?: string;
}

export const cardTrack = (t: Track): CardTrack => ({ id: t.id, title: t.title, artist: t.artist, album: t.album, artistId: t.artistId, albumId: t.albumId, cover: t.cover });

const YTM = 'https://music.youtube.com/';
const idOk = (id?: string) => (id && id.length <= 64 && /^[A-Za-z0-9_-]+$/.test(id) ? id : undefined);

const text = (v?: string) => (v?.trim() ? v.trim() : null);

/** The text a slot shows; null when the track has nothing for it (the line is then dropped). */
export function slotText(slot: Slot | 'artistAlbum', t: CardTrack): string | null {
	const title = text(t.title);
	const artist = text(t.artist);
	const album = text(t.album);
	switch (slot) {
		case 'title':
			return title;
		case 'artist':
			return artist;
		case 'album':
			return album;
		case 'artistAlbum':
			return artist && album ? `${artist} \u2014 ${album}` : (artist ?? album);
		default:
			return null;
	}
}

/** Where a slot points: the link follows the content (used by the buttons). */
export function slotLink(slot: Slot | 'artistAlbum', t: CardTrack): string | null {
	const id = idOk(t.id);
	const artist = idOk(t.artistId);
	const album = idOk(t.albumId);
	switch (slot) {
		case 'title':
			return id ? `${YTM}watch?v=${id}` : null;
		case 'artist':
		case 'artistAlbum':
			return artist ? `${YTM}channel/${artist}` : null;
		case 'album':
			return album ? `${YTM}browse/${album}` : null;
		default:
			return null;
	}
}

export interface CardButton {
	kind: Exclude<ButtonKind, 'off'>;
	url: string;
}

/** What the card shows for a track, or null when nothing is shown (paused and not kept). */
export interface CardView {
	status: StatusLine;
	details: string | null;
	state: string | null;
	largeText: string | null;
	cover: string | null;
	linkCover: boolean;
	buttons: CardButton[];
	timer: boolean;
}

export function cardView(t: CardTrack, card: DiscordCard, paused: boolean): CardView | null {
	if (!t.title.trim() || (paused && !card.showPaused)) return null;
	const nothing: CardView = { status: 'app', details: null, state: null, largeText: null, cover: null, linkCover: false, buttons: [], timer: false };
	if (card.hideDetails) return nothing;
	const details = slotText(card.line1, t) ?? slotText('title', t);
	const state = slotText(card.line2, t);
	const status: StatusLine = (card.statusLine === 'line1' && details) || (card.statusLine === 'line2' && state) ? card.statusLine : 'app';
	const buttons: CardButton[] = [];
	for (const kind of [card.button1, card.button2]) {
		if (kind === 'off') continue;
		const url = kind === 'listen' ? slotLink('title', t) : slotLink(kind, t);
		if (url && !buttons.some((b) => b.kind === kind)) buttons.push({ kind, url });
	}
	return {
		status,
		details,
		state,
		largeText: card.cover ? slotText(card.line3, t) : null,
		cover: card.cover ? (coverSrc(t.cover, 512) ?? null) : null,
		linkCover: card.cover && card.linkCover && !!slotLink('title', t),
		buttons,
		timer: card.timestamps && !paused
	};
}
