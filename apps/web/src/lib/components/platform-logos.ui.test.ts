import { render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import Icon from './Icon.svelte';

// owner, 2026/12/22: the platform marks must be the real logos (simple-icons, CC0), not look-alikes.
const draw = (name: 'twitch' | 'kick' | 'discord') => {
  const { container } = render(Icon, { name, size: 16 });
  const svg = container.querySelector('svg')!;
  return { svg, path: svg.querySelector('path')! };
};

describe('platform logos', () => {
  it.each(['twitch', 'kick', 'discord'] as const)('%s is a filled currentColor mark, hidden from assistive tech', (name) => {
    const { svg, path } = draw(name);
    expect(svg.getAttribute('aria-hidden')).toBe('true');
    expect(path.getAttribute('fill')).toBe('currentColor');
    expect(path.getAttribute('stroke')).toBe('none');
  });

  it('twitch is the Glitch mark, not the old speech bubble', () => {
    const d = draw('twitch').path.getAttribute('d')!;
    expect(d).not.toContain('M21 2H3v16');
    expect(d.startsWith('M11.571 4.714')).toBe(true); // eye bar
    expect(d).toContain('M6 0L1.714 4.286'); // notched bubble
  });

  it('kick is the blocky K', () => {
    expect(draw('kick').path.getAttribute('d')!.startsWith('M1.333 0h8v5.333')).toBe(true);
  });
});
