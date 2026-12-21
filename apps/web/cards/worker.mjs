import { media } from './media.mjs';
import { compose } from './render.mjs';

const chunks = [];
for await (const chunk of process.stdin) chunks.push(chunk);
const { card, cdn } = JSON.parse(Buffer.concat(chunks).toString('utf8'));
process.stdout.write(await compose(card, await media(card, cdn)));
