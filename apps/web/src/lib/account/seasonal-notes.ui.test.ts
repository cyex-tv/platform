// The two seasonal notifications the API sends (ADR 0063, `seasonal_link.approved` and
// `.rejected`): in words, with the version's picture, leading to its page.
import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import NotificationRow from './NotificationRow.svelte';
import { describe as words } from './notifications';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
afterEach(() => cleanup());

const note = (kind: string, payload: Record<string, unknown>) => ({ id: 'n1', kind, payload: JSON.stringify(payload), createdAt: '2026-12-09T10:00:00Z', read: false });
const strip = (s: string) => s.replace(/[⁦-⁩]/g, '');

describe('seasonal notifications', () => {
  it('says an approved link in words and opens the version’s Seasonal tab', () => {
    render(NotificationRow, { note: note('seasonal_link.approved', { link_id: 'L1', emote_id: 'V1', name: 'peepoSanta', season: 'christmas', reason: null }) });
    const row = screen.getByRole('link');
    expect(strip(row.textContent ?? '')).toMatch(/peepoSanta is now the Christmas version of its original\./);
    expect(row.getAttribute('href')).toBe('/emotes/V1?tab=seasonal');
  });

  it('says a rejected link with the reason, and that nothing else changes', () => {
    render(NotificationRow, { note: note('seasonal_link.rejected', { link_id: 'L1', emote_id: 'V1', name: 'peepoSanta', season: 'lunar_new_year', reason: 'Not the same character.' }) });
    const text = strip(screen.getByRole('link').textContent ?? '');
    expect(text).toMatch(/The Lunar new year link for peepoSanta was rejected\. The emote itself is unaffected, and your upload standing doesn’t change\. Reason: Not the same character\./);
    expect(screen.getByRole('link').getAttribute('href')).toBe('/emotes/V1');
  });

  it('shows the version’s picture and survives a thin payload', () => {
    expect(words('seasonal_link.approved', JSON.stringify({ emote_id: 'V1' })).pic).toEqual({ kind: 'emote', id: 'V1' });
    const thin = words('seasonal_link.rejected', 'not json');
    expect(thin.text).toMatch(/^The seasonal link for the emote was rejected\./);
    expect(thin.href).toBeNull();
    expect(words('seasonal_link.approved', '{}').text).toBe('The emote you linked is now the seasonal version of its original.');
  });
});
