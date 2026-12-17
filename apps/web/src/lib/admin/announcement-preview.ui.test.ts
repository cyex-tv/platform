import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import AnnouncementPreview from './AnnouncementPreview.svelte';

describe('the announcement preview', () => {
  it('shows the kind, the line and the link as the bar will', () => {
    render(AnnouncementPreview, { kind: 'MAINTENANCE', text: '  Down at noon ', href: '/status', linkLabel: '' });
    expect(screen.getByRole('img', { name: 'Banner preview' })).toBeTruthy();
    expect(screen.getByText('Maintenance')).toBeTruthy();
    expect(screen.getByText('Down at noon')).toBeTruthy();
    expect(screen.getByText('Learn more')).toBeTruthy();
  });

  it('asks for a line when empty and shows no link without a safe address', () => {
    render(AnnouncementPreview, { kind: 'INFO', text: '', href: null, linkLabel: 'Go' });
    expect(screen.getByText('Your line shows here.')).toBeTruthy();
    expect(screen.queryByText('Go')).toBeNull();
  });

  it('shows each chosen type: banner, pop-up and inbox', () => {
    render(AnnouncementPreview, { kind: 'INFO', text: 'Line', href: '/shop', linkLabel: 'See', types: ['POPUP', 'INBOX'], title: 'Winter', details: 'Long text' });
    expect(screen.queryByRole('img', { name: 'Banner preview' })).toBeNull();
    const pop = screen.getByRole('img', { name: 'Pop-up preview' });
    expect(pop.textContent).toContain('Winter');
    expect(pop.textContent).toContain('Long text');
    expect(pop.textContent).toContain('See');
    expect(pop.textContent).toContain('Got it');
    expect(screen.getByRole('img', { name: 'Inbox preview' }).textContent).toContain('Winter');
  });
});
