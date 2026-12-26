import { existsSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

// The owner doesn't need the Dark / Light / Checker / Chat preview grounds: the emote
// page shows the plain size row.
const file = (p: string) => new URL(p, import.meta.url);

describe('emote previews', () => {
  it('has no preview ground switch left', () => {
    expect(existsSync(file('./PreviewStage.svelte'))).toBe(false);
  });
});
