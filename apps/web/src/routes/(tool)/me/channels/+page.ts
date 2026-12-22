// The old Channels page (owner, 2026/12/22: outdated as a whole): its schedules and settings are
// pop-ups on the Channel dashboard now. The address opens the Channel settings pop-up there, the
// query kept (`?channel=twitch:<id>` or `?owner=<account id>` picks the channel).
import { redirect } from '@sveltejs/kit';
import { channelsRedirect } from '$lib/channels/panels';
import type { PageLoad } from './$types';

export const load: PageLoad = ({ url }) => redirect(308, channelsRedirect(url.searchParams));
