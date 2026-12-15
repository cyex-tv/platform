import { describe, expect, it } from 'vitest';
import { addedAgo, clean, clock, date, dateTime, dateTimeSeconds, fromLocalInput, iso, isoParts, pad, tally, toLocalInput } from './format';

describe('clean', () => {
  it('removes bidi embeddings, overrides and isolates', () => {
    expect(clean('ab‮cd')).toBe('abcd');
    expect(clean('‪‫‬‭‮x')).toBe('x');
    expect(clean('⁦a⁧b⁨c⁩')).toBe('abc');
  });

  it('keeps everything else, marks and joiners included', () => {
    expect(clean('lumen_fox')).toBe('lumen_fox');
    expect(clean('שלום عربي')).toBe('שלום عربي');
    expect(clean('a‍b‎c‏d')).toBe('a‍b‎c‏d');
    expect(clean('👩‍💻 nora')).toBe('👩‍💻 nora');
  });

  it('treats a missing name as empty', () => {
    expect(clean(null)).toBe('');
    expect(clean(undefined)).toBe('');
    expect(clean('')).toBe('');
  });
});

describe('iso', () => {
  it('wraps the cleaned name in an isolate', () => {
    expect(iso('lumen_fox')).toBe('⁨lumen_fox⁩');
    expect(iso(null)).toBe('⁨⁩');
  });

  it("can't be closed early or overridden by the name", () => {
    // A name that brings its own pop-isolate and an override: both are dropped first.
    expect(iso('a⁩‮b')).toBe('⁨ab⁩');
    expect(`${iso('‮gnp.exe')} added.`).toBe('⁨gnp.exe⁩ added.');
  });
});

describe('isoParts', () => {
  it('splits a sentence into text and isolated names, without the marks', () => {
    expect(isoParts(`${iso('lumen_fox')} made you an editor.`)).toEqual([
      { text: 'lumen_fox', name: true },
      { text: ' made you an editor.', name: false },
    ]);
    expect(isoParts(`You got the ${iso('Aurora')} paint. Reason: ${iso('x')}`).map((p) => p.text).join('')).toBe('You got the Aurora paint. Reason: x');
  });
  it('leaves a sentence without names whole', () => {
    expect(isoParts('Your emote was approved.')).toEqual([{ text: 'Your emote was approved.', name: false }]);
  });
});

describe('time helpers', () => {
  const at = new Date(2026, 10, 16, 20, 1, 2); // local time, so the test holds in any zone

  it('pads to two digits', () => {
    expect(pad(7)).toBe('07');
    expect(pad(12)).toBe('12');
  });

  it('formats date, minutes and seconds in the cyex way', () => {
    expect(date(at.toISOString())).toBe('2026/11/16');
    expect(dateTime(at.toISOString())).toBe('2026/11/16 20:01');
    expect(clock(at.toISOString())).toBe('20:01');
    expect(dateTimeSeconds(at.toISOString())).toBe('2026/11/16 20:01:02');
  });

  it('prints nothing, not NaN, for an invalid time', () => {
    expect(dateTimeSeconds('not a date')).toBe('');
    expect(clock('not a date')).toBe('');
    expect(dateTimeSeconds('')).toBe('');
    expect(dateTime('nope')).toBe('');
  });

  it('round-trips a datetime-local value', () => {
    expect(toLocalInput(at)).toBe('2026-11-16T20:01');
    expect(toLocalInput(at.toISOString())).toBe('2026-11-16T20:01');
    expect(toLocalInput(null)).toBe('');
    expect(toLocalInput('garbage')).toBe('');
    expect(toLocalInput(new Date(NaN))).toBe('');
    expect(fromLocalInput('')).toBeNull();
    expect(fromLocalInput('garbage')).toBeNull();
    expect(fromLocalInput('2026-11-16T20:01')).toBe(new Date(2026, 10, 16, 20, 1).toISOString());
  });
});

describe('addedAgo', () => {
  const now = new Date(2026, 11, 9, 15, 0).getTime();
  const at = (y: number, m: number, d: number, h = 9) => new Date(y, m - 1, d, h).toISOString();
  it('says today, yesterday and N days ago by calendar day', () => {
    expect(addedAgo(at(2026, 12, 9, 1), now)).toBe('Added today');
    expect(addedAgo(at(2026, 12, 8, 23), now)).toBe('Added yesterday');
    expect(addedAgo(at(2026, 12, 7), now)).toBe('Added 2 days ago');
    expect(addedAgo(at(2026, 10, 10), now)).toBe('Added 60 days ago');
  });
  it('gives the date after 60 days, and nothing for a bad time', () => {
    expect(addedAgo(at(2026, 10, 9), now)).toBe('Added 2026/10/09');
    expect(addedAgo('nope', now)).toBe('');
  });
});

describe('tally', () => {
  it('shows counts under a thousand in full', () => {
    expect(tally(0)).toBe('0');
    expect(tally(7)).toBe('7');
    expect(tally(999)).toBe('999');
  });

  it('floors to whole thousands', () => {
    expect(tally(1000)).toBe('1k');
    expect(tally(1999)).toBe('1k');
    expect(tally(2000)).toBe('2k');
    expect(tally(2999)).toBe('2k');
    expect(tally(12_345)).toBe('12k');
  });
});
