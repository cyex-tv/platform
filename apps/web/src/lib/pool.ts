// A small queue for many requests at once: at most `limit` run together, the rest wait their turn
// in order. `abort()` drops everything waiting and cancels what is running (a page's list of
// per-row requests, when the page is left or the list changes).
export type Pool = {
  /** Runs `task` when a slot is free. Rejects with an AbortError if the pool is aborted first. */
  run<T>(task: (signal: AbortSignal) => Promise<T>): Promise<T>;
  abort(): void;
};

export function pool(limit = 4): Pool {
  const ctl = new AbortController();
  const waiting: (() => void)[] = [];
  let active = 0;

  const next = () => {
    while (active < limit && waiting.length) waiting.shift()!();
  };

  return {
    run<T>(task: (signal: AbortSignal) => Promise<T>): Promise<T> {
      const { signal } = ctl;
      if (signal.aborted) return Promise.reject(signal.reason);
      return new Promise<T>((resolve, reject) => {
        const start = () => {
          if (signal.aborted) return reject(signal.reason);
          active++;
          // A task that throws before returning a promise still frees its slot.
          Promise.resolve()
            .then(() => task(signal))
            .then(resolve, reject)
            .finally(() => {
              active--;
              next();
            });
        };
        waiting.push(start);
        next();
      });
    },
    abort() {
      ctl.abort();
      // The queued ones never start: they settle as aborted.
      for (const start of waiting.splice(0)) start();
    },
  };
}
