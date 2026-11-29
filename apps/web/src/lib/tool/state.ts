import type { EmoteState } from '$lib/gql/graphql';

/** How an emote's state reads in the signed-in pages. */
export const STATE_LABEL: Record<EmoteState, string> = {
  PENDING: 'Pending',
  APPROVED: 'Approved',
  REJECTED: 'Rejected',
  TAKEN_DOWN: 'Taken down',
};

export const STATE_HINT: Record<EmoteState, string> = {
  PENDING: 'Waiting for moderator review. You can already use it in your own sets.',
  APPROVED: 'Active in any set that includes it. Visibility controls who can find it.',
  REJECTED: 'Not approved by a moderator. Only visible to you.',
  TAKEN_DOWN: 'Removed everywhere after a report.',
};
