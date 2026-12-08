// The note under a field with a maxlength: nothing before the limit, "Up to N characters." at it.
import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import LimitNote from './LimitNote.svelte';

describe('LimitNote', () => {
  it('is empty below the limit', () => {
    render(LimitNote, { props: { value: 'a'.repeat(99), max: 100 } });
    expect(screen.queryByRole('status')).toBeNull();
  });
  it('says the limit once the text reaches it', () => {
    render(LimitNote, { props: { value: 'a'.repeat(100), max: 100 } });
    expect(screen.getByRole('status').textContent).toBe('Up to 100 characters.');
  });
});
