import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import Row from './Row.svelte';

afterEach(() => cleanup());

describe('Row label', () => {
  it('a truncated label carries the whole text as its tooltip and the ellipsis class', () => {
    const name = 'a-very-long-key-name-for-a-bot-a-very-long-key-name-for-a-bot-';
    render(Row, { label: name, truncate: true });
    const el = screen.getByText(name);
    expect(el.classList.contains('trunc')).toBe(true);
    expect(el.getAttribute('title')).toBe(name);
  });
  it('a plain label keeps wrapping and has no tooltip', () => {
    render(Row, { label: 'Name' });
    const el = screen.getByText('Name');
    expect(el.classList.contains('trunc')).toBe(false);
    expect(el.hasAttribute('title')).toBe(false);
  });
});
