import type { EmoteState } from '$lib/gql/graphql';

/** How an emote's state reads in the signed-in pages. */
export const STATE_LABEL: Record<EmoteState, string> = {
  PENDING: 'Pending',
  APPROVED: 'Approved',
  REJECTED: 'Rejected',
  TAKEN_DOWN: 'Taken down',
};
