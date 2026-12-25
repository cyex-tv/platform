<script lang="ts">
  // The paint studio: make a cyex.tv name paint, gradient or animated, see it on names and in
  // chat, and save it to cyex.tv. Works without a backend too (import, export, download).
  //   <PaintStudio backend={apiBackend()} paintId={id} onsaved={(s) => goto(...)} />
  import PictureEditor from './ui/PictureEditor.svelte';
  import { EDITOR_ACCEPT } from '$lib/editor/sniff';
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import './studio.css';
  import type { AnimDoc, Engine } from './engine/index.js';
  import { cachePictures, recallProject, rememberProject } from './anim';
  import type { SavedPaint, StudioBackend, UploadState } from './backend';
  import { paintCss, paintStyleText } from './css';
  import { blankPaint, checkPicture, clonePaint, fmtBytes, LIMITS, validatePaint, type Issue, type StudioPaint } from './format';
  import { engineShadows, exportCyex, exportPaint, importPaint, projectDoc, toEngineShadows } from './interop';
  import { createRenderer, Cancelled, type Format } from './render';
  import { EXT, MIME } from './render-job';
  import AnimEditor from './ui/AnimEditor.svelte';
  import Colour from './ui/Colour.svelte';
  import Generator from './ui/Generator.svelte';
  import { generatedShadows, type Generated } from './generator';
  import { animationOf } from '$lib/cosmetics/upload';
  import { avifInfo, readBytes, typedPicture, untyped } from '$lib/picture-file';
  import { checkAvif } from '$lib/avif-support';
  import Glyph from './ui/Glyph.svelte';
  import Preview from './ui/Preview.svelte';
  import LeaveGuard from '$lib/tool/LeaveGuard.svelte';
  import Seg from './ui/Seg.svelte';
  import Shadows from './ui/Shadows.svelte';
  import StaticEditor from './ui/StaticEditor.svelte';

  type Props = {
    backend?: StudioBackend | null;
    /** Open this cyex.tv paint on load. */
    paintId?: string | null;
    onsaved?: (saved: SavedPaint) => void;
  };
  let { backend = null, paintId = null, onsaved }: Props = $props();

  type Mode = 'static' | 'animated';
  // The tabs: the two manual editors, and the generator that can hand them a paint.
  type Tab = Mode | 'generator';
  type Source = 'build' | 'file' | 'existing';

  let paint = $state<StudioPaint>(blankPaint());
  // The saved paint a save updates: only one that was opened (from the paints list or Open). A paint
  // made here is saved as new, and what is done after that is the next new paint.
  let savedId = $state<string | null>(null);
  // The generated paint on show in the generator; saving from that tab saves it.
  let shownGenerated = $state<Generated | null>(null);
  let confirmSave = $state(false);
  let mode = $state<Mode>('static');
  let tab = $state<Tab>('static');
  // the generator stays mounted once opened, so its history survives a trip to an editor
  let genOpened = $state(false);
  let gradientKind = $state<'LINEAR_GRADIENT' | 'RADIAL_GRADIENT'>('LINEAR_GRADIENT');
  let source = $state<Source>('build');
  let PL = $state.raw<Engine | null>(null);
  let doc = $state<AnimDoc | null>(null);
  let previewName = $state('');
  let reduced = $state(false);
  let playing = $state(true);
  let status = $state<{ text: string; bad?: boolean; progress?: number } | null>(null);
  let busy = $state(false);
  let barH = $state(84);
  let warnings = $state<string[]>([]);
  // the layer or effect picked in the animated builder (the list and its settings sit apart)
  let sel = $state<{ kind: 'layer' | 'effect'; id: string } | null>(null);

  // animated previews: the latest render (APNG) and its first frame
  let stillUrl = $state<string | null>(null);
  let animUrl = $state<string | null>(null);
  let renderProgress = $state<number | null>(null);
  let renderError = $state<string | null>(null);
  // the saved picture of an existing image paint, and a picked file
  let existingStill = $state<string | null>(null);
  let picked = $state<{ file: File; url: string; still: string | null; width: number; height: number } | null>(null);
  let editing = $state.raw<File | null>(null);
  async function applyPicture(file: File) {
    await setTab('animated');
    source = 'file';
    await pickFile(file);
  }
  let pickError = $state<string[]>([]);
  let format = $state<Format>('webp');
  let made = $state<{ blob: Blob; url: string; key: string } | null>(null);

  // Unsaved changes: a snapshot of what the studio holds is taken when it opens clean, after a
  // paint is opened and after a save; any difference is unsaved work (LeaveGuard asks before it goes).
  // One copy of each embedded image for the entire undo stack. Project downloads
  // still include the source bytes so another browser can reopen the layers.
  const sources: string[] = [];
  const sourceIds = new Map<string, number>();
  function compact(value: unknown) {
    return JSON.stringify(value, (key, v) => {
      if (key !== 'src' || typeof v !== 'string' || !v.startsWith('data:image/')) return v;
      if (!sourceIds.has(v)) sourceIds.set(v, sources.push(v) - 1);
      return sourceIds.get(v);
    });
  }
  const unpack = (text: string) => JSON.parse(text, (key, v) =>
    key === 'src' && typeof v === 'number' ? sources[v] : v);
  const signature = $derived(compact([paint, mode, source, mode === 'animated' ? doc : null, picked?.url ?? null]));
  let clean = $state<string | null>(null);
  const dirty = $derived(clean !== null && signature !== clean);
  // Edited: changed by hand since the editor's paint was started, opened, saved or handed over by
  // the generator. Switching between the static and animated editor on an untouched paint isn't
  // an edit. Only an edited paint makes "Open in editor" ask before replacing it.
  // The name isn't part of that: naming a paint before generating one isn't work to lose.
  const look = $derived(compact([{ ...paint, name: '' }, mode, source, mode === 'animated' ? doc : null, picked?.url ?? null]));
  let base = $state<string | null>(null);
  const edited = $derived(base !== null && look !== base);
  const markBase = () => (base = look);
  const markClean = () => {
    clean = signature;
    base = look;
  };

  const preview = createRenderer();
  const output = createRenderer();
  const urls = new Set<string>();
  const keep = (blob: Blob) => {
    const u = URL.createObjectURL(blob);
    urls.add(u);
    return u;
  };
  const drop = (u: string | null) => {
    if (u && urls.has(u)) {
      URL.revokeObjectURL(u);
      urls.delete(u);
    }
  };

  onMount(() => {
    const mq = matchMedia('(prefers-reduced-motion: reduce)');
    reduced = mq.matches;
    playing = !mq.matches;
    const on = () => {
      reduced = mq.matches;
      if (mq.matches) playing = false;
    };
    mq.addEventListener('change', on);
    if (backend && paintId) void openById(paintId);
    else markClean();
    return () => mq.removeEventListener('change', on);
  });
  onDestroy(() => {
    if (PL) PL.imageCache = {};
    preview.dispose();
    output.dispose();
    for (const u of urls) URL.revokeObjectURL(u);
  });

  async function engine(): Promise<Engine> {
    if (!PL) PL = (await import('./engine/index.js')).default;
    return PL;
  }

  // ---- mode ----

  async function setTab(t: Tab) {
    if (t === 'generator') {
      tab = t;
      genOpened = true;
      void engine();
      return;
    }
    await setMode(t);
    tab = t;
  }

  async function setMode(m: Mode) {
    if (m === mode) return;
    const wasClean = !dirty;
    const wasUntouched = !edited;
    if (m === 'animated') {
      if (paint.kind !== 'IMAGE') gradientKind = paint.kind;
      paint.kind = 'IMAGE';
      const E = await engine();
      if (!doc) doc = E.Engine.sanitizeDoc(E.ANIM_PRESETS[0]()).doc;
    } else {
      paint.kind = gradientKind;
      if (paint.stops.length < 2) paint.stops = blankPaint().stops;
    }
    mode = m;
    // the other editor's starting point isn't a change made by hand
    await tick();
    if (wasClean) markClean();
    else if (wasUntouched) markBase();
  }

  // Opening or importing a paint switches the editor; the tab follows (the generator stays put).
  $effect(() => {
    const m = mode;
    untrack(() => {
      if (tab !== 'generator') tab = m;
    });
  });

  // ---- the paint being checked: an animated build gets its picture when it's saved ----

  const issues = $derived.by<Issue[]>(() => {
    const p = paint.kind === 'IMAGE' && source !== 'existing' ? { ...paint, image: { id: 'pending', url: 'pending' } } : paint;
    const out = validatePaint(p);
    if (mode === 'animated' && source === 'build' && doc && !doc.layers.some((l) => l.visible)) out.push({ field: 'image', message: 'Add a layer or start from a preset to build a picture.' });
    if (mode === 'animated' && source === 'existing' && !paint.image?.id) out.push({ field: 'image', message: 'This picture hasn’t been uploaded to cyex.tv yet. Upload a file or build one here.' });
    if (mode === 'animated' && source === 'file' && !picked) out.push({ field: 'image', message: 'Choose a picture file.' });
    if (mode === 'animated' && source === 'file' && pickError.length) out.push(...pickError.map((message) => ({ field: 'image' as const, message })));
    return out;
  });
  const nameIssue = $derived(issues.find((i) => i.field === 'name')?.message ?? null);
  // An empty name is not an error while the form is fresh; once a save was tried it is, and the field says so.
  let triedSave = $state(false);
  const nameShown = $derived(!!nameIssue && (!!paint.name || triedSave));
  const nameLength = $derived([...paint.name.trim()].length);

  // ---- live animated preview (in the worker, debounced) ----

  $effect(() => {
    if (mode !== 'animated' || source !== 'build' || !doc || !PL) return;
    const snapshot = compact(doc);
    const timer = setTimeout(() => untrack(() => void renderPreview(unpack(snapshot))), 180);
    return () => clearTimeout(timer);
  });

  async function renderPreview(d: AnimDoc) {
    renderError = null;
    renderProgress = 0;
    try {
      const r = await preview.render(d, {
        format: 'apng',
        onStill: (b) => {
          drop(stillUrl);
          stillUrl = keep(b);
        },
        onProgress: (done, total) => (renderProgress = done / total),
      });
      drop(animUrl);
      animUrl = keep(r.blob);
      renderProgress = null;
    } catch (e) {
      if (e instanceof Cancelled) return;
      renderProgress = null;
      renderError = (e as Error).message || 'Couldn’t render preview.';
    }
  }

  const previewImage = $derived.by(() => {
    if (mode !== 'animated') return null;
    if (source === 'build') return playing ? (animUrl ?? stillUrl) : stillUrl;
    if (source === 'file') return picked ? (playing ? picked.url : (picked.still ?? picked.url)) : null;
    return playing ? paint.image?.url ?? null : (existingStill ?? paint.image?.url ?? null);
  });

  // ---- undo and redo ----
  // Every change to the paint, its editor and the animated build is a step; changes made within a
  // moment of each other (a slider drag, typing a hex code) are one step. Opening a paint starts over.

  const HISTORY_STEPS = 100;
  const stateNow = () => compact({ paint, mode, source, gradientKind, doc });
  let past: string[] = [];
  let future: string[] = [];
  let lastState: string | null = null;
  let restoring = false;
  let settle: ReturnType<typeof setTimeout> | undefined;
  let canUndo = $state(false);
  let canRedo = $state(false);
  const flags = () => ((canUndo = past.length > 0), (canRedo = future.length > 0));
  /** Records what is on screen now as a step, if it changed since the last one. */
  function commitStep() {
    clearTimeout(settle);
    const now = stateNow();
    if (lastState !== null && now !== lastState) {
      past.push(lastState);
      if (past.length > HISTORY_STEPS) past.shift();
      future = [];
    }
    lastState = now;
    flags();
  }
  $effect(() => {
    stateNow(); // tracks every part of the state
    if (restoring) {
      restoring = false;
      lastState = untrack(stateNow);
      return;
    }
    clearTimeout(settle);
    settle = setTimeout(() => untrack(commitStep), 350);
  });
  function restoreState(text: string) {
    const o = unpack(text);
    restoring = true;
    paint = o.paint;
    mode = o.mode;
    source = o.source;
    gradientKind = o.gradientKind;
    if (o.doc) doc = o.doc;
    sel = null;
    if (tab !== 'generator') tab = mode;
  }
  function undo() {
    commitStep();
    if (!past.length) return;
    future.push(lastState!);
    lastState = past.pop()!;
    restoreState(lastState);
    flags();
  }
  function redo() {
    commitStep();
    if (!future.length) return;
    past.push(lastState!);
    lastState = future.pop()!;
    restoreState(lastState);
    flags();
  }
  /** Forgets every step (a paint was opened). */
  function resetSteps() {
    clearTimeout(settle);
    past = [];
    future = [];
    lastState = null;
    flags();
  }
  onDestroy(() => clearTimeout(settle));

  // ---- picture file ----

  // A file that can't be used leaves no earlier picture (or its size) standing for what was chosen.
  function clearPicked() {
    if (!picked) return;
    drop(picked.url);
    drop(picked.still);
    picked = null;
  }

  let pickAttempt = 0;
  async function pickFile(file: File | undefined) {
    const attempt = ++pickAttempt;
    pickError = [];
    if (!file) return;
    if (file.type.startsWith('video/') || /\.(mp4|mov|webm|m4v)$/i.test(file.name)) {
      editing = file;
      return;
    }
    if (untyped(file)) {
      file = await typedPicture(file);
      if (attempt !== pickAttempt) return;
    }
    if (!['image/gif', 'image/png', 'image/apng', 'image/webp', 'image/avif', 'image/jpeg'].includes(file.type)) {
      clearPicked();
      pickError = ['Choose a GIF, PNG, APNG, JPEG, WebP or AVIF file.'];
      return;
    }
    const avif = file.type === 'image/avif';
    if (avif && file.size > LIMITS.imageMaxBytes) {
      editing = file;
      return;
    }
    try {
      const bytes = await readBytes(file);
      const anim = animationOf(bytes);
      // An AVIF's header says the size as the server checks it (crop and turn), so it wins.
      const info = avif ? avifInfo(bytes) : null;
      if (attempt !== pickAttempt) return;
      if (info && (info.width > 4096 || info.height > 4096)) {
        editing = file;
        return;
      }
      let bmp: ImageBitmap;
      try {
        bmp = await createImageBitmap(file);
      } catch (err) {
        // A browser that decodes AVIF has just found this one broken.
        if (!avif || (await checkAvif())) throw err;
        // This one can't decode any: check what its header says, the server has the last word.
        if (attempt !== pickAttempt) return;
        clearPicked();
        picked = { file, url: keep(file), still: null, width: info?.width ?? 0, height: info?.height ?? 0 };
        pickError = info ? checkPicture({ bytes: file.size, width: info.width, height: info.height, ...anim }) : [];
        return;
      }
      if (attempt !== pickAttempt) { bmp.close(); return; }
      const { width, height } = info ?? bmp;
      if (width > 4096 || height > 4096) {
        bmp.close();
        editing = file;
        return;
      }
      const cv = document.createElement('canvas');
      cv.width = bmp.width;
      cv.height = bmp.height;
      cv.getContext('2d')!.drawImage(bmp, 0, 0);
      const stillBlob = await new Promise<Blob | null>((r) => cv.toBlob(r, 'image/png'));
      if (attempt !== pickAttempt) { bmp.close(); return; }
      if (picked) {
        drop(picked.url);
        drop(picked.still);
      }
      picked = { file, url: keep(file), still: stillBlob ? keep(stillBlob) : null, width, height };
      pickError = checkPicture({ bytes: file.size, width, height, ...anim });
      bmp.close();
    } catch {
      if (attempt !== pickAttempt) return;
      clearPicked();
      pickError = ['Couldn’t read that picture. Try another file.'];
    }
  }

  // ---- making the output file ----

  async function makeFile(): Promise<{ blob: Blob; url: string }> {
    if (!doc) throw new Error('Nothing to render.');
    const key = compact(doc) + format;
    if (made?.key === key) return made;
    status = { text: 'Rendering…', progress: 0 };
    const r = await output.render($state.snapshot(doc) as AnimDoc, { format, onProgress: (d, t) => (status = { text: `Rendering frame ${d} of ${t}…`, progress: d / t }) });
    if (made) drop(made.url);
    made = { blob: r.blob, url: keep(r.blob), key };
    const problems = checkPicture({ bytes: r.blob.size, width: r.width, height: r.height, frames: r.frames, durationMs: (doc.duration ?? 0) * 1000 });
    status = problems.length ? { text: problems.join(' '), bad: true } : { text: `Rendered ${format.toUpperCase()} (${fmtBytes(r.blob.size)}).` };
    return made;
  }

  async function download() {
    try {
      busy = true;
      const f = await makeFile();
      save(f.blob, `${slug(paint.name || 'paint')}.${EXT[format]}`);
    } catch (e) {
      if (!(e instanceof Cancelled)) status = { text: (e as Error).message || 'Couldn’t render the file. Try again.', bad: true };
    } finally {
      busy = false;
    }
  }
  const slug = (s: string) => s.trim().toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'paint';
  function save(blob: Blob, name: string) {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  }

  // ---- saving to cyex.tv ----

  async function saveToCyex() {
    if (!backend || busy) return;
    // In the generator, Save means the paint on show there, not what an editor holds. Work done by
    // hand in an editor would be replaced by it, so that takes a second press.
    if (tab === 'generator' && shownGenerated) {
      if (edited && !confirmSave) {
        confirmSave = true;
        status = { text: 'The editor has changes you made. Saving the generated paint replaces them: press Save again to go on.', bad: true };
        return;
      }
      confirmSave = false;
      await adoptGenerated(shownGenerated);
      await tick();
    }
    if (issues.length) {
      triedSave = true;
      status = { text: 'Fix the highlighted fields first.', bad: true };
      return;
    }
    busy = true;
    const steps: Record<UploadState, string> = { uploading: 'Uploading picture…', processing: 'Processing picture…', ready: 'Picture ready.' };
    try {
      const p = clonePaint($state.snapshot(paint) as StudioPaint);
      if (mode === 'animated' && source !== 'existing') {
        let file: File;
        if (source === 'build') {
          const f = await makeFile();
          const problems = checkPicture({ bytes: f.blob.size, width: doc!.width, height: doc!.height });
          if (problems.length) throw new Error(problems.join(' '));
          file = new File([f.blob], `${slug(p.name)}.${EXT[format]}`, { type: MIME[format] });
        } else file = picked!.file;
        const pic = await backend.uploadPicture(file, (s) => (status = { text: steps[s] }));
        p.image = { id: pic.id, url: pic.url };
        existingStill = pic.still;
      }
      status = { text: 'Saving…' };
      const updated = savedId !== null;
      const saved = await backend.save(p, savedId);
      if (mode === 'animated' && source === 'build' && doc) {
        if (!rememberProject(saved.id, $state.snapshot(doc) as AnimDoc)) {
          rememberProject(saved.id, null);
          warnings = ['Your paint was saved, but this browser couldn’t keep its layers. Download the project to edit them again.'];
        }
      } else if (source === 'file' || mode === 'static') {
        rememberProject(saved.id, null);
      }
      paint.image = saved.paint.image;
      if (mode === 'animated') {
        // the uploaded picture is now the paint's; further edits upload a new one
        if (source === 'file') source = 'existing';
      }
      if (updated) status = { text: `Saved “${saved.paint.name}” to cyex.tv.` };
      else {
        // A new paint is done once saved: what follows is the next one, under a name of its own.
        paint.name = '';
        triedSave = false;
        status = { text: `Saved “${saved.paint.name}” to cyex.tv. What you do now is a new paint.` };
      }
      markClean();
      onsaved?.(saved);
    } catch (e) {
      if (!(e instanceof Cancelled)) {
        // An AVIF within the byte limit can still be too much to process: the editor makes it smaller.
        const heavy = (e as { code?: string }).code === 'too_large' && source === 'file' && picked?.file.type === 'image/avif';
        status = { text: ((e as Error).message || 'Couldn’t save. Try again.') + (heavy ? ' Use Edit picture to make it smaller.' : ''), bad: true };
      }
    } finally {
      busy = false;
    }
  }

  // ---- opening ----

  let openDialog: HTMLDialogElement;
  let list = $state<SavedPaint[] | null>(null);
  let listError = $state<string | null>(null);
  async function showOpen() {
    if (!backend) return;
    openDialog.showModal();
    list = null;
    listError = null;
    try {
      list = await backend.listPaints();
    } catch (e) {
      listError = (e as Error).message || 'Couldn’t load paints.';
    }
  }
  async function openById(id: string) {
    if (!backend) return;
    status = { text: 'Opening…' };
    try {
      const all = await backend.listPaints();
      const found = all.find((p) => p.id === id);
      if (!found) {
        status = { text: 'This paint no longer exists.', bad: true };
        return;
      }
      await load(found);
      markClean();
      status = null;
    } catch (e) {
      status = { text: (e as Error).message || 'Couldn’t open this paint.', bad: true };
    }
  }
  async function load(s: SavedPaint) {
    openDialog?.close();
    resetSteps();
    savedId = s.id;
    paint = clonePaint(s.paint);
    warnings = [];
    if (s.paint.kind === 'IMAGE') {
      const E = await engine();
      const kept = recallProject(s.id);
      if (kept) {
        const d = E.Engine.sanitizeDoc(kept).doc;
        try {
          await cachePictures(E, d);
          doc = d;
          source = 'build';
        } catch {
          warnings = ['Some local layers couldn’t be opened. Showing the saved picture instead.'];
          source = 'existing';
        }
      } else {
        doc = doc ?? E.Engine.sanitizeDoc(E.ANIM_PRESETS[0]()).doc;
        source = 'existing';
      }
      existingStill = s.still;
      mode = 'animated';
    } else {
      gradientKind = s.paint.kind as typeof gradientKind;
      mode = 'static';
    }
    tab = mode;
  }

  // ---- import and export ----

  let importDialog: HTMLDialogElement;
  let importText = $state('');
  let importError = $state<string | null>(null);
  async function runImport(text: string) {
    importError = null;
    let json: unknown;
    try {
      json = JSON.parse(text);
    } catch {
      importError = 'That isn’t valid JSON. Make sure you copied all of it.';
      return;
    }
    try {
      const pdoc = projectDoc(json);
      if (pdoc) {
        const E = await engine();
        const { doc: d, dropped } = E.Engine.sanitizeDoc(pdoc);
        await cachePictures(E, d);
        doc = d;
        paint.kind = 'IMAGE';
        paint.shadows = engineShadows(d.shadows);
        if (!paint.name) paint.name = [...d.name].slice(0, LIMITS.nameMax).join('');
        source = 'build';
        mode = 'animated';
        warnings = dropped ? [`Skipped ${dropped} unsupported layers or effects.`] : [];
      } else {
        const r = importPaint(json);
        const keepId = savedId;
        paint = r.paint;
        savedId = keepId;
        warnings = r.warnings;
        if (r.paint.kind === 'IMAGE') {
          await engine();
          source = 'existing';
          existingStill = null;
          mode = 'animated';
        } else {
          gradientKind = r.paint.kind as typeof gradientKind;
          mode = 'static';
        }
      }
      importDialog.close();
      tab = mode;
      await tick();
      markBase();
      status = { text: warnings.length ? 'Imported with adjustments (see notes below).' : 'Imported.' };
    } catch (e) {
      importError = (e as Error).message || 'Couldn’t read that paint.';
    }
  }
  async function importFile(f: File | undefined) {
    if (!f) return;
    if (f.type === 'application/json' || /\.json$/i.test(f.name)) await runImport(await f.text());
    else {
      importDialog.close();
      editing = f;
    }
  }

  let exportTab = $state<'cyex' | 'int' | 'css'>('cyex');
  const exported = $derived(exportTab === 'cyex' ? exportCyex(paint) : exportTab === 'int' ? exportPaint(paint) : paintCss(paint));
  let copied = $state(false);
  async function copy() {
    try {
      await navigator.clipboard.writeText(exported);
      copied = true;
      setTimeout(() => (copied = false), 1600);
    } catch {
      status = { text: 'Couldn’t copy. Select the text and copy it manually.', bad: true };
    }
  }
  function downloadProject() {
    if (!doc) return;
    const d = { ...($state.snapshot(doc) as AnimDoc), name: paint.name || doc.name, shadows: toEngineShadows(paint.shadows) };
    save(new Blob([JSON.stringify({ cyexPaintProject: 1, doc: d })], { type: 'application/json' }), `${slug(paint.name)}.cyexpaint.json`);
  }

  // ---- a paint from the generator, opened in its editor ----

  async function openGenerated(g: Generated) {
    status = null;
    await adoptGenerated(g);
    tab = mode;
    await tick();
    markBase();
    status = { text: `Opened the generated paint (seed ${g.seed}) in the ${mode} editor.` };
  }

  /** Makes the generated paint the studio's paint (its name stays), without leaving the tab on show. */
  async function adoptGenerated(g: Generated) {
    warnings = [];
    if (g.type === 'static') {
      const { kind, angle, repeat, shape, stops, shadows, color } = g.look;
      Object.assign(paint, { kind, angle, repeat, shape, stops: stops.map((x) => ({ ...x })), shadows: shadows.map((x) => ({ ...x })), color: paint.color == null ? null : color });
      gradientKind = kind;
      mode = 'static';
    } else {
      const E = await engine();
      doc = E.Engine.sanitizeDoc(structuredClone($state.snapshot(g.doc))).doc;
      sel = null;
      paint.kind = 'IMAGE';
      paint.shadows = generatedShadows(g);
      if (paint.color != null) paint.color = g.colour;
      source = 'build';
      mode = 'animated';
    }
  }

  function onkey(e: KeyboardEvent) {
    if (editing || document.querySelector('dialog.picture-editor[open]')) return;
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    const k = e.key.toLowerCase();
    if (k === 's' && backend) {
      e.preventDefault();
      void saveToCyex();
      return;
    }
    // Undo and redo, except where a text field has its own (typing in a name or a hex code).
    if (k !== 'z' && k !== 'y') return;
    if (tab === 'generator' || document.querySelector('dialog[open]')) return;
    const t = e.target as HTMLElement | null;
    if (t?.closest('textarea, [contenteditable=""], [contenteditable="true"]') || (t instanceof HTMLInputElement && !['range', 'checkbox', 'radio', 'color', 'button'].includes(t.type))) return;
    e.preventDefault();
    if (k === 'y' || e.shiftKey) redo();
    else undo();
  }
