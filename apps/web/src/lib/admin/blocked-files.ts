// The blocked emote files page: finding a file by its hash, and the words in the list.

/** The SHA-256 in what was typed: the hash alone, or a CDN address that has it as its folder. Null without one. */
export function fileHash(typed: string): string | null {
  return /(?:^|[^0-9a-f])([0-9a-f]{64})(?![0-9a-f])/i.exec(typed)?.[1].toLowerCase() ?? null;
}

/** Why a file is blocked, without the API's mark that a takedown did it: all of them were. */
export const blockReason = (reason: string): string => reason.replace(/^takedown:\s*/i, '');
