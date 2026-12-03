import { describe, expect, it } from 'vitest';
import { limitsLine, stillOf } from './avatar';

const sha = 'ab'.repeat(32);

describe('stillOf', () => {
  it('names the still first frame of a cyex.tv picture that moves', () => {
    expect(stillOf(`https://cdn.cyex.tv/avatars/${sha}/4x.webp#animated`)).toBe(`https://cdn.cyex.tv/avatars/${sha}/4x_static.webp`);
    expect(stillOf(`/avatars/${sha}/8x.webp`, true)).toBe(`/avatars/${sha}/8x_static.webp`);
  });
  it("doesn't ask for a still of a still picture (it has none)", () => {
    expect(stillOf(`https://cdn.cyex.tv/avatars/${sha}/4x.webp`)).toBeNull();
    expect(stillOf(`/avatars/${sha}/8x.webp`, false)).toBeNull();
  });
  it('leaves platform pictures and stills alone', () => {
    expect(stillOf('https://static-cdn.jtvnw.net/a.png')).toBeNull();
    expect(stillOf(`https://cdn.cyex.tv/avatars/${sha}/4x_static.webp`)).toBeNull();
    expect(stillOf(null)).toBeNull();
  });
});

describe('limitsLine', () => {
  it('says the rules in one line, with the crop', () => {
    const line = limitsLine({ maxBytes: 8 * 1024 * 1024, maxSide: 2048, maxFrames: 250, maxDurationMs: 15000 });
    expect(line).toContain('8 MB');
    expect(line).toContain('250 frames and 15 seconds');
    expect(line).toContain('cropped to the centre');
  });
});
