import { describe, expect, it } from 'vitest';
import { pool } from './pool';

const gate = () => {
  let open!: () => void;
  const done = new Promise<void>((r) => (open = r));
  return { open, done };
};
const tick = () => new Promise((r) => setTimeout(r, 0));

describe('pool', () => {
  it('never runs more than the limit at once and runs every task, in order', async () => {
    const p = pool(4);
    let now = 0;
    let peak = 0;
    const started: number[] = [];
    const out = await Promise.all(
      Array.from({ length: 12 }, (_, i) =>
        p.run(async () => {
          started.push(i);
          peak = Math.max(peak, ++now);
          await tick();
          now--;
          return i;
        }),
      ),
    );
    expect(peak).toBe(4);
    expect(out).toEqual(Array.from({ length: 12 }, (_, i) => i));
    expect(started).toEqual(out);
  });

  it('abort stops queued work and signals the running tasks', async () => {
    const p = pool(2);
    const g = gate();
    const ran: number[] = [];
    let seen: AbortSignal | undefined;
    const all = [0, 1, 2, 3].map((i) =>
      p.run((signal) => {
        ran.push(i);
        seen = signal;
        return g.done.then(() => i);
      }),
    );
    const settled = Promise.allSettled(all);
    await tick();
    expect(ran).toEqual([0, 1]);
    p.abort();
    expect(seen?.aborted).toBe(true);
    g.open();
    const r = await settled;
    expect(ran).toEqual([0, 1]);
    expect(r[2].status).toBe('rejected');
    expect(r[3].status).toBe('rejected');
    await expect(p.run(async () => 1)).rejects.toBeDefined();
  });
});

describe('a task that throws before returning a promise', () => {
  it('rejects its own run and frees its slot for the next', async () => {
    const p = pool(1);
    const bad = p.run((() => {
      throw new Error('sync');
    }) as unknown as () => Promise<number>);
    await expect(bad).rejects.toThrow('sync');
    await expect(p.run(async () => 2)).resolves.toBe(2);
  });
});
