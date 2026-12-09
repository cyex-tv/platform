// The Seasonal tab's numbers (pending, second approval, reported), shared by the admin rail and
// the tab itself: asked for only by holders of `seasonal.review`, again after each verdict.
import { gql } from '$lib/api';
import { SEASONAL_COUNTS } from '$lib/queries';
import { can } from '$lib/tool/session.svelte';
import type { Counts } from './links';

export const seasonal = $state<{ counts: Counts | null }>({ counts: null });

export function loadSeasonalCounts(): Promise<void> {
  if (!can('seasonal.review')) return Promise.resolve();
  return gql(SEASONAL_COUNTS, {})
    .then((r) => {
      seasonal.counts = r.seasonalCounts;
    })
    .catch(() => {
      // The rail row and the tabs just have no number.
    });
}
