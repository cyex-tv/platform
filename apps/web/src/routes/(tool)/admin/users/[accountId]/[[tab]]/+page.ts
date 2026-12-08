import { redirect } from '@sveltejs/kit';
import { canonicalAdminUser } from '$lib/admin/user-tabs';
import type { PageLoad } from './$types';

// Old ?s=<tab> addresses, the old part addresses and unknown tabs go to their path. Read without
// tracking, so switching tabs never loads the page again.
export const load: PageLoad = ({ url, untrack }) => {
  const fixed = untrack(() => canonicalAdminUser(url));
  if (fixed) redirect(308, fixed);
};
