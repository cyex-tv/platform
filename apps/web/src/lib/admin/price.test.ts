import { describe, expect, it } from 'vitest';
import { priceCents } from './price';

describe('priceCents', () => {
  it('reads the shapes the form shows and the plain ones', () => {
    expect(priceCents('1.000,00')).toBe(100000);
    expect(priceCents('1000.00')).toBe(100000);
    expect(priceCents('1000,00')).toBe(100000);
    expect(priceCents('1000')).toBe(100000);
    expect(priceCents(' 12.345,6 ')).toBe(1234560);
    expect(priceCents('4,99')).toBe(499);
    expect(priceCents('4.99')).toBe(499);
  });
  it('still rejects what is not a price', () => {
    for (const bad of ['', 'abc', '-1', '1,234', '4,999', '1e3', '1.00,00', '1.0000,00', '1,000.00', '1.000.00']) expect(priceCents(bad)).toBeNull();
  });
});
