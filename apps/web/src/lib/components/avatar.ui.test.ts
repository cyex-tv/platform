import { render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import Avatar from './Avatar.svelte';

describe('Avatar', () => {
  it('loads lazily and decodes off the main thread by default', () => {
    const { container } = render(Avatar, { src: 'https://img.test/a.png', name: 'Ann', size: 24 });
    const img = container.querySelector('img')!;
    expect(img.getAttribute('loading')).toBe('lazy');
    expect(img.getAttribute('decoding')).toBe('async');
    expect(img.getAttribute('width')).toBe('24');
  });

  it('loads at once when it is in view at first paint', () => {
    const { container } = render(Avatar, { src: 'https://img.test/a.png', name: 'Ann', eager: true });
    expect(container.querySelector('img')!.getAttribute('loading')).toBe('eager');
  });
});
