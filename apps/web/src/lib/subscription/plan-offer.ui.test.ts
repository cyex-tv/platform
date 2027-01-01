// The plans in the subscription page's banner: Monthly first, Yearly one click away with what it saves, and the words for someone coming back.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { expect, it, vi } from 'vitest';
import type { PlanOffer as Offer } from '$lib/queries';
import PlanOffer from './PlanOffer.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
const offers = [{ plan: 'MONTHLY', priceCents: 399, currency: 'USD' }, { plan: 'YEARLY', priceCents: 3990, currency: 'USD' }] as Offer[];

it('Monthly is preselected, Yearly has its price and its deal, and Subscribe takes the picked plan', async () => {
  const onsubscribe = vi.fn();
  render(PlanOffer, { offers, onsubscribe });
  expect(screen.getByText('$3.99')).toBeTruthy();
  expect(screen.getByText('12 months for the price of 10').getAttribute('aria-hidden')).toBe('true');
  await fireEvent.click(screen.getByRole('button', { name: 'Subscribe monthly' }));
  await fireEvent.click(screen.getByRole('radio', { name: 'Yearly' }));
  expect(screen.getByText('$39.90')).toBeTruthy();
  expect(screen.getByText('12 months for the price of 10').getAttribute('aria-hidden')).toBe('false');
  await fireEvent.click(screen.getByRole('button', { name: 'Subscribe yearly' }));
  expect(onsubscribe.mock.calls).toEqual([['MONTHLY'], ['YEARLY']]);
});

it('only Yearly offered: Yearly stays selected', () => {
  render(PlanOffer, { offers: [offers[1]], onsubscribe: vi.fn() });
  expect(screen.getByRole('button', { name: 'Subscribe yearly' })).toBeTruthy();
});

it('coming back says Resubscribe, and a payment that is opening locks it', () => {
  const { unmount } = render(PlanOffer, { offers, again: true, onsubscribe: vi.fn() });
  expect(screen.getByRole('button', { name: 'Resubscribe monthly' })).toBeTruthy();
  unmount();
  render(PlanOffer, { offers, busy: true, onsubscribe: vi.fn() });
  expect((screen.getByRole('button', { name: 'Opening…' }) as HTMLButtonElement).disabled).toBe(true);
});