</script>

<svelte:window onkeydown={onkey} />
{#if editing}
  <PictureEditor file={editing} apply={applyPicture} cancel={() => editing = null} />
{/if}
<LeaveGuard {dirty} what="your changes to this paint" />

<div class="ps" style:--ps-bar-h="{barH}px">
  <div class="ps-savebar" bind:offsetHeight={barH}>
    <div class="ps-field ps-name">
      <label for="ps-name">Paint name <span class="ps-count" class:ps-count-bad={nameLength > LIMITS.nameMax}>{nameLength} of {LIMITS.nameMax}</span></label>
      <input id="ps-name" class="ps-text" type="text" autocomplete="off" spellcheck="false" placeholder="Sunset Strip" bind:value={paint.name} aria-invalid={nameShown ? 'true' : undefined} aria-describedby="ps-name-m" />
    </div>
    <div class="ui-actions">
      {#if tab !== 'generator'}
        <span class="ps-undo">
          <button type="button" class="ui-icon" aria-label="Undo" title="Undo (Ctrl+Z)" aria-keyshortcuts="Control+Z" disabled={!canUndo} onclick={undo}><Glyph name="undo" /></button>
          <button type="button" class="ui-icon" aria-label="Redo" title="Redo (Ctrl+Shift+Z)" aria-keyshortcuts="Control+Shift+Z Control+Y" disabled={!canRedo} onclick={redo}><Glyph name="redo" /></button>
        </span>
      {/if}
      <button type="button" class="ui-btn secondary small" onclick={() => (importText = '', importError = null, importDialog.showModal())}><Glyph name="upload" /> Import</button>
      {#if backend}
        <button type="button" class="ui-btn secondary small" onclick={showOpen}><Glyph name="folder" /> Open</button>
        <button type="button" class="ui-btn primary small" disabled={busy} onclick={saveToCyex} aria-describedby="ps-status">{savedId ? 'Save' : 'Save to cyex.tv'}</button>
      {/if}
    </div>
    <p id="ps-name-m" class="ps-sub {nameShown ? 'ps-msg' : 'ps-hint'}">{nameShown ? nameIssue : savedId ? 'Editing a saved paint. Saving updates it.' : tab === 'generator' ? 'New paint. Saving here saves the generated paint shown below.' : 'New paint. Paint names must be unique on cyex.tv.'}</p>
    <div class="ps-status" class:bad={status?.bad} id="ps-status" role="status" aria-live="polite">
      {#if status}
        <span>{status.text}</span>
        {#if status.progress != null}<span class="ps-progress" aria-hidden="true"><span style:transform="scaleX({Math.round(status.progress * 100) / 100})"></span></span>{/if}
      {/if}
    </div>
  </div>
  {#if warnings.length}
    <div class="ps-panel" role="note">
      <div class="ps-body">
        <strong>Paint notes</strong>
        <ul class="ps-issues" style:color="var(--muted)">{#each warnings as w (w)}<li>{w}</li>{/each}</ul>
        <div><button type="button" class="ui-btn ghost small" onclick={() => (warnings = [])}>Dismiss</button></div>
      </div>
    </div>
  {/if}


  <div class="ps-tabs">
    <Seg
      label="Paint creator"
      value={tab}
      onchange={setTab}
      options={[
        { value: 'static', label: 'Static', icon: 'palette' },
        { value: 'animated', label: 'Animated', icon: 'image' },
        { value: 'generator', label: 'Paint generator', icon: 'sparkles' },
      ]}
    />
  </div>

  {#if genOpened}
    <div hidden={tab !== 'generator'}>
      <Generator {PL} active={tab === 'generator'} {reduced} store={backend?.loadHistory && backend.saveHistory ? { load: () => backend!.loadHistory!(), save: (j) => backend!.saveHistory!(j) } : null} name={previewName} onname={(n) => (previewName = n)} edited={edited} onopen={openGenerated} onshown={(g) => ((shownGenerated = g), (confirmSave = false))} />
    </div>
  {/if}

  <div class="ps-layout" hidden={tab === 'generator'}>
    <div class="ps-controls">
      {#if mode === 'static'}
        <StaticEditor part="lib" {paint} {issues} onchange={(patch) => Object.assign(paint, patch)} />
      {:else}
        <section class="ps-panel" aria-labelledby="ps-src-h">
          <header><h2 id="ps-src-h">Picture</h2></header>
          <div class="ps-body">
            <Seg
              label="Picture source"
              value={source}
              onchange={(v) => (source = v)}
              options={[
                { value: 'build', label: 'Build here', icon: 'brush' },
                { value: 'file', label: 'Upload file', icon: 'upload' },
                ...(paint.image?.url ? [{ value: 'existing' as const, label: 'Keep the saved one' }] : []),
              ]}
            />
            {#if source === 'file'}
              <div class="ps-field">
                <label for="ps-file">GIF, PNG, APNG, JPEG, WebP or AVIF</label>
                <input id="ps-file" type="file" accept={EDITOR_ACCEPT} onchange={(e) => { const f = e.currentTarget.files?.[0]; e.currentTarget.value = ''; pickFile(f); }} />
                <div class="ps-picked">
                  <p class="ps-hint">{#if picked}{#if picked.width}{picked.width} × {picked.height} px,{' '}{/if}{fmtBytes(picked.file.size)}{/if}</p>
                  <button type="button" class="ui-btn secondary small" style:visibility={picked ? undefined : 'hidden'} onclick={() => editing = picked?.file ?? null}>Edit picture</button>
                </div>
                <div class="ps-says">
                  <p class="ps-hint" style:visibility={pickError.length ? 'hidden' : undefined}>Video opens in the editor for conversion. Save up to 8 MB. At least 64 px tall, up to 4.096 px per side and 8:1. <br />Animations can run for up to 10 seconds and contain up to 500 frames. <br />Output heights are 64, 128, 256 and 512 px.</p>
                  {#if pickError.length}<div>{#each pickError as m (m)}<p class="ps-msg" role="alert">{m}</p>{/each}</div>{/if}
                </div>
              </div>
            {:else if source === 'existing'}
              {#if paint.image?.url}<div class="ps-imgbox"><img src={previewImage ?? paint.image.url} alt="Saved with this paint" /></div>{/if}
              <p class="ps-hint">Saving keeps this picture and updates the name, shadows, and fallback color.</p>
            {:else}
              <p class="ps-hint">The layers below render into a looping picture when you save or download.</p>
            {/if}
          </div>
        </section>
        {#if source === 'build' && PL && doc}
          <AnimEditor part="lib" {PL} bind:doc bind:sel onreplace={(d) => (doc = d)} />
        {/if}
      {/if}
      {@render settings()}
    </div>

    <div class="ps-stagecol">
      {#if mode === 'animated'}
        <div class="ps-row ps-playrow">
          <span class="ps-status" role="status">
            {#if renderError && source === 'build'}<span class="ps-msg">{renderError}</span>
            {:else if renderProgress != null && source === 'build'}Rendering preview {Math.round(renderProgress * 100)}%{:else if reduced && !playing}Paused for reduced motion{/if}
          </span>
          <button type="button" class="ui-btn secondary small" aria-pressed={playing} onclick={() => (playing = !playing)}><Glyph name={playing ? 'pause' : 'play'} /> {playing ? 'Pause' : 'Play'}</button>
        </div>
      {/if}
      <Preview {paint} imageUrl={previewImage} name={previewName} onname={(n) => (previewName = n)} />
    </div>

    <div class="ps-mini" aria-hidden="true">
      <span><span class="ps-painted ps-mid" style={paintStyleText(paint, previewImage)}>{previewName.trim() || 'lumen_fox'}</span></span>
      <span><span class="ps-painted ps-mid" style={paintStyleText(paint, previewImage)}>{previewName.trim() || 'lumen_fox'}</span></span>
    </div>
  </div>
</div>

{#snippet settings()}
      {#if mode === 'static'}
        <StaticEditor part="params" {paint} {issues} onchange={(patch) => Object.assign(paint, patch)} />
      {/if}
      <section class="ps-panel" aria-labelledby="ps-look-h">
        <header><h2 id="ps-look-h">Shadows and fallback</h2></header>
        <div class="ps-body">
          <Shadows shadows={paint.shadows} issues={issues.filter((i) => i.field === 'shadows')} onchange={(s) => (paint.shadows = s)} />
          <label class="ui-check"><input class="ui-switch" type="checkbox" role="switch" checked={paint.color != null} onchange={(e) => (paint.color = e.currentTarget.checked ? (paint.stops[0]?.color.slice(0, 7) ?? '#FFFFFF') : null)} /> Fallback color</label>
          {#if paint.color != null}
            <Colour label="Fallback color" value={paint.color} error={issues.find((i) => i.field === 'color')?.message} onchange={(c) => (paint.color = c)} />
          {/if}
          <p class="ps-hint">Shown where chat can’t render paints.</p>
          {#if mode === 'animated'}
            <label class="ui-check"><input class="ui-switch" type="checkbox" role="switch" checked={paint.repeat} onchange={(e) => (paint.repeat = e.currentTarget.checked)} /> Tile picture across long names</label>
          {/if}
        </div>
      </section>

      <section class="ps-panel" aria-labelledby="ps-export-h">
        <header><h2 id="ps-export-h">Export</h2></header>
        <div class="ps-body">
          {#if mode === 'animated' && source === 'build'}
            <div class="ps-field">
              <span class="ps-flabel">File type</span>
              <Seg label="File type" value={format} onchange={(v) => (format = v)} options={[{ value: 'webp', label: 'WebP' }, { value: 'apng', label: 'APNG' }, { value: 'gif', label: 'GIF' }]} />
              <p class="ps-hint">WebP is usually smallest. GIF is limited to 256 colors with hard transparency edges. Saving uploads this format too.</p>
            </div>
            <div class="ui-actions">
              <button type="button" class="ui-btn secondary small" disabled={busy} onclick={download}><Glyph name="download" /> Download picture</button>
              <button type="button" class="ui-btn ghost small" onclick={downloadProject}>Download project</button>
            </div>
          {/if}
          <Seg label="Export as" value={exportTab} onchange={(v) => (exportTab = v)} options={[{ value: 'cyex', label: 'cyex.tv JSON' }, { value: 'int', label: 'Integer JSON' }, { value: 'css', label: 'CSS' }]} />
          <pre class="ps-code" aria-label="Exported paint">{exported}</pre>
          <div class="ui-actions"><button type="button" class="ui-btn secondary small" onclick={copy}><Glyph name={copied ? 'check' : 'copy'} /> {copied ? 'Copied' : 'Copy'}</button></div>
          <p class="ps-hint">Integer JSON is the single-gradient format used by other paint tools, with colors stored as packed integers.</p>
        </div>
      </section>

      <!-- Last in its column: it comes and goes with a pick, and nothing sits under it to move. -->
      {#if issues.length}
        <section class="ps-panel" aria-labelledby="ps-issues-h">
          <header><h2 id="ps-issues-h">Before saving</h2><span class="ps-count">{issues.length}</span></header>
          <div class="ps-body"><ul class="ps-issues">{#each issues as i, k (k)}<li>{i.message}</li>{/each}</ul></div>
        </section>
      {/if}
{/snippet}

<dialog class="ui-dialog ps-dialog" bind:this={importDialog} aria-labelledby="ps-import-h">
  <header>
    <h2 id="ps-import-h">Import paint</h2>
    <button type="button" class="ui-icon" aria-label="Close" title="Close" onclick={() => importDialog.close()}><Glyph name="x" /></button>
  </header>
  <div class="scroll">
    <p class="ps-hint">Open a picture or video to edit it, or paste a cyex.tv paint, single-gradient JSON from other paint tools (integer or hex colors), or a cyex paint project file.</p>
    <div class="ps-field">
      <label for="ps-import-t">JSON</label>
      <textarea id="ps-import-t" class="ps-text" spellcheck="false" bind:value={importText} aria-invalid={importError ? 'true' : undefined} aria-describedby="ps-import-e"></textarea>
      {#if importError}<p class="ps-msg" id="ps-import-e" role="alert">{importError}</p>{/if}
    </div>
    <div class="ps-field">
      <label for="ps-import-f">Or open a file</label>
      <input id="ps-import-f" type="file" accept={`application/json,.json,${EDITOR_ACCEPT}`} onchange={(e) => { const f = e.currentTarget.files?.[0]; e.currentTarget.value = ''; importFile(f); }} />
    </div>
  </div>
  <footer>
    <button type="button" class="ui-btn secondary" onclick={() => importDialog.close()}>Cancel</button>
    <button type="button" class="ui-btn primary" disabled={!importText.trim()} onclick={() => runImport(importText)}>Import</button>
  </footer>
</dialog>

<dialog class="ui-dialog ps-dialog" bind:this={openDialog} aria-labelledby="ps-open-h">
  <header>
    <h2 id="ps-open-h">Open a cyex.tv paint</h2>
    <button type="button" class="ui-icon" aria-label="Close" title="Close" onclick={() => openDialog.close()}><Glyph name="x" /></button>
  </header>
  <div class="scroll">
    {#if listError}<p class="ps-msg" role="alert">{listError}</p>
    {:else if !list}<p class="ps-hint" role="status">Loading paints…</p>
    {:else if !list.length}<p class="ps-hint">No paints yet.</p>
    {:else}
      <div class="ps-cards">
        {#each list as s (s.id)}
          <button type="button" class="ps-card" onclick={async () => { await load(s); markClean(); }}>
            <span class="ps-stage dark ps-chip"><b class="ps-painted ps-mid" style={paintStyleText(s.paint, s.paint.kind === 'IMAGE' ? (reduced ? s.still : s.paint.image?.url) : null)}>{s.paint.name}</b></span>
            <span>{s.paint.kind === 'IMAGE' ? 'Picture' : s.paint.kind === 'LINEAR_GRADIENT' ? 'Linear gradient' : 'Radial gradient'}</span>
          </button>
        {/each}
      </div>
    {/if}
  </div>
  <footer><button type="button" class="ui-btn secondary" onclick={() => openDialog.close()}>Cancel</button></footer>
</dialog>
