import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { retries, WAITS, WELL } from './retry';

let hidden = false;
const look = (away: boolean) => {
  hidden = away;
  document.dispatchEvent(new Event('visibilitychange'));
};

describe('trying a 3D object again', () => {
  beforeEach(() => {
    hidden = false;
    vi.useFakeTimers();
    vi.spyOn(document, 'hidden', 'get').mockImplementation(() => hidden);
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it('waits longer each time and gives up after the last', () => {
    const again = vi.fn();
    const r = retries(again);
    WAITS.forEach((ms, i) => {
      r.failed();
      r.failed(); // told twice: still one try
      vi.advanceTimersByTime(ms - 1);
      expect(again).toHaveBeenCalledTimes(i);
      vi.advanceTimersByTime(1);
      expect(again).toHaveBeenCalledTimes(i + 1);
    });
    r.failed();
    vi.advanceTimersByTime(1e7);
    look(false);
    expect(again).toHaveBeenCalledTimes(WAITS.length);
    r.stop();
  });

  it('holds a try back while the tab is hidden, and makes it once it is looked at', () => {
    const again = vi.fn();
    const r = retries(again);
    hidden = true;
    r.failed();
    vi.advanceTimersByTime(1e6);
    expect(again).not.toHaveBeenCalled();
    look(false);
    expect(again).toHaveBeenCalledTimes(1);
    look(false);
    expect(again).toHaveBeenCalledTimes(1);
    r.stop();
  });

  it('starts over after a good while of running, not after a short one', () => {
    const again = vi.fn();
    const r = retries(again);
    for (const ms of WAITS) {
      r.failed();
      vi.advanceTimersByTime(ms);
      r.runs();
      vi.advanceTimersByTime(100);
    }
    vi.advanceTimersByTime(WELL);
    r.failed();
    vi.advanceTimersByTime(WAITS[0]);
    expect(again).toHaveBeenCalledTimes(WAITS.length + 1);
    r.runs();
    r.failed();
    r.stop();
    vi.advanceTimersByTime(1e6);
    expect(again).toHaveBeenCalledTimes(WAITS.length + 1);
  });
});
