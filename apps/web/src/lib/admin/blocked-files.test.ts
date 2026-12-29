import { describe, expect, it } from 'vitest';
import { blockReason, fileHash } from './blocked-files';

const sha = 'ab12cd34'.repeat(8);

describe('a file’s hash in what was typed', () => {
  it('is found alone and in a CDN address', () => {
    expect(fileHash(sha)).toBe(sha);
    expect(fileHash(`  ${sha.toUpperCase()} `)).toBe(sha);
    expect(fileHash(`https://cdn.cyex.tv/emotes/${sha}/4x.webp`)).toBe(sha);
  });
  it('is nothing for anything else', () => {
    for (const typed of ['', 'pupHmm', sha.slice(1), `${sha}0`, 'https://cyex.tv/emotes/7407104920928821248']) expect(fileHash(typed), typed).toBeNull();
  });
});

it('shows the reason staff gave', () => {
  expect(blockReason('takedown: Stolen art')).toBe('Stolen art');
  expect(blockReason('Stolen art')).toBe('Stolen art');
});
