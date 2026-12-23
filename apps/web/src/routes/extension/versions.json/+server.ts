// The extension's live version in each store, for the front page's menu ($lib/server/store-versions).
import { json } from '@sveltejs/kit';
import { storeVersions } from '$lib/server/store-versions';
import type { RequestHandler } from './$types';

const versions = storeVersions();

export const GET: RequestHandler = async () => json(await versions(), { headers: { 'Cache-Control': 'public, max-age=600' } });
