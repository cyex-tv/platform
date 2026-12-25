import { expect, it } from 'vitest';
import { network, visitorBuckets, visitorOf } from './visitor';

it('counts IPv4 by address and IPv6 by /64', () => {
  expect(network('203.0.113.7')).toBe('203.0.113.7');
  expect(network('::ffff:203.0.113.7')).toBe('203.0.113.7');
  expect(network('2001:db8:1:2::1')).toBe('2001:db8:1:2::/64');
  expect(network('2001:0DB8:1:2:ffff:1:2:3')).toBe('2001:db8:1:2::/64');
  expect(network('2001:db8::1')).toBe('2001:db8:0:0::/64');
  expect(network('2001:db8:1:3::1')).not.toBe(network('2001:db8:1:2::1'));
  expect(network('fe80::1%eth0')).toBe('fe80:0:0:0::/64');
  expect(network('::1')).toBe('0:0:0:0::/64');
  expect(network('nonsense')).toBe('unknown');
});

it('takes the visitor from the header Cloudflare sets, else from the connection', () => {
  expect(visitorOf(new Headers({ 'cf-connecting-ip': '203.0.113.7' }), () => '10.0.0.1')).toBe('203.0.113.7');
  expect(visitorOf(new Headers(), () => '10.0.0.1')).toBe('10.0.0.1');
});

it('gives each visitor a bucket that refills, and remembers a bounded number', () => {
  let now = 0;
  const take = visitorBuckets(2, 1000, () => now, 2);
  expect([take('a'), take('a'), take('a'), take('b')]).toEqual([true, true, false, true]);
  now = 1000;
  expect([take('a'), take('a')]).toEqual([true, false]);
  // Two newer visitors push the oldest out.
  take('b');
  take('c');
  expect(take('a')).toBe(true);
});
