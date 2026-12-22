// The old editors address: Editors is Settings → Editors (owner rule 2026/12/22).
import { redirect } from '@sveltejs/kit';
import { EDITORS } from '$lib/account/settings';
import type { PageLoad } from './$types';

export const load: PageLoad = ({ url }) => redirect(308, `${EDITORS}${url.search}`);
