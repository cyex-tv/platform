<script lang="ts">
  import { clean } from '$lib/format';
  import { limit, poster, publication, stages, type Entry } from './roadmap';

  let { tasks }: { tasks: (Entry & { id: string })[] } = $props();
  let dialog: HTMLDialogElement;
  let canvas: HTMLCanvasElement;
  let heading = $state('What’s next');
  let stamp = $state('');
  let dated = $state(true);
  let light = $state(false);
  let selected = $state<(Entry & { id: string })[]>([]);
  let active = $state(false);
  let failed = $state(false);
  const rows = $derived(publication(selected));
  const ready = $derived(rows.length > 0 && rows.length === selected.length && !!heading.trim());
  function toggle(task: Entry & { id: string }, checked: boolean) {
    if (!checked) selected = selected.filter(e => e.id !== task.id);
    else if (selected.length < limit) selected.push({id: task.id,title: clean(task.title),status: task.status});
  }
  $effect(() => {
    if (!active || !ready) return;
    try {
      poster(canvas,heading.trim(),rows,light,dated ? stamp : '');
      failed = false;
    } catch { failed = true; }
  });
  function download() {
    if (!ready || failed) return;
    canvas.toBlob(blob => {
      if (!blob) { failed = true; return; }
      const link = document.createElement('a');
      link.download = 'cyex-roadmap.png';
      link.href = URL.createObjectURL(blob);
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 60000);
    },'image/png');
  }
</script>

<button class="ui-btn secondary small" onclick={() => { stamp = new Date().toISOString().slice(0,16).replace('T',' ') + ' UTC'; active = true; dialog.showModal(); }}>Export image</button>
<dialog bind:this={dialog} aria-label="Export roadmap" onclose={() => { active = false; selected = []; }}>
  <header><strong>Export roadmap</strong><button class="ui-btn secondary small" onclick={() => dialog.close()}>Close</button></header>
  <p>Choose up to {limit} tasks. Review the heading and titles before sharing. Your edits here only affect the image.</p>
  <div class="body">
    <div class="options">
      <label>Heading<input class="ui-input" maxlength="60" bind:value={heading}/></label>
      {#each tasks as task (task.id)}
        {@const entry = selected.find(e => e.id === task.id)}
        <label class="choice"><input type="checkbox" checked={!!entry} disabled={!entry && selected.length >= limit}
          onchange={e => toggle(task,e.currentTarget.checked)}/>
          <bdi>{clean(task.title)}</bdi><small>{stages[task.status as keyof typeof stages]}</small></label>
        {#if entry}
          <input class="ui-input" aria-label={'Export title for ' + clean(task.title)} maxlength="160" value={entry.title}
            oninput={e => entry.title = e.currentTarget.value}/>
        {/if}
      {/each}
    </div>
    <div class="preview">
      <canvas bind:this={canvas} hidden={!ready || failed} aria-label="Roadmap PNG preview"></canvas>
      {#if !ready}<p>{selected.length ? 'Fill in the heading and each title.' : 'Select a task to preview your image.'}</p>
      {:else if failed}<p role="alert">Couldn’t create this image. Try a smaller selection.</p>{/if}
    </div>
  </div>
  <footer><label><input type="checkbox" bind:checked={light}/> Light background</label>
    <label><input type="checkbox" bind:checked={dated}/> Show snapshot time (UTC)</label>
    <button class="ui-btn primary" disabled={!ready || failed} onclick={download}>Download PNG</button></footer>
</dialog>

<style>
  dialog { width:min(1200px,96vw); max-height:92dvh; padding:20px; margin:auto; background:var(--surface); color:var(--text);
    border:1px solid var(--border); border-radius:var(--radius-card); }
  dialog::backdrop { background:#000a; }
  dialog p { margin:12px 0; }
  header,footer,.choice { display:flex; justify-content:space-between; align-items:center; gap:10px; }
  footer { margin-top:16px; flex-wrap:wrap; }
  p,small { font-size:var(--t-small); color:var(--muted); }
  .body { display:grid; grid-template-columns:minmax(0,2fr) minmax(0,3fr); gap:16px; }
  .options,.preview { max-height:55dvh; overflow:auto; overscroll-behavior: contain; padding:6px; }
  .preview { background:var(--bg); border:1px solid var(--border); text-align:center; }
  .choice { padding:12px 0; border-top:1px solid var(--border); cursor:pointer; }
  .choice bdi { flex:1; overflow-wrap:anywhere; }
  .ui-input { width:100%; margin:4px 0 10px; }
  canvas { width:100%; height:auto; }
  @media(max-width:719.98px) { .body { grid-template-columns:minmax(0,1fr); } .options { max-height:28dvh; } }
</style>
