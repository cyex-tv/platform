import { createHash } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { visitorBuckets } from './visitor';

// Only called after checking public access and current metadata. Fixed slots keep
// storage bounded across restarts. Collisions cost a miss, never a different card.
// The Docker image provides the private directory. Read-only installs just use RAM.
export function cardStore(directory: string, now = Date.now, busy = () => process.memoryUsage().rss > 165 * 1024 * 1024) {
  let credit = 4;
  let last = now();
  const visitors = visitorBuckets(3, 12_000, now);
  return async (signature: string, visitor: string, render: () => Promise<Buffer>) => {
    const hash = createHash('sha256').update(signature).digest();
    const path = join(directory, String(hash[0] % 64));
    const file = await readFile(path).catch(() => null);
    if (file && file.length > 44 && file.subarray(0, 32).equals(hash) &&
        now() - file.readDoubleLE(32) < 3_600_000 && file.readUInt32LE(40) === file.length - 44) {
      return file.subarray(44);
    }

    // Limit cold rendering independently from inexpensive metadata revalidation: for everyone
    // together, and at half that rate for one visitor.
    const time = now();
    credit = Math.min(4, credit + Math.max(0, time - last) / 6000);
    last = time;
    if (credit < 1 || busy() || !visitors(visitor)) throw new Error('Preview busy');
    credit--;
    const image = await render();
    const header = Buffer.alloc(44);
    hash.copy(header);
    header.writeDoubleLE(now(), 32);
    header.writeUInt32LE(image.length, 40);
    await writeFile(path, Buffer.concat([header, image])).catch(() => {});
    return image;
  };
}

export const reuse = cardStore('.card-cache');
