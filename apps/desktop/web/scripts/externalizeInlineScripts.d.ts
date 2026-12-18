import type { Adapter } from '@sveltejs/kit';

export function strictCspAdapter(baseAdapter: Adapter, assetBase: string): Adapter;
