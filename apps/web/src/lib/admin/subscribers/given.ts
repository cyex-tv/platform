// Which subscriber reward step gives a badge or paint, for the line in the badge and paint
// editors (read-only; the Subscribers page is where it changes).
import { gql } from '$lib/api';
import { SUBSCRIBER_REWARDS } from '$lib/queries';
import { holders, type Item } from '../subscriber-rewards';

export type Given = { id: string; minMonths: number };

/** `BADGE:<id>` or `PAINT:<id>` → its step. Empty when the board can't be read. */
export async function loadGiven(): Promise<Map<string, Given>> {
  try {
    const board = (await gql(SUBSCRIBER_REWARDS, {})).subscriberRewards;
    const m = holders(board.rewards.map((r) => ({ id: r.id, minMonths: r.minMonths, items: r.items as Item[] })));
    return new Map([...m].map(([k, r]) => [k, { id: r.id, minMonths: r.minMonths }]));
  } catch {
    return new Map();
  }
}
