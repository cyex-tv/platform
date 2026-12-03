import { render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import ProviderPicture from './ProviderPicture.svelte';

describe('ProviderPicture', () => {
  it('gives its lazy picture a size, so the page does not move when it loads', () => {
    const { container } = render(ProviderPicture, { src: 'https://cdn.example.com/a.webp', name: 'a', size: 40 });
    const img = container.querySelector('img')!;
    expect(img.getAttribute('loading')).toBe('lazy');
    expect(img.getAttribute('width')).toBe('40');
    expect(img.getAttribute('height')).toBe('40');
  });
});
