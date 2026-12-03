import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import PanelState from './PanelState.svelte';

describe('PanelState', () => {
  it('loads while there is no problem, without a status region of its own', () => {
    const { container } = render(PanelState, { what: 'sessions' });
    expect(screen.getByText('Loading sessions…')).toBeTruthy();
    expect(container.querySelector('[role="status"]')).toBeNull();
  });
  it('shows an error with its reason, and an empty string is still loading', () => {
    const a = render(PanelState, { what: 'sessions', problem: 'Nope' });
    expect(screen.getByRole('alert').textContent).toContain('Nope');
    a.unmount();
    const b = render(PanelState, { what: 'sessions', problem: '' });
    expect(screen.queryByRole('alert')).toBeNull();
    b.unmount();
    render(PanelState, { what: 'x', problem: true });
    expect(screen.getByRole('alert')).toBeTruthy();
  });
});
