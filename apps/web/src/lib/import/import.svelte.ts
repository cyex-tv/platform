// The emote import, open from anywhere (ADR 0043): the sign-up prompt's Import and the profile's
// "Import from other platforms" open the one dialog in the root layout. The run lives here, not in
// the dialog, so closing the dialog doesn't stop it: one import per account runs at a time, so the
// platforms start one after another, each polled until it is done. When a platform finishes while
// the dialog is closed, a toast says so (the `emote.import_finished` notification says it too).
import { gql } from '$lib/api';
import type { ImportJobFieldsFragment, ImportProvider } from '$lib/gql/graphql';
import { IMPORT_JOB, START_IMPORT } from '$lib/queries';
import { notify } from '$lib/tool/notices.svelte';
import { emotes, problem } from './flow';

export type Job = ImportJobFieldsFragment;

/** One platform of a run. */
export type RunPart = {
  provider: ImportProvider;
  name: string;
  /** The ids to send (empty for a job picked up again, which has its own). */
  ids: string[];
  state: 'queued' | 'running' | 'done' | 'failed';
  job: Job | null;
  error: string | null;
};

/** `agreed`: the person said yes to being looked up on the other platforms (until the page loads again); nothing is asked there before. */
export const importFlow = $state<{ open: boolean; parts: RunPart[]; running: boolean; agreed: boolean }>({ open: false, parts: [], running: false, agreed: false });

/** Opens the dialog, which asks before it looks anyone up unless they `agreed` just now. */
export function openImport(agreed = false) {
  if (agreed) importFlow.agreed = true;
  importFlow.open = true;
}
export function closeImport() {
  importFlow.open = false;
}

/** How often a running job is read, and how to wait (tests make it instant). */
export const timing = { every: 1500, wait: (ms: number) => new Promise<void>((r) => setTimeout(r, ms)) };

/** Reads the job until it stops; the part shows each step. */
async function follow(part: RunPart) {
  while (part.job && part.job.state === 'RUNNING') {
    await timing.wait(timing.every);
    try {
      part.job = (await gql(IMPORT_JOB, { id: part.job.id })).importJob;
    } catch (e) {
      // One missed read isn't the end: try again next round, but give up on a job that is gone.
      if (problem(e).code === 'not_found') {
        part.state = 'failed';
        part.error = 'This import can’t be found any more.';
        return;
      }
    }
  }
  if (!part.job) return;
  part.state = part.job.state === 'DONE' ? 'done' : 'failed';
  part.error = part.job.state === 'FAILED' ? (part.job.error ?? 'The import stopped.') : null;
  if (!importFlow.open) {
    const j = part.job;
    notify(part.state === 'done' ? `Your import from ${part.name} is done: ${emotes(j.imported)} came in.` : `Your import from ${part.name} stopped: ${part.error}`, part.state === 'failed', {
      action: { label: 'Show', href: () => '/me' },
    });
  }
}

async function go(parts: RunPart[]) {
  importFlow.running = true;
  try {
    for (const part of parts) {
      if (part.state !== 'queued' && part.state !== 'running') continue;
      if (!part.job) {
        try {
          part.state = 'running';
          part.job = (await gql(START_IMPORT, { input: { provider: part.provider, externalIds: part.ids } })).startImport;
        } catch (e) {
          part.state = 'failed';
          part.error = problem(e).text;
          continue;
        }
      }
      part.state = 'running';
      await follow(part);
    }
  } finally {
    importFlow.running = false;
  }
}

/** Starts the platforms one after another. `resume` is a job already running (from `runningJobId`). */
export function startRun(list: { provider: ImportProvider; name: string; ids: string[] }[], resume?: { provider: ImportProvider; name: string; job: Job }) {
  // A second start while a run is in flight (a double click) does nothing: it would restart the parts.
  if (importFlow.running) return Promise.resolve();
  const parts: RunPart[] = [];
  if (resume) parts.push({ provider: resume.provider, name: resume.name, ids: [], state: 'running', job: resume.job, error: null });
  for (const p of list) parts.push({ ...p, state: 'queued', job: null, error: null });
  importFlow.parts = parts;
  // Work on the reactive copies, so every step shows.
  return go(importFlow.parts);
}

/** Picks up a job that is still running (the dialog opened again, or another tab started it). */
export async function resumeRun(provider: ImportProvider, name: string, id: string) {
  const job = (await gql(IMPORT_JOB, { id })).importJob;
  return startRun([], { provider, name, job });
}

/** The run is over (every part done or failed): the dialog can start a new one. */
export const finished = () => importFlow.parts.length > 0 && importFlow.parts.every((p) => p.state === 'done' || p.state === 'failed');

export function resetRun() {
  if (!importFlow.running) importFlow.parts = [];
}
