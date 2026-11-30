// Mock API: signed in/imports. See ../mock-api.mjs and ../imports.mjs. A job moves three emotes on
// each `importJob` read; one emote fails its download so the failed state shows, already imported
// ones are skipped, and a finished job leaves an `emote.import_finished` notification.
import { ME_ID } from '../config.mjs';
import { NOTES } from '../account.mjs';
import { err } from '../sets.mjs';
import { BTTV_NOTE, JOBS, OFFER, PROVIDERS, state, unavailable } from '../imports.mjs';

const STEP = 3;
const name = (p) => PROVIDERS.find((x) => x.provider === p)?.name ?? p;
const down = (p) => err(`We couldn't reach ${name(p)} right now. Try again in a few minutes.`, 'import_unavailable');
const running = () => JOBS.find((j) => j.state === 'RUNNING');
const count = (j, o) => j.items.filter((i) => i.outcome === o).length;

function jobOut(j) {
  const { queue, ...rest } = j;
  const imported = count(j, 'IMPORTED');
  const skipped = count(j, 'SKIPPED');
  const failed = count(j, 'FAILED');
  return { ...rest, imported, skipped, failed, done: imported + skipped + failed, items: j.items.map((i) => ({ ...i })) };
}

function advance(j) {
  for (const c of j.queue.splice(0, STEP)) {
    if (!c) continue;
    if (c.gone) j.items.push({ externalId: c.externalId, name: c.externalId, outcome: 'SKIPPED', reason: `This emote isn't one of yours on ${name(j.provider)} any more.`, emoteId: null });
    else if (c.alreadyImported) j.items.push({ externalId: c.externalId, name: c.name, outcome: 'SKIPPED', reason: 'Already imported.', emoteId: null });
    else if (c.name === 'spicyOne') j.items.push({ externalId: c.externalId, name: c.name, outcome: 'FAILED', reason: `The picture couldn't be downloaded from ${name(j.provider)}.`, emoteId: null });
    else {
      const emoteId = `01JDIMPORT${String(state.nextEmote++).padStart(16, '0')}`;
      j.items.push({ externalId: c.externalId, name: c.name, outcome: 'IMPORTED', reason: null, emoteId });
      c.alreadyImported = true;
      c.emoteId = emoteId;
      c.checked = false;
    }
  }
  if (!j.queue.length && j.state === 'RUNNING') {
    j.state = 'DONE';
    j.finishedAt = new Date().toISOString();
    NOTES.unshift({ id: `01JD8XIMPORT${String(JOBS.length).padStart(14, '0')}`, kind: 'emote.import_finished', read: false, createdAt: j.finishedAt,
      payload: JSON.stringify({ import_id: j.id, provider: PROVIDERS.find((p) => p.provider === j.provider).key, imported: count(j, 'IMPORTED'), skipped: count(j, 'SKIPPED'), failed: count(j, 'FAILED') }) });
  }
}

export function signedInImports(op, body, v) {
  switch (op) {
    case 'ImportSources':
      return {
        data: {
          importSources: PROVIDERS.map(({ provider, name: n }) => {
            const offer = OFFER[provider];
            const off = unavailable(provider);
            const run = running();
            return {
              provider, name: n, available: !off, reason: off ? 'PROVIDER_UNAVAILABLE' : null,
              message: off ? `We couldn't reach ${n} right now. Try again in a few minutes.` : null,
              importable: off ? 0 : offer.filter((c) => !c.alreadyImported).length,
              alreadyImported: offer.filter((c) => c.alreadyImported).length,
              note: provider === 'BTTV' ? BTTV_NOTE : null,
              runningJobId: run && run.provider === provider ? run.id : null,
            };
          }),
        },
      };
    case 'ImportPreview': {
      if (!OFFER[v.provider]) return err('Unknown provider.', 'bad_request');
      if (unavailable(v.provider)) return down(v.provider);
      return { data: { importPreview: { provider: v.provider, note: v.provider === 'BTTV' ? BTTV_NOTE : null, maxPerImport: 1000, emotes: OFFER[v.provider].map((c) => ({ ...c, tags: [...c.tags], notes: [...c.notes] })) } } };
    }
    case 'StartImport': {
      const { provider, externalIds } = v.input ?? {};
      if (!OFFER[provider]) return err('Unknown provider.', 'bad_request');
      if (unavailable(provider)) return down(provider);
      if (running()) return err('An import of yours is still running. Wait until it finishes to start another.', 'import_running');
      if (externalIds && externalIds.length > 1000) return err('One import takes up to 1000 emotes. Import the rest after it.', 'too_many');
      const offer = OFFER[provider];
      const queue = externalIds
        ? [...new Set(externalIds)].map((id) => offer.find((c) => c.externalId === id) ?? { externalId: id, gone: true })
        : offer.filter((c) => c.checked && !c.alreadyImported);
      const job = { id: `01JDIMPORTJOB${String(state.nextJob++).padStart(13, '0')}`, provider, state: 'RUNNING', total: queue.length, error: null, items: [], createdAt: new Date().toISOString(), finishedAt: null, queue, owner: ME_ID };
      JOBS.push(job);
      if (!queue.length) advance(job);
      const { owner, ...out } = jobOut(job);
      return { data: { startImport: out } };
    }
    case 'ImportJob': {
      const job = JOBS.find((j) => j.id === v.id);
      if (!job) return err('Not found.', 'not_found');
      if (job.state === 'RUNNING') advance(job);
      const { owner, ...out } = jobOut(job);
      return { data: { importJob: out } };
    }
    case 'ImportPromptSeen':
      return { data: { me: { id: ME_ID, importPromptSeen: state.promptSeen } } };
    case 'DismissImportPrompt':
      state.promptSeen = true;
      return { data: { dismissImportPrompt: true } };
    default:
      return null;
  }
}
