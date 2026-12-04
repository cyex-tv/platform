// The admin layout's open-ticket counts, shared with its pages through context so the overview
// doesn't ask for them a second time.
import { getContext, setContext } from 'svelte';
import type { AdminCountsQuery } from '$lib/gql/graphql';

export type AdminCounts = {
  readonly data: AdminCountsQuery | null;
  readonly failed: boolean;
  reload: () => void;
};

export const ADMIN_COUNTS_KEY = Symbol('admin counts');
export const provideAdminCounts = (c: AdminCounts) => setContext(ADMIN_COUNTS_KEY, c);
export const adminCounts = () => getContext<AdminCounts | undefined>(ADMIN_COUNTS_KEY);
