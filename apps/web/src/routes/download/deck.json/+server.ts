// The newest cyex deck installer, for the front page's download button ($lib/server/deck-release).
import { json } from '@sveltejs/kit';
import { deckRelease } from '$lib/server/deck-release';
import type { RequestHandler } from './$types';

const release = deckRelease();

export const GET: RequestHandler = async () => json(await release(), { headers: { 'Cache-Control': 'public, max-age=600' } });
